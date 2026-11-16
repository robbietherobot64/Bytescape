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

`deploy:prod:web` refuses unless `PROD_DEPLOY=1` is set, prints the SSH host and
root it is about to write, and requires the operator to type the target host
name before it builds or copies anything. Do not bypass it.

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
- Test frontend: the served `index.html` asset hash must match the locally built
  `apps/web/dist/index.html`.
- Prod frontend: `curl -s https://bytescape.social/ | grep -o 'index-[^"]*'`.

## History

- 2026-11-16: a test FE deploy rsynced to `/srv/bytescape/frontend` (prod) by
  mistake. Prod static assets were replaced; the pre-change tree (`edbf13e`) was
  rebuilt and restored. Prod's exact prior artifact had no backup. This doc and
  `deploy:prod:web` exist to make that impossible.
