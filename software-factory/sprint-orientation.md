# Bytescape Repo — Sprint Orientation

Attached to every sprint launch. Read this BEFORE starting. This is environment
knowledge, not the task — the TASK in the sprint brief is what you are judged on.

## Repo layout
- `bytescape-server/` — Rust/Axum API (the backend). `src/`: `main.rs` (bootstrap +
  router), `config.rs` (env config), `error.rs`, `db/` (sqlx row structs + schema
  knowledge), plus future `api/`, `auth/`, `pds/`, `oauth/`, `appview/` modules per
  AD-02 (create them as the task requires).
- `bytescape-frontend/` — React/Vite frontend. THIS IS THE BUILD BASE: the
  launcher stages the full v1 frontend here at sprint launch, so the code you see
  under `src/` is the working product, not a blank scaffold. For app (frontend)
  sprints this is your primary edit target. Build/dev with `npm install && npm run dev`.
- `wiki/` — product + design docs: `product/prd.md`, `design/screens/*.md`,
  `architecture/decisions.md` (AD-00..13 — READ the ADs your brief cites BEFORE
  coding), `backend/database.md`.
- `_ref/` — ARCHIVE: the original v1 source (`_ref/bytescape-frontend/`,
  `_ref/bytescape-server/`), sprint postmortems (`_ref/sprints/`), design docs.
  Read-only reference for prior art/history. NOTE: the current build base for the
  frontend is the v1 code staged into `bytescape-frontend/` by the launcher — do
  NOT edit `_ref/` directly.
- `docs/` — tooling/ops docs. `software-factory/` — the factory itself (dashboard,
  runner). `codedebrief-out/` — generated models. `db/`, `logs/` — live data.

## Guardrails
- You may READ anything: `wiki/`, `docs/`, `_ref/`, `codedebrief-out/`, `migrations/`.
- WRITE/EDIT only what the sprint brief's Scope allows — for frontend sprints that
  is `bytescape-frontend/src/**` (the staged v1 base) and for backend sprints
  `bytescape-server/src/**` + tests. NEVER edit `software-factory/`, `db/`, `logs/`,
  `codedebrief-out/`, `wiki/`, `docs/`, `_ref/`, or `.env` files. `_ref/` is a
  read-only archive — the editable frontend base lives in `bytescape-frontend/`.
- Never commit: `software-factory/db/trace.db`, `software-factory/logs/`,
  `software-factory/plane.local.json`, any `.env`.

## Backend: how it runs
- Stack: Rust edition 2024, axum 0.8, tokio, sqlx 0.8 (Postgres), serde.
  `bytescape-server/Cargo.toml` already includes secp256k1 + ed25519-dalek
  (signing), jsonwebtoken, argon2, multibase, blake3 — check before adding deps.
- Postgres is RUNNING on `localhost:5432` (database `bytescape`). Migrations
  001-009 live in `bytescape-server/migrations/` and run automatically at startup
  (embedded via `include_str!`, `CREATE TABLE IF NOT EXISTS`, idempotent). DO NOT
  write new migrations unless the brief says so — the schema for your task likely
  exists already.
- Run:
  ```
  cd bytescape-server
  cp ../.env.example .env     # then edit PORT (see below)
  cargo run
  ```
  `dotenvy` loads `.env` from the server's CWD. `DATABASE_URL` and `JWT_SECRET`
  are required (panic if missing); `.env.example` provides dev values.
- **PORT: the default is 8080, but Plane occupies 8080 on this machine.** Use
  `PORT=8085` locally: `PORT=8085 cargo run`. Verify with
  `curl http://localhost:8085/api/health` → `{"status":"ok",...}`.
- Verify: `cargo check` / `cargo test`. Integration tests in `tests/` need the
  running Postgres.
- DB row structs for users, PDS accounts, appview, etc. already exist in
  `src/db/*.rs` (e.g. `src/db/pds.rs` has `PdsAccountRow`) — REUSE them, do not
  redefine.
