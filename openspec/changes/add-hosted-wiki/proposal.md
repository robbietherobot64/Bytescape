# Proposal

## Why

The repo's `wiki/` folder (23 markdown pages — architecture, product, design
screens, backend) is the project's public-facing reference, but nothing serves
it: `https://bytescape.social/wiki` currently falls through to the SPA catch-all
and returns the app shell, so the wiki is unreachable on the live site. The
project needs a hosted wiki at `bytescape.social/wiki` that refreshes itself on
a schedule from the hosted GitLab repo, so wiki edits go live without manual
server work.

## What Changes

- **Hosted wiki route**: Caddy serves the published wiki at
  `https://bytescape.social/wiki` (and `test.bytescape.social/wiki`) from a
  dedicated document root, ahead of the SPA fallback.
- **Wiki build step**: a script transforms `wiki/` into a publishable tree:
  generates a `pages.json` navigation manifest from the directory structure
  (new pages auto-appear), rewrites links that point outside `wiki/`
  (`VISION.md`, `STATUS.md`, `DECISIONS.md`, `docs/README.md`) to published
  copies, excludes editor junk (`.kate-swp`), and excludes
  `wiki/product/code-audit.md` from publication.
- **Publish root-doc copies**: `VISION.md`, `STATUS.md`, `DECISIONS.md`, and
  `docs/README.md` are copied into the publish tree so the wiki's "product
  truth" links resolve.
- **Wiki SPA fixes**: `wiki/index.html` loads nav entries from `pages.json`
  (replacing the hardcoded 3-page registry), keeps in-SPA navigation when a
  content link to a `.md` page is clicked, uses hash URLs so pages are
  shareable, and pins the `marked.js` CDN version.
- **Scheduled refresh**: a new GitLab CI job (`wiki-publish`) builds and rsyncs
  the wiki to the server over SSH. It runs daily on a pipeline schedule and on
  pushes to `main` that touch `wiki/` or the publish tooling.
- **Server prep**: authorize the existing CI deploy key on the server, create
  the wiki document root, deploy the updated Caddyfile.

Deliberately **not** published: `wiki/product/code-audit.md` (a live
vulnerability inventory with file:line coordinates — `createSession` accepting
any password, `placeholder_jkt` DPoP, unauthenticated admin endpoint — verified
unfixed at time of writing).

## Capabilities

### New Capabilities

- `wiki/publishing`: The hosted wiki site at `/wiki` — what content is
  published, how it is built from the `wiki/` folder, how navigation and
  cross-links resolve, and how the published copy refreshes on a schedule from
  the GitLab repo.

### Modified Capabilities

(none — no existing spec-level behavior changes)

## Impact

- **Repo**: new publish script (e.g. `deploy/wiki-publish.sh` or
  `scripts/wiki-publish.*`), `.gitlab-ci.yml` (new `wiki-publish` job +
  schedule), `wiki/index.html` (nav manifest, link handling, hash URLs, pinned
  marked), `deploy/Caddyfile` (wiki route).
- **Server** (the `bytescape.social` host, serves both `bytescape.social` and
  `test.bytescape.social`): CI deploy key added to `authorized_keys`, wiki
  document root created (e.g. `/srv/bytescape/wiki`), `/etc/caddy/Caddyfile`
  updated + reloaded. No app/DB changes.
- **GitLab**: new pipeline schedule (daily); existing `DEPLOY_SSH_KEY` variable
  reused. The stale `DEPLOY_SERVER` variable (old host IP, redacted) is left untouched
  (it belongs to the already-broken `deploy-production` job — out of scope).
- **Public exposure**: everything under `wiki/` except `code-audit.md`, plus
  the four referenced root docs, becomes publicly readable.
- **Not affected**: backend, frontend app, database, OAuth/API routes.
