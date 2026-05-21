# Bytescape Roadmap

## Current State

Bytescape is a federated social network where imported digital history becomes part of your living presence on the web. The server is built and tested. Next: federation endpoints.

## Project Structure

| Directory | Purpose |
|-----------|---------|
| `bytescape-server/` | Rust server (axum, Postgres, ActivityPub) |
| `bytescape-web/` | Frontend React SPA |
| `tauri-browser/` | Desktop app (future Browser build) |
| `escape-hatch/` | Planning documents |
| `archive/` | Reference documentation |

---

## Done

### Server Foundation
- [x] Server crate: Cargo.toml, axum skeleton, Postgres schema (8 tables), config, error types
- [x] DB layer: Full CRUD for users, ap_actors, posts, media, follows, followers, import_sessions, delivery_queue
- [x] AP types: ActivityStreams protocol types (ApObject, ApActivity, ApCollection, ApMediaLink, ApTag, ApPublicKey, ApSource)
- [x] AP actor: `ApActor`, `to_activitystreams()` JSON-LD serialization, PEM key encoding
- [x] AP signatures: HTTP Signature signing (POST + GET), verification, header parsing
- [x] AP WebFinger: JRD generation, axum handler for `/.well-known/webfinger`
- [x] AP activities: Builder functions (Create, Follow, Accept, Like, Announce), NoteContent adapter
- [x] Ed25519 key operations: generate, hex store, sign, verify, PEM encode/decode
- [x] Axum endpoints: GET /@{username}, /.well-known/webfinger, /api/health
- [x] 14 server tests passing

### Auth & Signup
- [x] Auth module: password hashing (Argon2id), JWT creation/validation (30-day expiry)
- [x] REST API: POST /api/auth/signup (email+password+public key → user + AP actor)
- [x] REST API: POST /api/auth/login (email+password → JWT)

### Identity & DID
- [x] `did:web:{username}.bytescape.social` DID Document generation
- [x] DID Document with Ed25519 Multikey, ActivityPub service endpoint, `alsoKnownAs`
- [x] API endpoint: GET /api/identity/did?username={user}
- [x] `alsoKnownAs` loaded from DB, injected into AP actor output
- [x] `hex_to_did_key()` converts hex keys to `did:key:z...` multibase

### Project
- [x] Clean project structure: server, web, tauri-browser, archive
- [x] README, ROADMAP, KNOWN_ISSUES up to date

---

## Done — AP Federation

- [x] POST /@{username}/inbox — receives activities from remote servers
- [x] HTTP signature verification on incoming requests
- [x] Activity routing: Follow → accept + store follower, Create → store post, Undo(Follow) → remove follower
- [x] GET /@{username}/outbox — paginated published activities from Postgres
- [x] GET /@{username}/followers — returns follower actor IDs
- [x] GET /@{username}/following — returns followed actor URLs
- [x] Remote actor public key fetching for signature verification
- [x] Remote actor inbox fetching for Follow Accept responses
- [x] Outbound delivery stub (accept Follow → send Accept, not yet implemented)
- [x] 14 server tests passing

---

## Upcoming Sprints

| Sprint | Description |
|--------|-------------|
| Import Pipeline | Facebook JSON parser, Bluesky AT fetcher, async import jobs |
| Frontend Reconnection | RestDataProvider, wire up auth + profile to server API |
| Recovery Escrow | Port key recovery from existing code |
| Bluesky OAuth Signup | Sign up with Bluesky as alternative to email |
| Custom Profiles | Theme picker, widget system, custom pages |
| Bytescape Browser | Tauri desktop app with browser chrome |
| AT Protocol Bridge | Bluesky PDS hosting, cross-protocol identity |

---

## Verification

All server code compiles (`cargo check`) and 14 tests pass. Frontend compiles (`npx tsc --noEmit`) and 31 tests pass.
