# Bytescape Roadmap

## Current State

Bytescape is a federated social network where imported digital history becomes part of your living presence on the web. The server is built with auth, identity, and AP federation. The frontend SPA needs to be reconnected to the server REST API.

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
- Axum server skeleton, Postgres schema (8 tables), config, error types
- DB CRUD: users, ap_actors, posts, media, follows, followers, import_sessions, delivery_queue
- AP types, actor, signatures, WebFinger, activities, ed25519 key ops
- Axum endpoints: GET /@{username}, /.well-known/webfinger, /api/health
- 14 server tests

### Auth & Signup
- Password hashing (Argon2id), JWT creation/validation (30-day expiry)
- POST /api/auth/signup (email+password+public key → user + AP actor)
- POST /api/auth/login (email+password → JWT)

### Identity & DID
- `did:web:{username}.bytescape.social` DID Document generation
- DID Document with Ed25519 Multikey, ActivityPub service endpoint, `alsoKnownAs`
- GET /api/identity/did?username={user}
- `alsoKnownAs` loaded from DB, injected into AP actor output

### AP Federation
- POST /@{username}/inbox — receives activities, HTTP signature verification
- Activity routing: Follow → auto-accept + store follower, Create → store post, Undo(Follow) → remove follower
- GET /@{username}/outbox — paginated OrderedCollection from Postgres
- GET /@{username}/followers — follower actor IDs
- GET /@{username}/following — followed actor URLs
- Remote actor public key + inbox fetching for verification and Accept responses

### Project
- Clean structure: server, web, tauri-browser, archive
- README, ROADMAP, KNOWN_ISSUES

## Current Sprint — Frontend Reconnection

The frontend SPA now connects to the server REST API. Both run on localhost in development.

- [x] Implement api.ts — universal bridge (Tauri IPC fallback, server fetch for web)
- [x] Wire up checkAuth() startup path to use server JWT auth
- [x] Wire up login/logout to server REST API
- [x] Replace all direct invoke() calls in App.tsx with api() wrapper
- [x] Proxy-based RestDataProvider with 170+ method fallbacks
- [x] Server S3 vars made optional for local development

## Upcoming

| Sprint | Description |
|--------|-------------|
| Outbound Delivery | Signed POST activities to remote inboxes, retry queue |
| Import Pipeline | Facebook JSON parser, Bluesky AT fetcher |
| Recovery Escrow | Port key recovery from existing code |
| Bluesky OAuth Signup | Sign up with Bluesky as alternative |
| Custom Profiles | Theme picker, widget system |
| Bytescape Browser | Tauri desktop app |
| AT Protocol Bridge | Bluesky PDS hosting |
