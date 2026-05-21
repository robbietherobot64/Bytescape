# Bytescape

**Take your digital life with you.**

Bytescape is a federated social network that lets you import your history from any platform — Facebook, Bluesky, Instagram, Mastodon, Twitter — and continue from where you left off. Your imported posts, photos, and connections become part of your living presence on a new, sovereign home on the web.

---

## Core Architecture

```
bytescape.social (server)
├── Rust / Axum ActivityPub server
├── Postgres (persistent data)
└── S3-compatible storage (media)

bytescape-web/ (React SPA)
├── 25 screens, stores, components
└── Vite + TypeScript

tauri-browser/ (future Tauri wrapper)
├── Full web browser with social integration
└── Wraps the same SPA
```

## Project Structure

| Directory | Purpose |
|-----------|---------|
| `bytescape-server/` | Server crate (axum, Postgres, ActivityPub) |
| `bytescape-web/` | Frontend React SPA |
| `tauri-browser/` | Tauri desktop app (future Browser build) |
| `escape-hatch/` | Planning documents |
| `archive/` | Reference documentation (preserved for continuity) |

## Status

Server: AP protocol layer, Postgres schema, auth/signup, DID identity, AP WebFinger, HTTP signatures. Ready for federation endpoints.

Frontend: React SPA intact. Needs `RestDataProvider` to connect to server REST API.

## Running

```bash
# Server (requires Postgres)
cd bytescape-server && cargo run

# Frontend (development)
cd bytescape-web && pnpm dev
```

## License

MIT
