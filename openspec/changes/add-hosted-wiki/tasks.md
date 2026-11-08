# Tasks

Branch note: implement on the active `rewrite/v2` branch — the change's
OpenSpec artifacts were committed there in `a4fc48c` during planning, so
forking a branch off `origin/main` would duplicate the docs and conflict at
merge time. The "published from `main`" guarantee belongs to the CI job (spec
requirement) and is verified post-merge in task 5.1; the first manual publish
(4.2) uses this checkout, which carries the build tooling plus wiki content
already committed here.

## 1. Build tooling

- [x] 1.1 Write `deploy/wiki-build.py`: copy `wiki/**` → staging, skipping
      dotfiles/swap files and hard-excluding `product/code-audit.md`; copy
      `VISION.md`, `STATUS.md`, `DECISIONS.md`, `docs/README.md` into staging
      at the relative paths the wiki's links expect; generate `pages.json`
      (path, title from first `# ` heading with filename fallback, section
      from top-level directory, root pages → `Home`). Verify: run
      `python3 deploy/wiki-build.py --out /tmp/wiki-staging` and assert —
      22 `.md` pages present, `code-audit.md` and `.kate-swp` absent, all four
      root docs present, `pages.json` entries match the staged `.md` files
      one-to-one with non-empty titles.
- [x] 1.2 Write `deploy/wiki-publish.sh`: rsync staging →
      `server:/srv/bytescape/wiki.staging`, then one SSH command that swaps
      (`rm -rf wiki.prev; mv wiki wiki.prev; mv wiki.staging wiki`), aborting
      before the swap if staging is missing/empty; takes server host + key
      path as arguments. Verify: `bash -n deploy/wiki-publish.sh` passes
      syntax check, and a dry run against a local fake root (script pointed at
      a temp dir via an overridable target) shows the swap does not run when
      staging is absent and the "live" tree checksum is unchanged.

## 2. Wiki SPA fixes (`wiki/index.html` + vendored marked)

- [x] 2.1 Vendor a pinned `marked.min.js` into `wiki/vendor/` and switch the
      script tag from `cdn.jsdelivr.net` to the local file. Verify: grep shows
      no `cdn.jsdelivr.net` reference remains in `wiki/index.html`, the vendored
      file exists, and a local `python3 -m http.server` session over the
      staging tree renders a page's markdown.
- [x] 2.2 Replace the hardcoded 3-entry `PAGES` registry with a
      `fetch('pages.json')` load feeding the existing section-grouped sidebar;
      on fetch failure show a visible error state in the sidebar. Verify:
      local http.server session over staging lists all 22 published pages
      grouped by section; renaming `pages.json` and reloading shows the error
      state, not an empty nav.
- [x] 2.3 Add hash URL routing: `loadPage()` writes `location.hash`,
      `hashchange` loads, initial load reads the hash (fallback `index.md`).
      Verify: local session — opening `/#/getting-started/overview` renders
      that page directly, back button returns to the previous page, and a
      copied URL reopened in a new tab renders the same page.
- [x] 2.4 Intercept clicks on in-content links ending in `.md`: resolve
      against the current page's directory, clamp `..` at the wiki root, then
      `loadPage()`; leave absolute `http(s)` and `#` links to default browser
      behavior. Verify: local session — clicking `getting-started/overview.md`
      from home, `../architecture/README.md` from a nested page, and
      `../VISION.md`/`../../docs/README.md` all render in-SPA; an external
      `https://` link navigates away; no click ever shows raw markdown.

## 3. GitLab CI job

- [x] 3.1 Add the `wiki-publish` job to `.gitlab-ci.yml` (stage `deploy`,
      `python:3-alpine` + `apk add rsync openssh-client`, rules: schedule OR
      push to `main` with `changes: [wiki/**, deploy/wiki-build.py,
      deploy/wiki-publish.sh]`; decode `DEPLOY_SSH_KEY` base64 → key file,
      run build then publish targeting `root@bytescape.social` with
      `StrictHostKeyChecking no`). Verify: `POST /projects/83949701/ci/lint`
      with the modified YAML returns `valid: true`.
- [x] 3.2 Add `$CI_PIPELINE_SOURCE != "schedule"` guards to `backend-check`,
      `frontend-check`, and `deploy-production` rules so a scheduled pipeline
      runs only `wiki-publish`. Verify: `ci/lint` still returns `valid: true`,
      and inspection shows no existing job matches
      `$CI_PIPELINE_SOURCE == "schedule"`.

## 4. Server preparation + first publish + Caddy route

- [x] 4.1 Extract the CI deploy key's public key from the `DEPLOY_SSH_KEY`
      variable and append it to `/root/.ssh/authorized_keys` on the server
      (same machine as `test.bytescape.social`). Verify: authenticating with
      the decoded private key over SSH succeeds
      (`ssh -i <decoded-key> root@bytescape.social true` exits 0), and the
      recorded fingerprint matches `SHA256:B0GPz/XGF7ZqnKFyXZmvBDAtdke/hJyqTmh6yb4JOMI`.
- [x] 4.2 Create `/srv/bytescape/wiki` and run the first publish from this
      checkout (build + rsync + swap) — it carries the tooling plus the wiki
      content committed on `rewrite/v2`. Verify: the staged
      tree is live at `/srv/bytescape/wiki` with `pages.json` present and no
      `code-audit.md`.
- [x] 4.3 Patch the live `/etc/caddy/Caddyfile` with the `@wiki` path block
      (D2) in **both** the `bytescape.social` and `test.bytescape.social`
      site blocks, ahead of the SPA catch-all; `caddy validate` then reload.
      Verify: `curl -sI https://test.bytescape.social/wiki` and
      `https://bytescape.social/wiki` both return the wiki entry page (not
      the app shell) with `Cache-Control: no-cache`, and
      `https://bytescape.social/api/health`-style app routes plus the app
      root still behave as before.
- [x] 4.4 Mirror the same `@wiki` block into the repo's `deploy/Caddyfile`
      (bytescape.social block) so the canonical deploy config carries the
      route. Verify: the repo copy contains the block and still parses under
      `caddy validate --config deploy/Caddyfile` (with a minimal root
      substitution if needed for local validation — note the command used).

## 5. Schedule + post-merge pipeline

- [ ] 5.1 After the branch merges to `main`, trigger `wiki-publish` once via
      the GitLab API (or web UI) and confirm it succeeds. Verify: pipeline
      status is `success`, and a marker change (e.g. a wiki page title edit
      merged to main) appears on the live site after the run.
- [x] 5.2 Create the daily pipeline schedule via API: `main`,
      `0 4 * * *` UTC, active, description "Daily wiki publish". Verify:
      `GET /projects/83949701/pipeline_schedules` lists it with
      `active: true` and a populated `next_run_at`.

## 6. Documentation

- [x] 6.1 Document the wiki publish flow: add a row/section to
      `docs/README.md` (wiki source `wiki/`, publish tooling
      `deploy/wiki-build.py` + `deploy/wiki-publish.sh`, route `/wiki`,
      schedule) and a dated line to `DECISIONS.md` (daily GitLab-scheduled
      publish, code-audit.md excluded). Verify: both entries exist and their
      file paths/commands match what was actually built.

## 7. Integration verification (spec sweep)

- [x] 7.1 Run the full spec scenario sweep against the live hosts
      (`bytescape.social` and `test.bytescape.social`): wiki home on both;
      app root/`/api`/`/assets` unchanged; unknown `/wiki/*` falls back to
      wiki entry; sidebar lists every published page; deep-link hash URL
      opens direct; in-SPA link clicks (nested, above-root clamp to
      `VISION.md`/`docs/README.md`) render in-SPA; external link leaves;
      `/wiki/product/code-audit.md` does not serve audit content and has no
      nav entry; server tree has no dotfiles/swap files; `curl -sI` shows
      `Cache-Control: no-cache`. Verify: every scenario checked off with the
      exact command/URL used, failures fixed and re-checked.
- [x] 7.2 Failure drill: remove/empty the staging tree and run the publish
      script — it must exit non-zero before the swap and leave the live tree
      byte-identical. Verify: checksum of `/srv/bytescape/wiki` unchanged
      before/after the failed run, script exit code non-zero.

## Workflow follow-up

- Present the proposal/specs/design/tasks for user review; implement only
  after approval (`/openspec-apply`).
- After implementation and live verification: `/openspec-sync-specs`, then
  `/openspec-archive-change`.
- The change is not "done" until the user confirms the wiki live at
  `bytescape.social/wiki` (per repo process: test-server verification by the
  user).
