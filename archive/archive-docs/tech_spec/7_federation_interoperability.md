## 7. Federation & Interoperability

### 7.1 Dual Protocol Stack

Bytescape federates via both AT Protocol and ActivityPub simultaneously from a single server:

**Client-Side (Tauri app):**
- **AT Protocol:** `atrium` / `bsky-sdk` for Bluesky identity and data operations via XRPC.
- **ActivityPub:** Direct `reqwest` HTTP client for Mastodon API interactions (timelines, posting, DMs). Note: `megalodon-rs` is a Mastodon REST API *client* library — useful as a unified SDK for talking to Mastodon-API-compatible servers, but distinct from the server-side AP implementation.

**Server-Side (`bytescape.social`):**
- **AT Protocol PDS:** Tranquil PDS (Rust, Postgres) — hosts user repositories, serves XRPC endpoints, firehoses to Bluesky Relay. Native `did:web` support, passkeys, 2FA (TOTP/FIDO2), SSO.
- **AP Instance:** Custom `axum` server extending `src-tauri/src/activitypub/` module — multi-user actor registry, persistent follower/following storage (Postgres), inbox/outbox, HTTP signatures, WebFinger, `Move` activity for account migration. GoToSocial is the documented fallback.
- **Sync Bridge:** Internal daemon bridging Iroh blobs ↔ SQL ↔ PDS repos ↔ AP objects. Maps `did:web` ↔ `did:plc` ↔ AP actor URLs.
- **Identity Resolver:** Serves `/.well-known/did.json`, `/.well-known/webfinger`, `/.well-known/atproto-did` from a single endpoint.

### 7.2 Protocol Adapters (Client-Side)
- **AT Protocol:** `bsky-sdk` / `atrium` for Bluesky identity and data
- **ActivityPub:** `reqwest` HTTP client for Mastodon API interactions
- **RSS/Atom:** `feed-rs` + `readability` for blogs and newsletters
- **Email (IMAP/SMTP):** `async-imap` + `lettre` + `mail-parser` for linked email accounts

### 7.3 WASM Web Portal
Public HTTP profiles serve static, blurred previews. Full-fidelity content requires loading a WebAssembly Iroh node in the browser to decrypt the P2P stream.

### 7.4 Webrings & Decentralized Forums
Groups and affiliations operate as cryptographic records rather than hosted spaces.

- **User-Initiated Membership:** A user publishes a `com.platform.webring.member` Lexicon record to their local PDS, pointing to a shared AT-URI that represents the webring or forum.
- **AppView Indexing:** Dedicated indexer components (part of `bytescape-bridge`, mirroring the primary AT Protocol parser architecture) monitor the AT Protocol firehose for these specific record types and stitch independent member nodes together into a navigable loop or unified forum feed.
- **No Central Host Required:** The webring exists as a set of distributed records. Any member can run an indexer to reconstruct the full loop from the firehose. If all indexers go offline, the records still exist on each member's PDS and can be re-indexed at any time.
