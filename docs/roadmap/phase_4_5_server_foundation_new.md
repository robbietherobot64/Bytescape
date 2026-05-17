## Phase 4.5: Server Foundation 🖥️🌐 (NEW)
**Goal:** Deploy `bytescape.social` as a unified server hosting AT Protocol PDS + ActivityPub instance + Iroh relay. Single Docker Compose stack. Serves identity resolution endpoints. Enough for the developer to migrate their own accounts as proof-of-concept.

**Duration:** 4-6 weeks with 2 agents parallel. **Invite-only launch.**

> **Architecture:** One server, dual protocol stacks. AT Proto PDS (Tranquil PDS — Rust, Postgres) and a custom `axum` AP server (extending existing 8-file, 1,636-line AP module) share identity resolution, storage, and the Sync Bridge to Iroh. Self-hosted initially on developer hardware behind Cloudflare Tunnel or Tailscale Funnel, with the same Docker Compose stack scaling to a commercial VPS when needed. Full architecture doc: `.github/agents/prompts/systems-dual-engine-architecture-2026-03-25.md`. Setup guide: `docs/SELF-HOSTING-GUIDE.md`.

> **Key Decisions:**
> - **PDS:** Tranquil PDS (Rust, Postgres, native `did:web` support, single binary). Official PDS (Node.js, SQLite) is the documented fallback. Repo: `tangled.org/tranquil.farm/tranquil-pds`.
> - **AP Instance:** Custom `axum` server extending the existing AP module. GoToSocial is the documented fallback if custom route proves too slow.
> - **Initial deployment:** Self-hosted on developer hardware. Docker Compose only — no managed cloud dependencies.
> - **Launch policy:** Invite-only (`PDS_INVITE_REQUIRED=true`).

### Identity Architecture

Every Bytescape user gets a `did:web:bytescape.social:{username}` as their universal umbrella identity. The DID Document links all protocol-specific identities:

| Protocol | Native Identifier | Resolution |
|----------|-------------------|------------|
| **Umbrella** | `did:web:bytescape.social:{username}` | `/.well-known/did.json` — ties everything together |
| **AT Protocol** | `did:plc:abc...` | Real PLC registered at `plc.directory`, service endpoint → `pds.bytescape.social` |
| **ActivityPub** | `https://bytescape.social/@username` | Standard AP actor. WebFinger: `acct:username@bytescape.social`. No DID fabrication. |
| **P2P / Iroh** | `did:key:z6Mk...` | Self-certifying from Ed25519 keypair. Used for P2P sync, device pairing, vault signing. |

**DID Hierarchy (replaces current 5-level `get_owner_did()` fallback):** ✅ *Implemented — Sprint v11 (`baf72a4`). `get_owner_did()` simplified to 3-level fallback. Fabricated `did:plc` removed. Startup migration converts existing keychains.*
```
1. did:web:bytescape.social:{username}     ← Set when username is chosen. Permanent.
2. did:plc:...                              ← ONLY real Bluesky DID (from PLC directory)
3. did:key:z6Mk...                          ← P2P/offline only (from Iroh Ed25519 keypair)
```

**Custom Domain Handles:** Users can bring their own domain as both an AT Protocol handle (`@alice.com` via `/.well-known/atproto-did`) and a fediverse handle (`@alice@alice.com` via WebFinger delegation). This makes personal websites the user's fediverse identity — a core differentiator.

### Infrastructure Tasks (Track I — new)

| ID | Task | Description | Effort |
|----|------|-------------|--------|
| **I-1** | Docker Compose scaffold | `caddy` + `postgres` + empty slots for PDS/AP/relay services. Caddy config with wildcard TLS for `*.bytescape.social`. | 2-3 days |
| **I-2** | Deploy Tranquil PDS | Configure and deploy Tranquil PDS pointed at Postgres. Verify XRPC health endpoint, account creation via `goat` CLI, WebSocket firehose. | 3-5 days |
| **I-3** | Deploy custom AP server | Build `axum` server binary extending existing AP module. Multi-user actor registry, persistent follower/following storage (Postgres), inbox POST handler, outbox GET, WebFinger resolution. Verify basic federation with external Mastodon instance. | 2-3 weeks |
| **I-4** | Identity resolver | Serve `/.well-known/did.json` generating `did:web` documents dynamically from user records. Serve `/.well-known/webfinger` routing to PDS (AT handle resolution) or AP server (acct resolution). | 3-5 days |
| **I-5** | Iroh relay daemon | Rust binary using `iroh` crate. Accepts encrypted blob uploads from edge clients, stores in content-addressed filesystem, serves on request. No decryption — blind relay only. | 1-2 weeks |
| **I-6** | Sync Bridge MVP | Internal daemon: (a) watches PDS firehose → packages as Iroh blobs for edge sync; (b) accepts Iroh blobs from edge clients → creates PDS repo records; (c) translates AP inbox messages → Iroh blobs for offline edge users. | 2-3 weeks |
| **I-7** | DNS + domain setup | Configure `bytescape.social` A records, wildcard subdomain, MX (for future email), Caddy auto-TLS. | 1 day |

### Backend Tasks (Track A)

| ID | Task | Description | Effort |
|----|------|-------------|--------|
| **A-S1** | Identity migration (keychain) | Remove `generate_platform_plc()`. Migrate `LinkedAccount.identifier` to platform-native IDs (`acct:user@instance` for Mastodon, actor URL for AP). Simplify `get_owner_did()` to 3-level hierarchy. Startup migration function + tests. *(Subsumes Open Issue: "Identity Architecture — 3 Critical Inconsistencies")* | 3-5 days | ✅ *(Sprint v11 — `baf72a4`)* |
| **A-S2** | Tauri ↔ Relay sync commands | New commands: `relay_connect`, `relay_push_blob`, `relay_pull_pending`, `relay_register_push_token`, `relay_sync_status`. Edge client pushes/pulls encrypted blobs to/from relay via existing `bytescape/1.0` ALPN. | 1-2 weeks | 🔶 Stubs registered (`baf72a4`), impl pending relay deployment |
| **A-S3** | PDS account provisioning | Tauri command `provision_pds_account` — creates account on Bytescape PDS via XRPC, stores credentials in keychain, updates `did:plc` if needed. | 3-5 days | 🔶 Stub registered (`baf72a4`), impl pending PDS deployment |
| **A-S4** | AP actor provisioning | Tauri command `provision_ap_actor` — creates account on custom AP server via API, links to `did:web`, stores credentials. | 3-5 days | 🔶 Stub registered (`baf72a4`), impl pending AP server deployment |

### Frontend Tasks (Track B)

| ID | Task | Description | Effort |
|----|------|-------------|--------|
| **B-S1** | DataProvider interface | Define `DataProvider` TypeScript interface (`getFeed()`, `getProfile()`, `sendPost()`, etc.). Implement `TauriDataProvider` wrapping existing `invoke()` calls. Backwards-compatible refactor — no behavior changes. | 1 week | ✅ *(Sprint v11 — `3b83ae8`)* |
| **B-S2** | Server account setup UI | Settings screen section: "Bytescape Social" — provision PDS + AP accounts, show migration status, link/unlink, custom domain setup wizard. | 3-5 days | ✅ *(Sprint v11 — `ba05daa`)* |
| **B-S3** | Relay status indicator | UI indicator showing relay connection status (connected/syncing/offline). Unread count from relay for items received while app was closed. | 2-3 days | ✅ *(Sprint v11 — `88b2d38`)* |

### Client Architecture: Adapter Pattern

The React frontend compiles into three targets from the same component tree via the `DataProvider` interface:

| Provider | Target | Data Source | Auth |
|----------|--------|-------------|------|
| `TauriDataProvider` | Desktop + Mobile (Tauri) | Local Rust backend via `invoke()` | Keychain (local) |
| `RestDataProvider` | Web app (bytescape.social) | Server REST API via `fetch()` | JWT/OAuth (server) |
| `WasmProvider` | Visitor portal (read-only) | Iroh WASM node fetching public blobs | None (public only) |

```bash
pnpm build:tauri      → TauriDataProvider injected, outputs Tauri bundle
pnpm build:web        → RestDataProvider injected, outputs static SPA
pnpm build:portal     → WasmProvider injected, outputs visitor portal
```

### Account Migration Flows

**Bluesky → Bytescape PDS:**
1. Deploy PDS at `pds.bytescape.social` → registers with Bluesky Relay (`bsky.network`)
2. User initiates migration via `com.atproto.server.requestAccountMove` on source PDS
3. Bytescape PDS imports full repo via `com.atproto.server.importRepo`
4. User signs PLC rotation operation → `plc.directory` updates service endpoint
5. Bluesky network routes all traffic through `pds.bytescape.social`

**Mastodon → Bytescape AP:**
1. User creates account on `bytescape.social` AP instance
2. AP actor document gets `alsoKnownAs: ["acct:user@old-instance"]`
3. User triggers `Move` from old instance → followers auto-transferred
4. (Optional) Export old archive → import into vault via existing pipeline

---
