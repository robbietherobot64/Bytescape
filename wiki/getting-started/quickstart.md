# Quickstart

Get Bytescape running locally in ~10 minutes.

## Prerequisites

- **Rust** (1.82+) — [rustup.rs](https://rustup.rs/)
- **Node.js** (20+) — [nodejs.org](https://nodejs.org/)
- **Docker** (for Postgres + MinIO) — [docker.com](https://docker.com/)

## 1. Clone and start services

```bash
git clone https://github.com/your-org/bytescape.git
cd bytescape

# Start Postgres + MinIO
docker compose up -d
```

## 2. Configure environment

```bash
cp .env.example .env
# Edit .env if needed — defaults work for local dev
```

Key variables:
- `DATABASE_URL` — Postgres connection string (default: `postgres://bytescape:bytescape@localhost:5432/bytescape`)
- `JWT_SECRET` — Any random string (used for signing JWTs)
- `REQUIRE_INVITE_CODE` — Set to `false` for local dev (no invite code needed to sign up)

## 3. Start the backend

```bash
cd bytescape-server
cargo run
```

Server starts on `http://localhost:8080`. Verify:
```bash
curl http://localhost:8080/api/health
# → {"status":"ok","version":"0.2.0"}
```

## 4. Start the frontend

```bash
cd bytescape-frontend
npm install
npm run dev
```

Frontend starts on `http://localhost:1420`. Open in browser.

## 5. Create an account

```bash
curl -X POST http://localhost:8080/api/auth/signup \
  -H "Content-Type: application/json" \
  -d '{"username":"testuser","email":"test@example.com","password":"password123","public_key":"0000000000000000000000000000000000000000000000000000000000000000"}'
```

## Project Structure

```
bytescape/
├── bytescape-server/       # Rust backend (Axum + Postgres)
│   ├── src/
│   │   ├── main.rs         # Entry point
│   │   ├── config.rs       # Environment configuration
│   │   ├── error.rs        # Unified error types
│   │   ├── pds/            # AT Protocol PDS implementation
│   │   ├── appview/        # Derived index + query APIs
│   │   ├── api/            # REST API for frontend
│   │   ├── auth/           # JWT, passwords, refresh tokens
│   │   ├── db/             # Database access layer
│   │   ├── oauth/          # OAuth clients (Bluesky, Mastodon)
│   │   └── oauth_server/   # ATProto OAuth server
│   ├── migrations/         # SQL migration files
│   └── Cargo.toml
├── bytescape-frontend/     # React SPA
│   ├── src/
│   │   ├── main.tsx        # Entry point
│   │   ├── App.tsx         # Root component
│   │   ├── components/     # Shared components
│   │   ├── screens/        # Page-level components
│   │   └── utils/          # API client, helpers
│   └── package.json
├── wiki/                   # This documentation
├── docker-compose.yml      # Local dev services
└── .env.example            # Environment template
```

## Common Commands

| Command | Location | What it does |
|---------|----------|-------------|
| `cargo run` | `bytescape-server/` | Start backend on port 8080 |
| `cargo test` | `bytescape-server/` | Run Rust tests |
| `cargo clippy` | `bytescape-server/` | Run linter |
| `npm run dev` | `bytescape-frontend/` | Start Vite dev server on port 1420 |
| `npm run build` | `bytescape-frontend/` | Production frontend build |
| `npx tsc --noEmit` | `bytescape-frontend/` | TypeScript type check |
| `docker compose up -d` | root | Start Postgres + MinIO |
| `docker compose down -v` | root | Stop and destroy data |
