# Design

## Context

- `bytescape.social` and `test.bytescape.social` are one server
  (the `bytescape.social` host) running Caddy with separate site blocks; SPA static files
  live at `/srv/bytescape/{frontend,static}`. Every unmatched path falls
  through `try_files {path} /index.html`, so `/wiki` today returns the app
  shell. See proposal.md for motivation.
- `wiki/` holds 23 markdown pages plus a hand-written `index.html` SPA that
  fetches `.md` files and renders them client-side with `marked` from a CDN.
  Its nav registry hardcodes 3 pages; content links navigate the browser to
  raw markdown; links like `../VISION.md` resolve outside the wiki root.
- GitLab CI (`.gitlab-ci.yml`) has a check stage and a manual
  `deploy-production` job using `DEPLOY_SSH_KEY` (base64 OpenSSH key,
  fingerprint `SHA256:B0GPz…`) and `DEPLOY_SERVER=[REDACTED old host]` — stale: the
  live server is the `bytescape.social` host and `/opt/deploy.sh` doesn't exist there, so
  that job is already broken (out of scope). The CI key is **not** in the
  server's `authorized_keys` yet. No pipeline schedules exist.
- User decisions: GitLab scheduled pipeline mechanism; fix & serve the
  existing SPA; publish everything except `wiki/product/code-audit.md` plus
  copies of the four referenced root docs; daily refresh.

## Goals / Non-Goals

**Goals:**
- Live wiki at `/wiki` on both hosts, refreshed daily (and on relevant pushes)
  straight from GitLab `main` with no manual server steps.
- The existing `wiki/index.html` SPA becomes fully functional when hosted:
  complete nav, in-SPA link navigation, shareable hash URLs.
- Publish failures never take down or corrupt the live wiki.

**Non-Goals:**
- Fixing the existing `deploy-production` job / `DEPLOY_SERVER` variable.
- Server-side rendering, search, or a static-site-generator migration.
- Publishing `code-audit.md` (explicitly excluded — see Risks).
- Wiki on `feeds.bytescape.social` or user subdomains.

## Decisions

### D1: Build in CI, publish via rsync + atomic swap
The CI job runs a build script in the runner (Python 3, stdlib only —
`pathlib` + `json`; no pip deps), producing a staging tree, then rsyncs it to
the server and swaps it in over SSH.

- **Why CI-side build**: server stays dumb (only serves files), build logic
  is versioned in the repo, runner images are reproducible. Server-side build
  was rejected (user chose CI; also avoids installing tooling + repo
  credentials on the server).
- **Atomic swap**: rsync to `/srv/bytescape/wiki.staging`, then a single
  `mv`-based swap (`rm -rf wiki.prev && mv wiki wiki.prev && mv wiki.staging
  wiki`) inside one SSH command. A failed rsync leaves `wiki/` untouched;
  the swap itself is two renames on the same filesystem — near-atomic, and a
  crash between them is recoverable by hand from `wiki.prev`.
  Alternative considered: symlink-to-release-dir (fully atomic) — rejected as
  over-engineering for a small static tree; `wiki.prev` gives instant
  rollback anyway.
- **Transfer**: `rsync -az --delete` over SSH using the existing
  `DEPLOY_SSH_KEY` (decoded from the CI variable, same pattern as
  `deploy-production`), target `root@bytescape.social` hardcoded in the job —
  the stale `DEPLOY_SERVER` var is deliberately not reused.

### D2: Caddy route ahead of the SPA fallback
Add to both site blocks, before the catch-all `handle`:

```caddy
@wiki path /wiki /wiki/*
handle @wiki {
    redir /wiki /wiki/ 301
    header Cache-Control "no-cache"
    root * /srv/bytescape
    try_files {path} /wiki/index.html
    file_server
}
```

- `root * /srv/bytescape` + path `/wiki/...` maps to `/srv/bytescape/wiki/...`.
- `try_files {path} /wiki/index.html` gives the "unknown path → wiki entry"
  behavior. **Apply-time discovery:** Caddy does *not* auto-redirect a
  directory request without a trailing slash (observed: `/wiki` served
  `index.html` directly at 200), so an explicit `redir /wiki /wiki/ 301` is
  required; the entry HTML at *any* URL then resolves its relative fetches
  from the wiki root via `<base href="/wiki/">` (see D4) — an internal
  rewrite alone would leave `/wiki/<nested>` entry loads broken.
- `Cache-Control: no-cache` (revalidate, not no-store) satisfies the
  stale-cache requirement while still allowing ETag revalidation.
- Alternative considered: serving the raw `wiki/` folder directly from the
  checkout on the server — rejected, couples the server to a git checkout and
  defeats the build step (nav manifest, exclusions, root-doc copies).

### D3: Build script — exclusions, root-doc copies, nav manifest
`deploy/wiki-publish.sh` (orchestration: rsync + swap over SSH) and
`deploy/wiki-build.py` (staging tree), run in CI:

1. Copy `wiki/**` → staging, skipping dotfiles/swap files
   (`.kate-swp`, `.DS_Store`) and hard-excluding `product/code-audit.md`
   (denylist in the script, so an accidental `git mv` can't publish it).
2. Copy `VISION.md`, `STATUS.md`, `DECISIONS.md`, `docs/README.md` →
   staging root (as `VISION.md`, `STATUS.md`, `DECISIONS.md`,
   `docs/README.md` — same relative shape the wiki's links expect).
3. Generate `pages.json`: every published `.md`, with `path`, `title`
   (first `# ` heading, fallback: filename), `section` (top-level directory;
   root pages → `Home`). Sorted: root first, then directory, then title.
4. **Normalize permissions** (apply-time discovery): source files may carry
   restrictive modes — `VISION.md` was `600`, which made Caddy (user `caddy`)
   403 it after publish. The build chmods every staged file to `644` and
   directory to `755` so the public tree is uniformly readable.
- **Why not generate HTML**: user decision to keep the client-side SPA; the
  manifest is the minimum build output that makes it complete.

### D4: SPA fixes in `wiki/index.html`
- **`<base href="/wiki/">`** (apply-time discovery): entry URLs like `/wiki`
  or the `/wiki/<unknown>` fallback serve the entry HTML at paths *other
  than* `/wiki/`, where relative fetches would resolve against the wrong
  directory (`/wiki/product/…`). One `<base>` tag makes every relative
  resource (`pages.json`, markdown, vendored `marked`) resolve from the wiki
  root regardless of entry URL. Links are unaffected: interception uses raw
  `href` attributes, resolved against the current page's path as specified.
- **Nav**: replace the hardcoded `PAGES` array with
  `fetch('pages.json')`; on failure render a visible error state in the
  sidebar (spec requires visible failure, not silent emptiness). Keep the
  existing section-grouping UI.
- **Link interception**: delegate-click handler on `#content`: for `href`
  ending in `.md`, resolve against the *current page's* path (not the
  document URL — the SPA renders everything from `/wiki/`), clamp `..` at the
  wiki root, then `loadPage()` + update the hash. Absolute `http(s)` links
  and `#` fragments pass through to default browser behavior.
  - Why clamp: `../VISION.md` from `index.md` and `../../VISION.md` from a
    nested page both mean "publish root" once the target is published there.
- **Hash URLs**: `loadPage()` writes `location.hash = '#/<path>'`; a
  `hashchange` listener loads; initial load reads the hash (fallback:
  `index.md`). Gives shareable URLs + back/forward with zero server config
  (D2's `try_files` never needs to know page names).
- **marked pinning**: vendor `marked.min.js` (pinned version) into `wiki/`
  (committed) and reference it locally instead of `cdn.jsdelivr.net`.
  Why vendored over pinned-CDN: the wiki becomes fully self-hosted (no
  third-party availability/supply-chain dependency for basic rendering);
  cost is one committed file. Pinned-CDN was the fallback if committing the
  file is unwanted.

### D5: CI job + schedule
New `wiki-publish` job (stage `deploy`):

```yaml
wiki-publish:
  stage: deploy
  image: python:3-alpine   # has python3; apk add rsync openssh-client git
  rules:
    - if: $CI_PIPELINE_SOURCE == "schedule"
    - if: $CI_COMMIT_BRANCH == "main"
      changes: [wiki/**, deploy/wiki-build.py, deploy/wiki-publish.sh]
  script:
    - decode DEPLOY_SSH_KEY → key file (same base64 pattern as deploy-production)
    - python3 deploy/wiki-build.py → staging/
    - rsync staging/ → server wiki.staging/ ; SSH swap
```

- Existing check jobs get `&& $CI_PIPELINE_SOURCE != "schedule"` (or equivalent)
  so the daily schedule runs **only** `wiki-publish` — otherwise
  `backend-check` (cargo, minutes-heavy) and `frontend-check` would fire every
  night for nothing. `deploy-production`'s `when: manual` rule also gets the
  guard so the schedule isn't left "blocked" on a manual job.
- Pipeline schedule created via GitLab API (token has `api` scope): `main`,
  daily `0 4 * * *` UTC, active.
- Runner cost: one ~1–2 min job/day ≈ 30–60 min/month, inside the free
  400-min quota alongside existing MR/main check runs.

### D6: Server prerequisites (one-time)
1. Append the CI deploy key pubkey to `/root/.ssh/authorized_keys`
   (extracted from `DEPLOY_SSH_KEY`; fingerprint recorded in the task log).
2. `mkdir -p /srv/bytescape/wiki` (initial empty → `/wiki` 404s until first
   publish; acceptable: today it shows a broken app shell anyway).
3. Patch `/etc/caddy/Caddyfile` (live copy is authoritative — it has
   on-demand-TLS/test/wildcard blocks the repo copy lacks) with the D2 block
   ×2, `caddy validate`, `systemctl reload caddy`.
4. Mirror the wiki block into the repo's `deploy/Caddyfile` so the canonical
   deploy config carries it (the repo copy is already stale vs. live — full
   re-sync noted as a follow-up task, not this change's scope... except that
   leaving it stale means `setup-server.sh` would wipe the test/wildcard
   blocks; flagged in Risks).

## Risks / Trade-offs

- **Publishing security-sensitive content** → `code-audit.md` is denylisted
  in the build script and the spec forbids serving it; the other 22 pages +
  root docs were reviewed for secrets (STATUS/DECISIONS contain operational
  detail but no credentials). Residual: future wiki pages publish
  automatically — that is the feature; reviewers must treat `wiki/` as public.
- **Stale local `known_hosts` for `bytescape.social`** (old key, same IP as
  the working `test.bytescape.social` entry) → CI uses
  `StrictHostKeyChecking no` (existing pattern) so pipelines are unaffected;
  locally, refresh the entry with `ssh-keygen -R bytescape.social` +
  `accept-new` (verified same IP before doing so).
- **`mv` swap window** (two renames, ~ms) → worst case a request 404s for
  milliseconds; `wiki.prev` retained for instant rollback. Acceptable for a
  wiki; fully-atomic symlink swap available later if it ever matters.
- **Daily-only visibility** (user chose daily) → pushes touching `wiki/`
  republish immediately, so active editing is still near-real-time; the
  schedule is the guarantee for everything else.
- **Repo `deploy/Caddyfile` drift** → wiki block is added to both copies, but
  the repo copy still lacks the live test/wildcard/on-demand blocks; running
  `setup-server.sh` today would produce a broken Caddyfile. Pre-existing
  hazard, out of scope, called out for a follow-up.
- **marked vendored file goes stale** → it's a rendering lib for markdown;
  update deliberately, not automatically.

## Migration Plan

1. Merge change to `main` (code + script + Caddyfile-in-repo + CI job).
2. Server prep (D6): authorize key, create doc root, patch + validate +
   reload live Caddyfile. `/wiki` now 404s (or empty) instead of showing the
   app shell.
3. Trigger `wiki-publish` manually once (play the job) → verify
   `test.bytescape.social/wiki` then `bytescape.social/wiki` live, nav
   complete, `code-audit` 404s, root-doc links resolve.
4. Create the daily schedule via API; confirm next scheduled run in pipeline
   history.
5. **Rollback**: remove the `@wiki` blocks + reload Caddy (returns to today's
   behavior); content rollback = restore `wiki.prev`. Disable the schedule /
   job to stop refreshes.

## Open Questions

- None blocking. (Whether to fully re-sync the repo `deploy/Caddyfile` with
  the live file is deferred to a follow-up — it doesn't change the specs or
  this task breakdown.)
