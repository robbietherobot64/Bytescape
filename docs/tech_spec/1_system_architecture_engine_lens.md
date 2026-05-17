## 1. System Architecture: Engine & Lens

The system follows an unbundled design, separating heavy data processing from the user interface.

### 1.1 Bytescape Bridge (The Engine)
A headless backend service (`bytescape-bridge`) running locally on the user's device.
- **Role:** Manages the local database, P2P networking (`iroh`), cryptographic keys, and protocol bridges.
- **Capabilities:**
    - **Universal Ingestion:** Scrubs and normalizes data from Bluesky, ActivityPub, RSS, and legacy archives (Facebook/Twitter JSON).
    - **P2P Transport:** Encrypted communication via Iroh.
    - **Storage:** Manages the "Vault" (universal content store) using Willow-compatible data structures.

### 1.2 Bytescape (The Frontends)
Lightweight UI clients that plug into the Bridge.
- **Role:** Query the local database and render data through specific "Lenses".
- **Lenses:** Specialized views for different content types (e.g., a "Chat Lens" for DMs, a "Gallery Lens" for photos, a "Reader Lens" for articles), unified under a multifunctional application shell initially, with single function spinoff apps down the line.
- **Tech Stack:** Tauri v2 (Desktop/Mobile), React, TypeScript.

### 1.3 Bytescape Server (The Cloud Extension)
A unified server deployment at `bytescape.social` extending the local-first app into a hybrid platform. The server is always a blind relay for sovereign data — the desktop/mobile client remains the data authority.

- **Components:**
    - **AT Protocol PDS** (Tranquil PDS — Rust, Postgres): Hosts user repositories, serves XRPC, firehoses to Bluesky Relay. Native `did:web` support, passkeys, 2FA (TOTP/FIDO2), SSO.
    - **ActivityPub Instance** (custom `axum` server extending `src-tauri/src/activitypub/`): Federates with Mastodon/Lemmy/Threads, handles inbox/outbox/WebFinger.
    - **Iroh Relay**: Encrypted store-and-forward for edge clients, mobile push wakeup, P2P relay. No decryption — blind relay only.
    - **Sync Bridge**: Internal daemon translating between Iroh blobs ↔ SQL ↔ PDS repos ↔ AP objects.
    - **Identity Resolver**: Serves `/.well-known/did.json`, `/.well-known/webfinger`, `/.well-known/atproto-did`.
    - **Web Portal** (optional): Read-only public profiles via WASM Iroh client + React SPA.
    - **Caddy**: Reverse proxy with auto-TLS and wildcard `*.bytescape.social` subdomains.

- **Deployment:** Docker Compose stack (`caddy` + `postgres` + `pds` + `ap-server` + `iroh-relay` + `sync-bridge`). Self-hostable on any x86_64/arm64 with 2GB RAM. Initial deployment on developer hardware behind Cloudflare Tunnel.

- **Privacy Model:** No two-class privacy. Every user (web, desktop, mobile) gets client-side key generation and encrypted storage. Web users who opt into server-managed convenience get clearly disclosed trade-offs.

### 1.4 Client Adapter Pattern

The React frontend compiles into three targets from the same component tree:

| Provider | Target | Data Source | Auth |
|----------|--------|-------------|------|
| `TauriDataProvider` | Desktop + Mobile (Tauri) | Local Rust backend via `invoke()` | Keychain (local) |
| `RestDataProvider` | Web app (`bytescape.social`) | Server REST API via `fetch()` | JWT/OAuth (server) |
| `WasmProvider` | Visitor portal (read-only) | Iroh WASM node fetching public blobs | None (public only) |

All three share the same component tree, styles, and themes. Build-time flag selects the provider.
