# Sprint v29: Identity-First Architecture — Backend Track

## Objective

Restructure Bytescape from a multi-account "linked platforms" model to an identity-first architecture. A user creates ONE Bytescape AP actor and subscribes to content from ANY fediverse server. ActivityPub becomes the canonical ingestion path — Mastodon, Lemmy, PieFed, mbin, Pixelfed, PeerTube are all just AP servers. Per-platform connectors are decommissioned in favor of a unified AP reader.

**Full architecture doc:** `docs/tech_spec/identity-first-architecture.md` — read this first.

## Pre-Conditions
- ✅ Sprint v28 is complete: redb secondary indexes landed, clippy fixes applied, collab async DB fix done
- ✅ ActivityPub module exists (11 files, ~1,271 lines) but is scaffold-only — no live AP reading or publishing
- ✅ Iroh P2P is working (cross-network verified). `relay.rs` is stubbed — Phase 4.5 dependency, out of scope for v29.
- ✅ Bluesky connector (`connectors/bluesky.rs`, 2,228L) is separate protocol — keep it, don't touch.

## Key Files Map

| File | Role | Action |
|------|------|--------|
| `src-tauri/src/connectors/mod.rs` | Source enum + barrel | **Reduce 11→5 variants** |
| `src-tauri/src/connectors/mastodon.rs` | Mastodon API connector | **Decommission** — preserve import utilities only |
| `src-tauri/src/connectors/lemmy.rs` | Lemmy connector | **Decommission** — preserve import utilities only |
| `src-tauri/src/connectors/mbin.rs` | mbin connector | **Decommission** |
| `src-tauri/src/connectors/piefed.rs` | PieFed connector | **Decommission** |
| `src-tauri/src/connectors/bluesky.rs` | Bluesky AT Protocol | **Keep** (separate protocol) |
| `src-tauri/src/activitypub/` | AP module | **Expand** — add reader.rs, publisher.rs, server.rs |
| `src-tauri/src/activitypub/actor.rs` | ApActor struct | **Add** alsoKnownAs field |
| `src-tauri/src/commands/mastodon.rs` | Mastodon commands | **Reduce** — keep only import + follows |
| `src-tauri/src/commands/threadiverse.rs` | Forum commands | **Reduce** — remove live feed commands |
| `src-tauri/src/commands/feed_aggregation.rs` | Unified feed | **Update** — route through AP reader |
| `src-tauri/src/commands/import.rs` | Import pipeline | **Add** migration import flow |
| `src-tauri/src/db/mod.rs` | Database tables | **Add** SUBSCRIPTIONS_TABLE |
| `src-tauri/src/keychain_encrypted.rs` | Keychain | **Update** LinkedAccount + alsoKnownAs assembly |
| `src-tauri/src/models/mod.rs` | Data types | **Add** Subscription, ContentSource, ApContentKind |
| `src-tauri/src/protocol.rs` | P2P protocol | **Add** AP_DELIVERY message type |
| `src-tauri/src/lib.rs` | Command registration | **Update** for new/removed commands |
| `src-tauri/Cargo.toml` | Dependencies | **Add** axum for local AP server |

## Tasks — Priority 1: Foundation

### B29-1: Source Enum Consolidation 🔴🔴
**File:** `src-tauri/src/connectors/mod.rs`

Consolidate from 11 to 5 variants:
```rust
pub enum Source {
    Bytescape,     // locally created, published via our AP actor
    ActivityPub,   // ANY fediverse server
    Bluesky,       // AT Protocol (keep)
    Rss,           // syndicated feeds (keep placeholder)
    Archive,       // non-federated imports (Facebook, Instagram, Google)
}
```

**Steps:**
1. Change `as_str()` return values:
   - `Bytescape` → `"bytescape"`
   - `ActivityPub` → `"activitypub"` (was just the generic AP variant, now primary)
   - `Bluesky` → `"bluesky"` (unchanged)
   - `Rss` → `"rss"` (unchanged)
   - `Archive` → `"archive"` (was Facebook/Instagram/Google/Twitter, collapse them)
2. `from_name()`: Map `"mastodon"`, `"lemmy"`, `"mbin"`, `"piefed"` → `Source::ActivityPub`. Map `"facebook"`, `"instagram"`, `"google"`, `"twitter"` → `Source::Archive`.
3. `label()`: Update display labels. `Archive` → `"Archives"`.
4. `emoji()`: ActivityPub → `🌐`, Archive → `📦`.
5. Run `cargo check`. Fix compilation errors everywhere the old variants were referenced.
   - Search: `grep -rn "Source::Mastodon\|Source::Lemmy\|Source::Mbin\|Source::PieFed\|Source::Facebook\|Source::Instagram\|Source::Google\|Source::Twitter" src-tauri/src/`
   - Replace each. For AP servers: `Source::ActivityPub`. For archive imports: `Source::Archive`.
   - Do NOT blindly replace-all. Facebook/Instagram connectors still exist — they produce `Source::Archive` items.
6. Run `cargo check` again. Must pass.

### B29-2: Data Model — Subscription, ContentSource, ApContentKind 🔴
**Files:** `src-tauri/src/models/mod.rs`, `src-tauri/src/db/mod.rs`

**Add to `models/mod.rs`:**
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ApContentKind {
    Microblog,     // Note from Mastodon/Pixelfed/misskey
    ForumPost,     // Page/Note posted to a Group
    ForumComment,  // Note inReplyTo a forum post  
    Photo,         // Note with Image attachments (Pixelfed)
    Video,         // Video object (PeerTube)
    Event,         // Event object
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContentSource {
    pub protocol: String,      // "activitypub" | "bluesky" | "rss" | "bytescape" | "archive"
    pub domain: String,        // "mastodon.social", "lemmy.ml"
    pub ap_kind: Option<ApContentKind>,
    pub community: Option<String>, // "!rust@lemmy.ml"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Subscription {
    pub id: String,            // UUID
    pub address: String,       // "@user@domain", "!community@domain", URL
    pub resolved_url: String,  // actor URL (resolved via WebFinger)
    pub protocol: String,      // "activitypub" | "bluesky" | "rss"
    pub label: Option<String>, // user-chosen display name
    pub ap_kind: Option<ApContentKind>,
    pub subscribed_at: u64,
    pub last_fetched_at: u64,
    pub last_cursor: Option<String>,
    pub active: bool,
}
```

**Add fields to `BytescapeItem`:**
- `content_source: Option<ContentSource>` — replaces reliance on the `source` string alone
- Keep existing `source: String` field for backward compat (maps to `ContentSource.protocol`)

**Add to `db/mod.rs`:**
1. `SUBSCRIPTIONS_TABLE: TableDefinition<&str, &str>` — key: `subscription_id`, value: JSON<Subscription>
2. Open it in `DbManager::new()`
3. Add CRUD methods: `save_subscription`, `list_subscriptions`, `remove_subscription`, `get_subscription`
4. Add to `clear_all_user_data`

**Add to `db/mod.rs`:**
1. `MIGRATION_ARCHIVE_TABLE: TableDefinition<&str, &str>` — key: `(platform, username)`, value: JSON<MigrationRecord>
   ```rust
   struct MigrationRecord {
       platform: String,        // "mastodon", "lemmy", "piefed", "mbin"
       instance: String,        // "mastodon.social"
       username: String,        // "alice"
       post_count: u64,
       follow_count: u64,
       imported_at: u64,
       identity_linked: bool,   // alsoKnownAs set
   }
   ```

### B29-3: ApActor Gains `alsoKnownAs` 🔴
**Files:** `src-tauri/src/activitypub/actor.rs`, `src-tauri/src/keychain_encrypted.rs`

**Add to `ApActor`:**
```rust
pub also_known_as: Vec<String>,  // identity provenance
```

**In `to_activitystreams()`:**
```json
"alsoKnownAs": ["did:web:bytescape.social:alice", "did:plc:...", "https://mastodon.social/@alice"]
```

**Assembly helper in `keychain_encrypted.rs`:**
```rust
pub fn build_also_known_as(data: &AuthData) -> Vec<String> {
    let mut ids = Vec::new();
    
    // Level 1: web_did (if set, future Phase 4.5)
    if let Some(ref web_did) = data.web_did {
        ids.push(web_did.clone());
    }
    
    // Level 2: Bluesky DID (if real did:plc)
    if data.did.starts_with("did:plc:") {
        ids.push(data.did.clone());
    }
    
    // Level 3: Linked accounts (archived migration identities)
    for account in &data.linked_accounts {
        if account.archived {
            ids.push(account.identifier.clone());
        }
    }
    
    ids
}
```

Reuse this helper to replace the 5 duplicated `also_known_as` assembly blocks in `peers.rs` and `protocol.rs` (tech debt identified in code).

### B29-4: Local AP Actor Server 🔴🔴
**File:** New — `src-tauri/src/activitypub/server.rs`

Create a local `axum` HTTP server that serves the AP actor, inbox, outbox, and WebFinger:

```rust
// Server manages its own port, runs alongside the existing Warp media server.
// Port allocated dynamically or from config.

pub struct ApServer {
    port: u16,
    shutdown_tx: Option<tokio::sync::oneshot::Sender<()>>,
}

impl ApServer {
    pub async fn start(
        actor: ApActor,
        app_handle: tauri::AppHandle,
        db: Arc<tokio::sync::RwLock<Option<DbManager>>>,
        sync: Arc<tokio::sync::Mutex<Option<Arc<SyncManager>>>>,
    ) -> Result<Self, String>;
    
    pub fn port(&self) -> u16;
    pub fn actor_url(&self) -> String; // http://127.0.0.1:{port}/@{username}
    pub async fn shutdown(&mut self);
}
```

**Routes:**
```
GET  /@{username}              → AP actor document (JSON-LD, alsoKnownAs included)
POST /@{username}/inbox        → Receive activities (from P2P peers for now)
GET  /@{username}/outbox       → Published activities (paginated)
GET  /@{username}/followers    → Follower collection
GET  /@{username}/following    → Following collection
GET  /.well-known/webfinger?resource=acct:user@localhost
```

**Initialize in `lib.rs`** after the Iroh node is set up. Store `ApServer` in `AppState`.

**Actor document served at startup:** Generate from the user's Iroh Ed25519 keypair → `did:key` as internal identity. Actor URL = `http://127.0.0.1:{port}/@{local_username}`. The actor document is regenerated when `alsoKnownAs` changes (migration adds identities).

**For external reachability (Phase 2):** The local server is currently 127.0.0.1 only. Outbound HTTP delivery to remote inboxes works fine (we make requests out). Inbound delivery requires reachability — deferred to Phase 4.5. P2P federation between two Bytescape peers works immediately over QUIC.

### B29-5: Unified AP Reader 🔴🔴
**File:** New — `src-tauri/src/activitypub/reader.rs`

A single reader that can fetch and normalize content from ANY ActivityPub server:

```rust
/// Fetch an actor's public outbox and normalize to BytescapeItem.
pub async fn fetch_ap_actor_outbox(
    actor_url: &str,           // https://mastodon.social/users/alice
    since_cursor: Option<&str>,
    limit: usize,
    http_client: &reqwest::Client,
) -> Result<Vec<BytescapeItem>, String>;

/// Fetch a group/community's public outbox and normalize.
pub async fn fetch_ap_group_outbox(
    group_url: &str,           // https://lemmy.ml/c/rust
    since_cursor: Option<&str>,
    limit: usize,
    http_client: &reqwest::Client,
) -> Result<Vec<BytescapeItem>, String>;

/// Detect the content kind from an AP object.
fn detect_ap_kind(object: &serde_json::Value) -> ApContentKind;
```

**Implementation steps:**
1. `detect_ap_kind()`:
   - `Page` type or content posted to a Group addressed field → `ForumPost`
   - `Note` with `inReplyTo` pointing to a `Page` → `ForumComment`
   - `Note` with `attachment` containing Image type → `Photo`
   - `Video` type → `Video`
   - `Event` type → `Event`
   - Default `Note` → `Microblog`

2. `fetch_ap_actor_outbox()`:
   - Fetch actor document → extract `outbox` URL
   - Fetch outbox `OrderedCollection` → iterate `orderedItems`
   - For pagination: follow `next` link in collection
   - For each activity:
     - `Create(Note)`/`Create(Page)` → normalize to `BytescapeItem`
     - `Announce(Note)` → normalize as repost
     - `Like`/`Follow` → skip (not content items)
   - Normalize each item:
     - `source = "activitypub"`
     - `content_source = ContentSource { protocol: "activitypub", domain, ap_kind, community }`
     - `author_did = attributedTo` (actor URL, not a DID — AP doesn't use DIDs)
     - `original_id = object.id`
     - `original_timestamp = published` parsed
     - `content = strip_html(object.content)` or use `content` as plaintext, `summary` as excerpt
     - Media: extract `attachment[]` → populate `media_urls`, `media_blobs` (download to Iroh)
   - Rate limit: 2-second delay between outbox page fetches
   - Timeout: 10s per HTTP request

3. `fetch_ap_group_outbox()`:
   - Same flow but fetches the group actor outbox
   - Posts are typically `Page` type
   - `community` field set to the group's `preferredUsername@domain`

**Reuse existing code:**
- WebFinger resolution from `activitypub/webfinger.rs`
- Content normalization patterns from `connectors/mastodon.rs` (before decommissioning, study how it normalizes)
- HTTP request patterns from `connectors/bluesky.rs`

### B29-6: Decommission Per-Platform AP Connectors 🔴
**Files:** `src-tauri/src/connectors/mastodon.rs`, `lemmy.rs`, `mbin.rs`, `piefed.rs`

**Do NOT delete these files outright** — they contain import utilities for the migration flow. Instead:

1. **Archive by moving** to a new location: `src-tauri/src/connectors/archived/` directory
   - `mastodon.rs`, `lemmy.rs`, `mbin.rs`, `piefed.rs`
2. Remove their `pub mod` declarations from `connectors/mod.rs`
3. Remove their Tauri command registrations from `lib.rs`
4. Keep import-related functions accessible: the migration import flow (B29-8) calls into these for fetching old account data one time
5. After archiving, run `cargo check` and fix compilation errors. Remove dead code that was only used by the live feed paths.
6. The `commands/mastodon.rs` file still has `mastodon_follow`/`mastodon_unfollow`/`mastodon_get_following` → preserve these for the import migration (fetch following list from old account). Remove live timeline commands (`mastodon_get_timeline`, etc.) — they're replaced by the AP reader.
7. The `commands/threadiverse.rs` file: remove `fetch_lemmy_feed`, `fetch_forums_feed`. Keep `subscribe_lemmy_community` and `login_lemmy` for migration import. Add a comment: `// DEPRECATED(v29): Live feed replaced by activitypub/reader.rs. Commands retained for migration import only.`

### B29-7: LinkedAccount Restructure 🔴
**File:** `src-tauri/src/keychain_encrypted.rs`

**Add fields to `LinkedAccount`:**
```rust
pub struct LinkedAccount {
    pub protocol: String,
    pub identifier: String,
    pub display_handle: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub connected_at: u64,
    pub active: bool,
    pub write_capable: bool,  // NEW — whether this account has posting credentials
    pub archived: bool,        // NEW — whether this is a past identity
}
```

**Change `add_linked_account` upsert logic:**
- Previously: upsert by `protocol` only (one account per protocol)
- New: upsert by `(protocol, archived)`
  - If `archived = false`: replace the existing non-archived entry for that protocol (one active per protocol)
  - If `archived = true`: always push (multiple archived entries allowed)
- Add a helper: `fn archived_linked_accounts(&self) -> Vec<&LinkedAccount>` to filter by archived

**Update `build_also_known_as` (from B29-3)** to use the new fields.

### B29-8: Migration Import Flow 🔴
**File:** `src-tauri/src/commands/import.rs` (or new `commands/migration.rs`)

Create a `migrate_from_platform` command:

```rust
#[tauri::command]
pub async fn migrate_from_platform(
    platform: String,        // "mastodon" | "lemmy" | "piefed" | "mbin"
    instance: String,        // "mastodon.social"
    auth_token: Option<String>, // old credentials (optional, for full import)
    state: State<'_, AppState>,
) -> Result<MigrationResult, String>
```

**Flow:**
1. If auth_token provided: fetch all posts + following list via old platform API
   - Mastodon: use archived `connectors/archived/mastodon.rs` functions
   - Lemmy: use archived `connectors/archived/lemmy.rs` functions
   - PieFed/mbin: use archived connector functions
2. If no auth_token: attempt public-only import (outbox reading for posts, no following list)
3. Store posts in vault: `source = "activitypub"`, `domain = {instance}`, `imported = true`
4. Store `MigrationRecord` in `MIGRATION_ARCHIVE_TABLE`
5. Add old identity to `ApActor.alsoKnownAs` via `build_also_known_as`
6. Save old identity as `LinkedAccount` with `archived = true`
7. Convert follows to subscriptions:
   - For each followed user: create `Subscription` with `protocol = "activitypub"`, `address = "@user@instance"`
   - For each followed community: create `Subscription` with `protocol = "activitypub"`, `address = "!community@instance"`, `ap_kind = Forum`

**Return type:**
```rust
struct MigrationResult {
    posts_imported: u64,
    follows_migrated: u64,
    subscriptions_created: u64,
    identity_linked: bool,
    imported_identities: Vec<String>, // old identity URLs added to alsoKnownAs
}
```

### B29-9: P2P AP Delivery 🔴
**File:** `src-tauri/src/protocol.rs`

Extend the `bytescape/1.0` protocol with an `AP_DELIVERY` message type:

```rust
enum ServerRequest {
    Ping,
    ProfileExchange { ... },
    ChatMessage { ... },
    FeedRequest { ... },
    ApDelivery { activity_json: String },  // NEW
}
```

When a Bytescape peer sends an AP activity to another peer:
1. Peer A creates an AP activity (Create, Follow, Like, etc.) → serializes to JSON
2. Sends via QUIC as `AP_DELIVERY`
3. Peer B receives → verifies signature → processes through `activitypub/inbox.rs` → stores in vault
4. If Peer B's local AP server is running, posts to peer's inbox (so it appears in their outbox)

This enables two Bytescape peers to federate with each other over Iroh QUIC without any external server.

### B29-10: Update Feed Aggregation 🔴
**File:** `src-tauri/src/commands/feed_aggregation.rs`

**Update `get_timeline_unified`:**
- Remove per-platform feed fetches (mastodon timeline, lemmy feed, piefed feed)
- Add subscription-backed feed:
  1. List all active `Subscription` entries
  2. For each AP subscription: call `fetch_ap_actor_outbox()` or `fetch_ap_group_outbox()` from `reader.rs`
  3. Merge results into unified timeline
  4. Bluesky timeline fetches remain (separate protocol, linked account)
- Cursor: per-subscription last cursor stored in `Subscription.last_cursor`

**Commands to add:**
- `add_subscription(address: String, label: Option<String>, state)` → resolves via WebFinger → creates Subscription → starts fetching
- `remove_subscription(id: String, state)` → removes from table
- `list_subscriptions(state)` → returns all subscriptions
- `refresh_subscription(id: String, state)` → immediate re-fetch of one subscription

## Guardrails
- Run `cargo check` after EVERY file change. Never batch multiple changes without verifying compile.
- Do NOT delete archived connector files. Move them to `archived/`. They're needed for migration import.
- Bluesky connector is UNTOUCHED. It's a separate protocol.
- Facebook and Instagram archive connectors are UNTOUCHED. They produce `Source::Archive` items.
- All new network requests use 10s timeouts via `tokio::time::timeout`.
- The axum server MUST bind to `127.0.0.1` only (not `0.0.0.0`) — security requirement.
- Never log JWT tokens, passwords, or private keys.
- Commit when `cargo check` passes. Use semantic messages:
  - `refactor(sources): consolidate Source enum 11→5`
  - `feat(ap): add unified AP reader`
  - `feat(ap): local AP actor server with alsoKnownAs`
  - `refactor(ap): decommission per-platform AP connectors`
  - `feat(subscriptions): subscription data model + CRUD`
  - `feat(migration): platform migration import flow`

## Verification
1. `cargo check` — zero errors
2. Source enum has 5 variants: Bytescape, ActivityPub, Bluesky, Rss, Archive
3. New `activitypub/reader.rs` exists and compiles
4. New `activitypub/server.rs` exists and compiles
5. `ApActor.alsoKnownAs` is populated in `to_activitystreams()`
6. Per-platform AP connectors are in `archived/`, not in `connectors/mod.rs`
7. `SUBSCRIPTIONS_TABLE` exists in `db/mod.rs`
8. `LinkedAccount` has `write_capable` and `archived` fields
9. `migrate_from_platform` command is registered
10. `AP_DELIVERY` variant exists in `protocol.rs` ServerRequest enum
