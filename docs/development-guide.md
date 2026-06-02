# Bytescape — Development Guide

**Date:** 2026-05-28

## Prerequisites

### Backend
- Rust 1.82+ (edition 2024)
- PostgreSQL 16+
- S3-compatible storage (MinIO for local dev, or local filesystem fallback)

### Frontend
- Node.js 20+
- npm (or pnpm)

## Environment Setup

### Backend

1. Set up PostgreSQL database:
```bash
createdb bytescape
```

2. Create `.env` file in `bytescape-server/`:
```
DATABASE_URL=postgres://user:password@localhost:5432/bytescape
JWT_SECRET=your-secret-here
DOMAIN=bytescape.social
```

3. (Optional) MinIO for local S3:
```bash
docker run -p 9000:9000 -p 9001:9001 minio/minio server /data --console-address ":9001"
```

### Frontend

1. Install dependencies:
```bash
cd bytescape-frontend && npm install
```

## Development Commands

### Backend

```bash
# Start development server (port 8080)
cd bytescape-server && cargo run

# Run tests
cd bytescape-server && cargo test

# Type check
cd bytescape-server && cargo clippy -- -D warnings
```

### Frontend

```bash
# Start Vite dev server (port 1420 in vite.config.ts)
cd bytescape-frontend && npm run dev

# Type check
cd bytescape-frontend && npx tsc --noEmit

# Build for production
cd bytescape-frontend && npm run build

# Preview production build
cd bytescape-frontend && npm run preview
```

## Build Process

### Production Build

1. Build the frontend:
```bash
cd bytescape-frontend && npm run build
# Output: bytescape-frontend/dist/
```

2. Build the backend (for deployment):
```bash
cd bytescape-server && cargo build --release
# Output: bytescape-server/target/release/bytescape-server
```

### Docker Deployment

See `DEPLOYMENT_GUIDE.md` for full Docker deployment instructions. The production setup uses:
- Docker Compose with Postgres 16 + backend + Caddy reverse proxy
- Automatic HTTPS via Let's Encrypt (Caddy handles this)
- Systemd service for process management

## Testing Approach

- **Backend:** Rust integration tests via `cargo test` (14 tests exist)
- **Frontend:** Build-only verification via `npx tsc --noEmit` (no test framework installed)
- **Manual testing:** Visual verification against `localhost:1420`

## Project Conventions

### Backend
- Error handling: `AppError` enum with `IntoResponse` impl for axum
- Database: sqlx query_as with compile-time verification (SQL files at `migrations/`)
- Auth: JWT extracted from `Authorization: Bearer` header
- Background tasks: tokio::spawn with AppState

### Frontend
- No React Router — tab-based navigation with state machine in App.tsx
- No global state library — React hooks + localStorage + custom DOM events
- Single CSS file — no CSS modules or CSS-in-JS
- Cross-component communication: `window.dispatchEvent` with custom events

### Git
- Sprint-based development tracked in kanban board
- One feature per sprint (documented in sprints/)
- No enforced commit conventions

## Known Issues

See `KNOWN_ISSUES.md` and `sprints/user-feedback.md` for full list.

### Critical
- Login flow broken in production (API calls fail)
- Bluesky OAuth PAR: `invalid_client_metadata` (client ID points to localhost)
- Mastodon OAuth: FK constraint fails on callback

### High Priority
- Profile feed filters render but don't actually filter
- Widget grid resize handles broken
- Comment/reply thread expansion not showing replies in context
- Interest bootstrap destroys imported Mastodon hashtag subscriptions

### Known Regressions
- New widget auto-positioning sticks to (0,0) instead of next available slot
- Up/down arrow buttons re-added to widget controls (user wants drag/drop only)
- Mobilizon event descriptions NULL (batch fetch failing silently)
