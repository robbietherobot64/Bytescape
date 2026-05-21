# Bytescape Roadmap

## Current State (2026-05-21)

The project has undergone a reboot: the old Tauri desktop-first architecture has been restructured into a web-first server architecture. The core AP protocol layer is extracted and working. The frontend SPA is intact but needs reconnection to the server API.

The old codebase (80+ tech spec files, 110+ Tauri commands, per-platform connectors) has been archived for reference. The new project structure is clean and navigable.

## Project Structure

| Directory | Purpose |
|-----------|---------|
| `bytescape-server/` | Rust server (axum, Postgres, S3, ActivityPub) |
| `bytescape-web/` | React SPA (intact from v29, needs RestDataProvider) |
| `tauri-browser/` | Archived old Tauri desktop app (future Browser build) |
| `escape-hatch/` | Reboot planning docs (design decisions, architecture, server plan) |
| `archive-*` | Archived old documentation, prompts, agents |

---

## Done — Server Foundation (May 2026)

- [x] Project reorganization: `bytescape` → `bytescape-web` + `bytescape-server` + `tauri-browser/`
- [x] Server crate: Cargo.toml, axum skeleton, Postgres schema (8 tables), config, error types
- [x] DB layer: Full CRUD for users, ap_actors, posts, media, follows, followers, import_sessions, delivery_queue
- [x] AP types: ActivityStreams protocol types (ApObject, ApActivity, ApCollection, ApMediaLink, ApTag, ApPublicKey, ApSource)
- [x] AP actor: `ApActor` struct, `to_activitystreams()` JSON-LD serialization, PEM key encoding
- [x] AP signatures: HTTP Signature signing (POST + GET), verification, header parsing, signing string reconstruction
- [x] AP WebFinger: JRD generation, axum handler for `/.well-known/webfinger?resource=acct:user@domain`
- [x] AP activities: Builder functions (Create, Follow, Accept, Like, Announce), NoteContent adapter replacing old BytescapeItem
- [x] Ed25519 key operations: generate, hex store, sign, verify, PEM encode/decode (ed25519-dalek, no Iroh dependency)
- [x] Axum endpoints: GET /@{username} (actor document), /.well-known/webfinger
- [x] 11 server tests passing (actor creation, serialization, PEM structure, PEM roundtrip, signature sign+verify)
- [x] Frontend compiles clean (`npx tsc --noEmit` passes, 31 tests pass)
- [x] Old "Dipper" reference removed from index.html
- [x] Temp patch scripts and build caches cleaned

---

## In Progress — Next Tasks

### Priority 1: Auth & Signup
- [ ] Email signup flow: password hashing (Argon2), JWT session, email verification
- [ ] Client-side Ed25519 key generation on signup (Web Crypto API)
- [ ] REST API: POST /api/auth/signup, POST /api/auth/login
- [ ] Bluesky OAuth signup option

### Priority 2: Identity & DID
- [ ] `did:web:bytescape.social:{username}` DID Document generation
- [ ] Per-user subdomain routing (`{username}.bytescape.social`)
- [ ] `alsoKnownAs` storage and AP actor document integration
- [ ] Recovery escrow system (port from old keychain_encrypted.rs)

### Priority 3: AP Federation
- [ ] Inbox handler: POST /@{username}/inbox (HTTP signature verification, activity routing)
- [ ] Outbox handler: GET /@{username}/outbox (paginated, from Postgres)
- [ ] Outbound delivery: background worker queue, HTTP signature signing, retry logic
- [ ] Follow/Followers collections
- [ ] Integration tests with Mastodon test suite

### Priority 4: Import Pipeline
- [ ] Facebook JSON export parser (port from old connector)
- [ ] Bluesky AT Protocol fetcher (port from old connector)
- [ ] Import session tracking (status, progress, completion)
- [ ] Async background job processing

### Priority 5: Frontend Reconnection
- [ ] Implement `RestDataProvider` (fetch() to server REST API)
- [ ] Wire up auth flow (signup/login → JWT storage → API calls)
- [ ] Wire up profile page (GET /api/profile/{username})

---

## Future Milestones

| Milestone | Depends On | Description |
|-----------|------------|-------------|
| **MVP Launch** | Priorities 1-5 | User can sign up, import Facebook/Bluesky history, see their profile, follow fediverse accounts |
| **Federation Live** | Priority 3 | Inbox/outbox working with external AP servers. Follows, likes, posts federate correctly. |
| **Custom Profiles** | MVP | Theme picker, widget system, custom pages |
| **Import Expansion** | MVP | Instagram, Twitter, Mastodon, RSS import sources |
| **Bytescape Browser** | All of the above | Tauri desktop app with browser chrome + deep social integration |
| **AT Protocol Bridge** | Federation | Bluesky PDS hosting, cross-protocol identity |

## Past Sprint History (Archived)

Old sprint prompts (v28-v32) and the full technical spec (120KB) are archived in `archive-*` directories. The identity-first architecture design doc is in `docs/tech_spec/identity-first-architecture.md` within `archive-docs/`.
