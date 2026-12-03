# Deploy topology and rules (authoritative)

This file exists because a wrong `rsync` target once overwrote the **production**
frontend while deploying a **test** build. Read it before deploying anything.

## Host map (verified 2026-11-16 against the VPS Caddyfile)

`bytescape.social` (prod) and `test.bytescape.social` (test) are served from the
**same box** by one Caddy process, with separate backend processes, env files,
static roots and databases. They are *not* separate machines.

| Piece | Production | Test |
|---|---|---|
| Public host | `bytescape.social` | `test.bytescape.social` |
| SPA static root | `/srv/bytescape/frontend/` | `/srv/bytescape-test/frontend/` |
| Backend binary | `/opt/bytescape/bytescape-server` | `/opt/bytescape-test/bytescape-server` |
| Backend env | `/opt/bytescape/.env` | `/opt/bytescape-test/.env` |
| Backend port (loopback) | `8080` | `8081` |
| systemd unit | `bytescape.service` | `bytescape-test.service` |
| OAuth metadata | `/srv/bytescape/static/` | `/srv/bytescape-test/static/` |
| Events site | `/srv/bytescape/events/` | `/srv/bytescape-test/events/` |
| Wiki | `/srv/bytescape/wiki/` | (same Caddy block, prod root) |

Caddy source of truth in-repo: [`deploy/Caddyfile`](../deploy/Caddyfile). The
live file is `/etc/caddy/Caddyfile` on the box; keep them in sync. Note: the
repo copy currently documents the prod/feeds/events blocks only — the live file
also carries the `test.bytescape.social` block and the `*.bytescape.social`
wildcard used above for the test roots.

## The rule: never raw-rsync a frontend

**NEVER run `rsync .../dist/ root@<host>:/srv/...` by hand.** The two roots are
one path segment apart and a copy-paste lands a test build on prod.

Use the npm scripts — they own the target paths:

```sh
# Test frontend (safe, the normal loop)
npm run deploy:test:web      # builds apps/web then rsync → /srv/bytescape-test/frontend/

# Production frontend (guarded)
PROD_DEPLOY=1 npm run deploy:prod:web
```

The standalone events site has its own, simpler entry —
`npm run deploy:test:events` (builds `apps/events` and rsyncs to
`/srv/bytescape-test/events/`). It has no prod guard because there is no
production events deploy path yet (see `docs/test-server.md` for the events
runbook).

`deploy:prod:web` refuses unless `PROD_DEPLOY=1` is set, prints the SSH host and
root it is about to write, and requires the operator to type the target **root
path** (`/srv/bytescape/frontend`) before it builds or copies anything (the SSH
destination is overridable via `PROD_SSH_HOST`; the root is fixed). It also
builds from a clean git worktree of HEAD, never the shared working tree, so
uncommitted frontend work is never shipped by accident (`git worktree add
--detach` + `tsc --noEmit && npm run build` inside it). Do not bypass it.

## Homepage (maze) deploy — separate from the app frontend

The maze homepage has its own source of truth and file set; it is **not**
produced by `deploy:*:web`:

- Source: `homepage/source/` (Vite React) → build with `npm run build` → sync
  `dist/` → `homepage/site/` → regenerate `homepage/SHA256SUMS.txt`
  (`find site -type f | LC_ALL=C sort | xargs sha256sum`). `homepage/site/` is
  the deployed file set: `index.html` (becomes `home.html` on the web root),
  `assets/`, `brand/`, `images/`, `SHA256SUMS.txt`.
- Links in the homepage bundle are **host-relative** (`/app`, `/?join=1`,
  `/wiki/`) so one byte-identical file set serves both hosts; never reintroduce
  absolute `https://bytescape.social/...` action URLs (external GitHub links
  stay absolute).
- Prod copy (additive, backup first, never `--delete`), under the deploy lock:

  ```sh
  # on the box, after scp'ing the site set to /tmp:
  flock -x /tmp/bytescape-prod-web-deploy.lock -c 'cp site/index.html $R/home.html && cp -f site/assets/* $R/assets/ && cp -f site/images/* $R/images/; cp -f SHA256SUMS.txt $R/SHA256SUMS.txt'
  # R=/srv/bytescape/frontend; backup $R/home.html + $R/SHA256SUMS.txt first
  ```
- Test mirror: same file set to `/srv/bytescape-test/frontend/` (same paths).
- Caddy: the `@home` expression matcher + `handle @home` (`try_files
  /home.html`) exists in **both** the `bytescape.social` and
  `test.bytescape.social` site blocks of `/etc/caddy/Caddyfile` (test mirrored
  2026-12-01). Prod's block stays read-only; edit test's block only, `caddy
  validate` before `caddy reload`. The repo copy `deploy/Caddyfile` carries the
  same test `@home` block.

## Backend deploy (per environment)

Never replace a binary in place. Back up, copy to `.new`, `mv`, restart:

```sh
# test
ssh root@test.bytescape.social \
  'cp -a /opt/bytescape-test/bytescape-server /opt/bytescape-test/bytescape-server.bak.$(date +%Y%m%d-%H%M%S)'
cd bytescape-server && cargo build --release
scp target/release/bytescape-server root@test.bytescape.social:/opt/bytescape-test/bytescape-server.new
ssh root@test.bytescape.social \
  'chmod +x /opt/bytescape-test/bytescape-server.new && \
   mv /opt/bytescape-test/bytescape-server.new /opt/bytescape-test/bytescape-server && \
   systemctl restart bytescape-test.service'
```

Prod uses the same pattern against `/opt/bytescape/bytescape-server` and
`bytescape.service`, and is an explicit owner decision — do not deploy prod
because a task said "deploy".

## Verification after a deploy

- Test backend: `curl -s localhost:8081/api/health` **on the box** (the public
  host goes through Caddy; `localhost:8080` is prod, not test).
- **Every test/prod deploy MUST live-probe ALL login paths** — native login,
  Bluesky OAuth start, Mastodon OAuth start — plus a fresh-invite signup flow
  (mint a throwaway invite, complete signup, clean up the test user). A deploy
  is unverified and NOT complete without this login proof.
- Test frontend: the served `index.html` asset hash must match the locally built
  `apps/web/dist/index.html` **and** the referenced asset must answer with a
  real JavaScript content type (an SPA-fallback `text/html` means the asset is
  missing — the copy raced). `scripts/deploy-web-test.sh` runs exactly this
  check automatically after every deploy and fails the deploy on mismatch.
- Prod frontend: `curl -s https://bytescape.social/ | grep -o 'index-[^"]*'`
  (the same served-asset check runs in `scripts/deploy-web-prod.sh`).

## Asset deploy ordering — do not "simplify" it away

`deploy:test:web` and `deploy:prod:web` copy **`assets/` before `index.html`**,
and the assets copy is deliberately additive (no `--delete` before the entry
flip). Why: Caddy serves hashed `/assets/*` with
`Cache-Control: max-age=31536000, immutable` (see `@spa_assets` in the
Caddyfile). A single non-atomic `rsync dist/` has a window where the served
`index.html` already references NEW asset hashes whose files have not landed;
a browser that fetches one in that window receives the SPA fallback
(`index.html` as `text/html`) and caches it **as immutable for a year** — a
permanently black app for that user until a cache-bypassing hard reload. (This
happened on 2026-11-18 during the identity-graph deploys.)

Assets-first ordering removes the window in both directions: new hashes exist
before anything can reference them, and old hashes keep serving to clients
holding the old entry document. The cost is that orphaned asset files
accumulate until pruned.

**Follow-ups (not implemented — owner decision):**
1. Versioned deploy dirs + a symlink flip (`/srv/…/frontend-<build>` +
   `ln -sfn`) — removes the race structurally and makes rollback a link flip;
   prune old versions on a schedule.
2. Drop `immutable` for SPA-fallback responses in Caddy (keep it only when
   `file_server` actually matched a file) — turns any residual race from
   "year-long blackout" into "one reload".

**Prod deploys share this exact race** — the ordering above must be (and is)
present in `scripts/deploy-web-prod.sh` before any prod sync.

## History

- 2026-11-16: a test FE deploy rsynced to `/srv/bytescape/frontend` (prod) by
  mistake. Prod static assets were replaced; the pre-change tree (`edbf13e`) was
  rebuilt and restored. Prod's exact prior artifact had no backup. This doc and
  `deploy:prod:web` exist to make that impossible.
- 2026-11-18: the immutable-cache × non-atomic-rsync race (documented above)
  blacked out a verification browser for a year-long cache TTL. Both web deploy
  scripts now copy `assets/` before `index.html` and self-verify the served
  asset content type.
