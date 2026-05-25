# Codebase Scavenging Plan — bytescape.social Reboot

**What stays (moves to server crate or adapts), what gets archived, what gets deleted.**

## 1. Directly Reusable (move to `bytescape-server`)

These modules port as-is or with minimal adaptation (Postgres backend swap, multi-user support).

| Source | Target | Adaptation Needed |
|--------|--------|-------------------|
| `activitypub/actor.rs` | `activitypub/actor.rs` | Add multi-user, alsoKnownAs from DB |
| `activitypub/inbox.rs` | `activitypub/inbox.rs` | Port logic, swap redb for Postgres + SeaORM |
| `activitypub/outbox.rs` | `activitypub/outbox.rs` | Port logic, add pagination from Postgres |
| `activitypub/signatures.rs` | `activitypub/signatures.rs` | Reuse as-is |
| `activitypub/reader.rs` | `import/ap_outbox.rs` | Reuse as-is for import pipeline |
| `activitypub/webfinger.rs` | `activitypub/webfinger.rs` | Reuse, adapt for multi-user |
| `activitypub/types.rs` | `activitypub/types.rs` | Reuse as-is |
| `activitypub/activities.rs` | `activitypub/activities.rs` | Reuse as-is |
| `activitypub/parser.rs` | `activitypub/parser.rs` | Reuse as-is |
| `connectors/bluesky.rs` | `import/bluesky.rs` | Port Bluesky API client logic |
| `connectors/facebook.rs` | `import/facebook.rs` | Port Facebook parse logic |
| `connectors/instagram.rs` | `import/instagram.rs` | Parse reusable, media extraction reusable |
| `connectors/archived/mastodon.rs` | `import/mastodon.rs` | API client reusable for import |
| `connectors/archived/lemmy.rs` | `import/lemmy.rs` | API client reusable for import |
| `keychain_encrypted.rs` | `identity/keys.rs` | Crypto primitives (ChaCha20, Argon2, Ed25519) |
| `error.rs` | `error.rs` | Error types, IntoResponse impl |
| `richtext.rs` | `api/richtext.rs` | Content format, facet extraction |
| `blob_hash.rs` | `storage/hash.rs` | Content-addressed hash utilities |
| `security.rs` | `security.rs` | Security primitives |
| `oauth.rs` | `api/auth.rs` | Bluesky OAuth flow for signup |
| `auth.rs` | `import/bluesky.rs` | AT Protocol session management |

## 2. Data Models (adapt to Postgres schema)

| Source | Target | Notes |
|--------|--------|-------|
| `models/mod.rs` → `Source` | `db/schema.rs` | 5-variant Source enum (Bytescape, ActivityPub, Bluesky, Rss, Archive) |
| `models/mod.rs` → `ApContentKind` | `db/schema.rs` | Content-kind enum (Microblog, ForumPost, ForumComment, Photo, Video, Event) |
| `models/mod.rs` → `BytescapeItem` | `db/posts.rs` | Post schema maps roughly to BytescapeItem fields |
| `models/mod.rs` → `Subscription` | `db/follows.rs` | Subscription → FollowRow |
| `models/mod.rs` → `LinkedAccount` | N/A | Replaced by alsoKnownAs JSONB on ap_actors |

## 3. Code to Archive (not relevant to server, preserved for future Bytescape Browser)

| Module | Reason | Home |
|--------|--------|------|
| `commands/node.rs` | Iroh P2P node setup | Archive for Browser |
| `commands/peers.rs` | P2P peer management | Archive for Browser |
| `commands/collab.rs` | Yjs collaboration | Archive for Browser |
| `commands/chat.rs` | Chat client | Archive for Browser |
| `sync.rs` | Iroh sync manager | Archive for Browser |
| `protocol.rs` | P2P protocol handler | Archive for Browser |
| `media_server.rs` | Warp media server | Archive for Browser |
| `collab.rs` | Yjs doc sync | Archive for Browser |
| `chat.rs` | P2P chat | Archive for Browser |
| `contacts.rs` | Contact graph | Archive for Browser |
| `traffic.rs` | Traffic controller | Archive for Browser |

## 4. Code to Delete (replaced by server equivalent)

| Module | Replaced By | Notes |
|--------|-------------|-------|
| `commands/mod.rs` | `api/mod.rs` | All 110+ Tauri commands → REST API endpoints |
| `commands/auth.rs` | `api/auth.rs` | Auth logic ports to server |
| `commands/import.rs` | `import/*.rs` | Import logic ports, Tauri IPC removed |
| `commands/posting.rs` | `api/posts.rs` + AP delivery | Post creation moves to REST API |
| `commands/interactions.rs` | `api/feed.rs` | Like/reply/share via REST |
| `commands/feed_aggregation.rs` | `api/feed.rs` | Feed aggregation via SQL |
| `commands/profile.rs` | `api/profile.rs` | Profile CRUD via REST |
| `commands/browser.rs` | N/A | Tauri browser tab management, archived for Browser |
| `commands/mastodon.rs` | `import/mastodon.rs` | Mastodon commands, some port for import |
| `commands/threadiverse.rs` | N/A | Eliminated in v29, dead code |
| `commands/relay.rs` | `api/relay.rs` (future) | Relay stubs, deferred |
| `commands/groups.rs` | N/A | Group system, deferred |
| `commands/vault.rs` | `api/vault.rs` | Vault CRUD via REST |
| `commands/media.rs` | `storage/` | Media blob management via S3 |
| `commands/blog_feed.rs` | `import/rss.rs` | RSS feed parsing |
| `commands/classify.rs` | N/A | Content classification, deferred |
| `commands/export.rs` | `api/vault.rs` | Data export |
| `commands/unfurl.rs` | N/A | Link unfurling, deferred |
| `commands/syndicate.rs` | N/A | Syndication, deferred |
| `commands/ap.rs` | `activitypub/*` | AP commands, ports to AP module |
| `db/*.rs` | `db/*.rs` (server) | redb → Postgres |
| `lib.rs` | `main.rs` (server) | Tauri bootstrap → server bootstrap |
| `main.rs` | `main.rs` (server) | Tauri entry → server entry |
| `oauth.rs` | `api/auth.rs` | OAuth flow ports (kept as separate file) |
| `models/groups.rs` | N/A | Groups model, deferred |
| `db/contacts.rs` | N/A | Contact DB, deferred |
| `db/chat.rs` | N/A | Chat DB, deferred |
| `db/groups.rs` | N/A | Groups DB, deferred |
| `db/peers.rs` | N/A | Peers DB, deferred |

## 5. Frontend (keep as-is for now)

The React SPA at `src/` stays until the server API routes are ready. At that point:
- `TauriDataProvider` → `RestDataProvider` (same interface, different backend)
- Remove all `invoke()` calls → replace with `fetch()` to REST API
- Remove Tauri-specific hooks (useP2pKeepalive, etc.)
- Keep all 25 screens, stores, types, components, CSS

---

## Execution Plan

1. Extract core primitives from `src-tauri/` into `bytescape-server/src/`
2. Archive the old `src-tauri/` as `tauri-app/` (preserving Browser code)
3. Build out server API routes incrementally
4. When server routes stabilize, wire up frontend to REST API
5. Delete archived `commands/` and `db/` modules
