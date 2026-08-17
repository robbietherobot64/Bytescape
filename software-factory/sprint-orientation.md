# Bytescape — Canonical Build Orientation (PINNED 2026-08-17)

> **This file is the source of truth for what gets built and run.** Any agent,
> session, or script that contradicts this file is wrong. When in doubt, read
> this, then verify against the live process (`ss -tlnp`) — not against
> directory names or old briefs.

## The one canonical product tree

| Component | Path (ONLY this) | Status |
|---|---|---|
| Frontend | `bytescape-frontend/` | git-tracked, builds to `dist/`, served on `:8099` |
| Backend | `bytescape-server/` (v0.2.0) | git-tracked, built to `target/debug/`, serves `:8091` |
| Live DB | Postgres `bytescape_v1` (data lives here) | owned by user `bytescape` |

**Public route:** cloudflared sends `test.bytescape.social` `/api/*`, `/oauth/*`,
`/.well-known/*` → `localhost:8091`; everything else → `:8099` (SPA).

## Rules (non-negotiable)

1. **One project, one set of files.** All product code lives in the two paths
   above. Sprints/worktrees build isolated copies under `/tmp/sf-sandbox/` and
   merge back — those are the ONLY sanctioned parallel builds.
2. **`_ref/` is a read-only reference archive.** NEVER build, run, deploy, or
   stage anything from `_ref/`. It is old code kept for reference while the
   current build is rebuilt from it. Nothing serves from `_ref` ever again.
3. **The live server entry** is the supervised process `v1server`, running
   `bytescape-server/target/debug/bytescape-server` on `:8091` with env from
   the live spec (DB `bytescape_v1`). Do not create competing servers.
4. **Never commit**: `.env`, `uploads/`, `backups/`, `target/`, `trace.db`,
   or any secret/tokens.
5. **DB changes to `bytescape_v1` require a pre-change `pg_dump` backup** into
   `_ref/bytescape-server/backups/` (ignored dir) and user notification.

## History (why this file exists)

On 2026-08-16/17 a stale `_ref/bytescape-server` (v0.1.0) binary was serving
`:8091` while the factory deployed the current v0.2.0 build to `:8090` (not the
public route). Two days of user testing ran against old code because of it.
Never trust a process's existence as proof it's the right build — verify the
binary path and the tree it came from.
