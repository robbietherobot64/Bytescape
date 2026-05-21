# Bytescape Roadmap

## Current State (2026-05-21)

The project has been restructured from a Tauri desktop app to a web-first server architecture. The core ActivityPub protocol layer, Postgres schema, auth/signup, and DID identity module are built and tested. Next priority is AP federation (inbox/outbox), then import pipeline, then frontend reconnection.

## Project Structure

| Directory | Purpose |
|-----------|---------|
| `bytescape-server/` | Rust server (axum, Postgres, S3, ActivityPub) |
| `bytescape-web/` | React SPA (intact, needs RestDataProvider) |
| `tauri-browser/` | Archived old Tauri desktop app (future Browser build) |
| `escape-hatch/` | Reboot planning docs |
| `archive-*` | Archived old documentation, prompts, agents |

---

## Done

### Server Foundation
- [x] Project reorganization: `bytescape` → `bytescape-web` + `bytescape-server` + `tauri-browser/`
- [x] Server crate: Cargo.toml, axum skeleton, Postgres schema (8 tables), config, error types
- [x] DB layer: Full CRUD for users, ap_actors, posts, media, follows, followers, import_sessions, delivery_queue
- [x] AP types: ActivityStreams protocol types (ApObject, ApActivity, ApCollection, ApMediaLink, ApTag, ApPublicKey, ApSource)
- [x] AP actor: `ApActor`, `to_activitystreams()` JSON-LD serialization, PEM key encoding
- [x] AP signatures: HTTP Signature signing (POST + GET), verification, header parsing
- [x] AP WebFinger: JRD generation, axum handler for `/.well-known/webfinger`
- [x] AP activities: Builder functions (Create, Follow, Accept, Like, Announce), NoteContent adapter
- [x] Ed25519 key operations: generate, hex store, sign, verify, PEM encode/decode (no Iroh)
- [x] Axum endpoints: GET /@{username}, /.well-known/webfinger, /api/health

### Auth & Signup
- [x] Auth module: password hashing (Argon2id), JWT creation/validation (30-day expiry)
- [x] REST API: POST /api/auth/signup (email+password+public key → user + AP actor atomically)
- [x] REST API: POST /api/auth/login (email+password → JWT)
- [x] 11 server tests passing

### Identity & DID
- [x] `did:web:{username}.bytescape.social` DID Document generation
- [x] Subdomain model for multi-user DIDs
- [x] DID Document includes Ed25519 Multikey, ActivityPub service endpoint, `alsoKnownAs`
- [x] API endpoint: GET /api/identity/did?username={user}
- [x] `alsoKnownAs` loaded from DB, integrated into AP actor document
- [x] `hex_to_did_key()` converts hex keys to `did:key:z...` multibase format
- [x] 14 server tests passing

### Cleanup
- [x] Archived old `docs/` (80+ files), `agent/` (v4-v32 prompts), old patch scripts, build caches
- [x] New README.md, ROADMAP.md, KNOWN_ISSUES.md
- [x] Updated .gitignore

---

## Current Sprint — AP Federation

### Inbox Handler
- [ ] POST /@{username}/inbox — receive activities from remote servers
- [ ] HTTP signature verification on incoming requests
- [ ] Activity routing: Follow → accept, Create → store post, Like → record

### Outbox Handler
- [ ] GET /@{username}/outbox — paginated published activities from Postgres
- [ ] Activity creation on post/follow/like

### Outbound Delivery
- [ ] POST signed activities to remote inboxes
- [ ] Worker queue with retry + exponential backoff
- [ ] Follow/Followers collection endpoints

### Verification
- [ ] Integration tests with external AP servers (Mastodon test suite)

---

## Upcoming Sprints

| Sprint | Priority | Description |
|--------|----------|-------------|
| Import Pipeline | Next | Facebook JSON parser, Bluesky AT fetcher, async background jobs |
| Frontend Reconnection | Next | RestDataProvider, wire up auth + profile to server API |
| Recovery Escrow | Next | Port from old keychain_encrypted.rs |
| Bluesky OAuth Signup | Next | Sign up with Bluesky as alternative to email |
| Custom Profiles | Future | Theme picker, widget system, custom pages |
| Bytescape Browser | Future | Tauri desktop app with browser chrome |
| AT Protocol Bridge | Future | Bluesky PDS hosting, cross-protocol identity |

## Past Sprint History (Archived)

Old sprint prompts (v28-v32) and the full technical spec (120KB) are in `archive-*` directories. The identity-first architecture design doc is in `archive-docs/tech_spec/identity-first-architecture.md`.
