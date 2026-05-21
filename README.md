# Bytescape

**Take your digital life with you.**

Bytescape is a federated social network that lets you import your history from any platform — Facebook, Bluesky, Instagram, Mastodon, Twitter — and continue from where you left off. Your imported posts, photos, and connections become part of your living presence on a new, sovereign home on the web.

---

## Core Architecture

```
bytescape.social (server)
├── Rust / Axum ActivityPub server
├── Postgres (all persistent data)
└── S3-compatible object storage (media)

bytescape-web/ (React SPA)
├── 25 screens, stores, components
├── Vite + TypeScript
└── Connects to server via REST API

tauri-browser/ (archived — future desktop app)
├── Full web browser with social integration
└── Wraps the same SPA with browser chrome
```

## Project Structure

| Directory | Purpose |
|-----------|---------|
| `bytescape-server/` | Server crate (axum, Postgres, ActivityPub) |
| `bytescape-web/` | Frontend React SPA |
| `tauri-browser/` | Archived Tauri desktop app (for future Browser build) |
| `escape-hatch/` | Reboot planning documents (architecture, server plan, scavenging) |
| `archive-*` | Archived old documentation (preserved for reference) |

## Status

Server: Core AP protocol layer (actor documents, signatures, WebFinger, activities). Postgres schema with 8 tables. Route stubs for auth, profile, feed, vault.

Frontend: Intact from v29. Needs `RestDataProvider` to connect to server API instead of Tauri IPC.

## Running

```bash
# Server (requires Postgres + MinIO)
cd bytescape-server && cargo run

# Frontend (development)
cd bytescape-web && pnpm dev
```

## License

MIT
