# Bytescape

**Import your history, find your friends.** Facebook/Instagram archive import → feed → find friends who joined or subscribe to their profiles via RSS.
**Feature-rich social**: Customizable profiles, groups, forums, events, marketplace, video, livestreaming, stories, check-ins (full feature set in development).
**Native dual protocol identity and linking**: ATProto + AP native federation + OAuth account linking.

**Protocol is secondary to UX.** Users do not care about protocols. The protocol delivers the experience; the experience is customizable profiles, groups, forums, events, marketplace. "Bytescape is an AT Protocol application" is meaningless to the user. "Import your Facebook archive and find your friends" is the value proposition.
---

## Core Architecture

```
bytescape.social (server)
├── Rust/Axum Activitypub/AT protocol server
├── Postgres (persistent data)
└── S3-compatible storage (media)

bytescape-web (React SPA)
├── 25 screens, stores, components
└── Vite + TypeScript

tauri-browser/app (future Tauri wrapper)
├── Full web browser with social integration
├── Potential P2P encyrpted messaging app
└── Wraps the same SPA
```

## Project Structure

| Directory | Purpose |
|-----------|---------|
| `bytescape-server/` | Server crate (axum, Postgres, ActivityPub) |
| `bytescape-web/` | Frontend React SPA |
| `tauri-browser/` | Tauri desktop app (future Browser build) |
| `sprints/` | Sprint planning/tracking documents |
| `archive/` | Reference documentation from previous iterations/brainstorms |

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
