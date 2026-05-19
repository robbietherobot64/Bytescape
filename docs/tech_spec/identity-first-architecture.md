# Identity-First Architecture — The Universal Social Client

**Last revision:** 2026-05-18
**Status:** Design — Phase 1 implementation in Sprint v29

---

## 1. Problem Statement

ByteScape's current architecture treats every platform as a separate account to be "linked." A user who wants to read content from Mastodon, Lemmy, PieFed, and mbin must:

1. Create a local Bytescape identity
2. Link a Bluesky account (OAuth with PKCE)
3. Link a Mastodon account (OAuth)
4. Link a Lemmy account (JWT login)
5. Link a PieFed account (token login)
6. Link an mbin account (OAuth2)

Each linked account stores credentials in the keychain. Each feeds content through a separate connector file (`connectors/mastodon.rs`, `connectors/lemmy.rs`, `connectors/mbin.rs`, `connectors/piefed.rs`). The frontend shows per-platform source filters (Bluesky / Mastodon / Lemmy / PieFed / etc.) requiring the user to understand platform taxonomy.

**This is backwards.** All four fediverse platforms (Mastodon, Lemmy, PieFed, mbin) speak the same protocol: ActivityPub. They differ only in their UI conventions and content types. A user should not need separate accounts for platforms that share a protocol, and should not need to authenticate for public content that is publicly available via open outboxes.

**The user's goal:** One identity that reads from anywhere, imports history from previous homes, and publishes through one sovereign actor.

---

## 2. Core Insight

Mastodon, Lemmy, PieFed, mbin, Pixelfed, PeerTube — **they're all ActivityPub.** They differ only in content-type conventions:

| Platform | AP Object Type | Feed Convention | Auth Needed for Reading? |
|----------|---------------|-----------------|--------------------------|
| Mastodon | `Note` | Flat microblog timeline | **No** — public outboxes are public |
| Lemmy | `Page` + `Note` replies | Grouped by community, threaded | **No** — community outboxes are public |
| PieFed | `Page` + `Note` replies | Grouped by community, threaded | **No** |
| mbin | `Note` + `Page` | Mixed magazine/community threads | **No** |
| Pixelfed | `Note` + `Image` | Photo grid | **No** |
| PeerTube | `Video` | Video channel | **No** |

Authentication is only needed for **write operations** — posting, replying, following, liking. For reading public content, a single ActivityPub reader can fetch any public outbox from any server.

**Therefore:** We don't need 5 connectors. We need one AP protocol handler that reads from anywhere and publishes as one identity.

---

## 3. Target Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                    BYTESCAPE IDENTITY                       │
│              @username (local AP actor)                     │
│           (future: @username@bytescape.social)              │
├─────────────────────────────────────────────────────────────┤
│                                                             │
│  ┌─────────────────┐  ┌─────────────────┐  ┌────────────┐  │
│  │  ActivityPub    │  │  AT Protocol    │  │  Archives   │  │
│  │  Protocol       │  │  (Bluesky)      │  │  (import)   │  │
│  │                 │  │                 │  │             │  │
│  │  ONE reader     │  │  Linked account │  │  Facebook   │  │
│  │  ONE publisher  │  │  (public API)   │  │  Instagram  │  │
│  │  (local server) │  │  + future PDS   │  │  Twitter    │  │
│  │                 │  │                 │  │  (planned)  │  │
│  └────────┬────────┘  └────────┬────────┘  └──────┬──────┘  │
│           │                    │                   │         │
│           ▼                    ▼                   ▼         │
│  ┌─────────────────────────────────────────────────────┐    │
│  │              UNIFIED VAULT (BytescapeItem)          │    │
│  │     Content from ALL sources, ONE identity ownes it │    │
│  └─────────────────────────────────────────────────────┘    │
│                                                             │
│  ┌─────────────────────────────────────────────────────┐    │
│  │              UNIFIED FEED + FORUM + PROFILE          │    │
│  │     Content-kind filters, not source-platform        │    │
│  └─────────────────────────────────────────────────────┘    │
└─────────────────────────────────────────────────────────────┘
```

---

## 4. What Changes

### 4.1 Source Enum — 11 → 5

```rust
// BEFORE (current)
pub enum Source {
    Bluesky, Mastodon, Facebook, Instagram, Google, Twitter,
    ActivityPub, Lemmy, Mbin, PieFed, Manual,
}

// AFTER
pub enum Source {
    Bytescape,     // locally created, published via our AP actor
    ActivityPub,   // ANY fediverse server (Mastodon, Lemmy, Pixelfed, PeerTube, etc.)
    Bluesky,       // AT Protocol (separate protocol, linked account)
    Rss,           // syndicated feeds
    Archive,       // non-federated imports (Facebook, Instagram, Google Takeout)
}
```

`as_str()` values: `"bytescape"`, `"activitypub"`, `"bluesky"`, `"rss"`, `"archive"`.

### 4.2 Unified AP Reader Replaces 5 Connectors

```rust
// BEFORE — 5 separate connector files
connectors/mastodon.rs  (1,524 lines) — OAuth, C2S API, timeline, follows
connectors/lemmy.rs     — JWT auth, community API, feed fetch
connectors/mbin.rs      — OAuth2, API fetch
connectors/piefed.rs    — Token auth, API fetch
connectors/bluesky.rs   (2,228 lines) — AT Protocol

// AFTER
connectors/bluesky.rs          — AT Protocol (unchanged, separate protocol)
connectors/facebook.rs         — Facebook archive import (unchanged)
connectors/instagram.rs        — Instagram archive import (unchanged)
activitypub/                   — Expanded from scaffold to live protocol handler
  ├── actor.rs                 — AP actor CRUD + alsoKnownAs
  ├── activities.rs            — Create, Follow, Accept, Like, Announce, etc.
  ├── reader.rs                — NEW: Unified outbox reader for ANY AP server
  ├── publisher.rs             — NEW: Unified publisher from our AP actor
  ├── inbox.rs                 — Inbound activity processing
  ├── outbox.rs                — Outbound delivery
  ├── webfinger.rs             — @user@domain → actor URL resolution
  ├── signatures.rs            — HTTP signatures (draft-cavage → RFC-9421 path)
  ├── types.rs                 — AP JSON-LD types
  └── mod.rs                   — Module root + server lifecycle

// DECOMMISSIONED
connectors/mastodon.rs  → merged into activitypub/reader + publisher
connectors/lemmy.rs     → merged into activitypub/reader
connectors/mbin.rs      → merged into activitypub/reader
connectors/piefed.rs    → merged into activitypub/reader
```

**What the unified reader does:**
1. Given an AP actor URL (resolved from `@user@domain` via WebFinger), fetch the outbox
2. Parse outbox `OrderedCollection` → iterate pages
3. For each `Create(Note)` / `Create(Page)` / `Announce(Note)`: normalize to `BytescapeItem`
4. Set `source = ActivityPub`, `domain = "instance.domain"`, `ap_kind = Microblog|Forum|Photo|Video`
5. Handle content-type detection: a `Page` posted to a Group inbox = forum post; a `Note` with Image attachments = gallery; a `Note` in reply to a `Page` = forum comment
6. Pagination: use outbox `next` cursors
7. Rate limiting: max 10 outboxes fetched in parallel, 2-second delay between pages

### 4.3 Local AP Actor Server

The desktop app hosts its own AP actor via a local `axum` HTTP server (same pattern as the existing Warp media server on `http://127.0.0.1:{port}`):

```
http://127.0.0.1:{ap_port}/
├── /@username                    → AP actor document (JSON-LD)
├── /@username/inbox              → POST — receive activities
├── /@username/outbox             → GET — published activities
├── /@username/followers          → GET — follower collection
├── /@username/following          → GET — following collection
├── /.well-known/webfinger        → WebFinger resolution
└── /.well-known/nodeinfo         → Server metadata
```

**How federation works locally:**
1. The AP server binds to `127.0.0.1:{ap_port}`
2. For local P2P federation: Iroh QUIC connections deliver activities between Bytescape peers (the `bytescape/1.0` protocol already handles this for profiles/chat/feeds — extend with a `AP_DELIVERY` message type)
3. For external fediverse: a relay server (Phase 4.5) or temporary tunnel makes the local actor reachable. Until then, **reading** works (public outboxes), **writing** to external servers works (outbound HTTP delivery from the local server), but **receiving** from external servers requires reachability.
4. The existing Warp media server continues serving blobs. The new AP axum server runs alongside it on a different port.

**Actor identity:** Derived from Iroh Ed25519 keypair → `did:key` → used as the internal identity. The AP actor's `id` URL is `http://127.0.0.1:{ap_port}/@username`. When `bytescape.social` is live, the `id` becomes `https://bytescape.social/@username`.

### 4.4 `ApActor` Gains `alsoKnownAs`

```rust
// BEFORE — no identity linking
pub struct ApActor {
    pub id: String,
    pub inbox: String,
    // ... standard AP fields
}

// AFTER — identity linking for migration provenance
pub struct ApActor {
    pub id: String,
    pub inbox: String,
    // ... standard AP fields ...
    pub also_known_as: Vec<String>,  // ["did:plc:abc", "https://mastodon.social/@alice", ...]
}
```

In `to_activitystreams()`:
```json
{
  "id": "http://127.0.0.1:9876/@alice",
  "type": "Person",
  "alsoKnownAs": [
    "did:web:bytescape.social:alice",
    "did:plc:xxxxxxxx",
    "https://mastodon.social/@alice",
    "https://lemmy.ml/u/alice"
  ],
  "inbox": "...",
  "outbox": "..."
}
```

The `alsoKnownAs` array is assembled from:
1. `web_did` from keychain (if set, future Phase 4.5)
2. Bluesky `did:plc` from linked account
3. All `LinkedAccount` entries marked as `archived` (previous platform identities)
4. Manually added migration provenance (user can add previous identities during migration)

### 4.5 LinkedAccount Becomes Write-Only

**BEFORE:** Linked accounts store credentials AND serve as the content source. Every feed fetch authenticates per-platform.

**AFTER:** Linked accounts store credentials ONLY for write operations. Content reading uses the unified public AP reader.

```rust
// BEFORE
pub enum Source {
    Bluesky, Mastodon, // ... etc — each linked account IS a source
}

// AFTER  
// Source enum no longer has per-platform variants for AP.
// LinkedAccount exists for WRITE credentials only:

pub struct LinkedAccount {
    pub protocol: String,        // "bluesky" | "activitypub" | "rss"
    pub identifier: String,      // did:plc:... for Bluesky, actor URL for AP
    pub display_handle: String,  // "@user.bsky.social"
    pub active: bool,
    pub write_capable: bool,     // NEW — whether this account has posting credentials
    pub archived: bool,          // NEW — whether this is a past identity (migration provenance)
    // credentials stored separately in AuthData (unchanged)
}
```

**Account types:**
| Type | protocol | write_capable | archived | Purpose |
|------|----------|---------------|----------|---------|
| Current AP | `"activitypub"` | `true` | `false` | Your Bytescape AP actor (one) |
| Current Bluesky | `"bluesky"` | `true` | `false` | Your Bluesky account (one, optional) |
| Archived Mastodon | `"activitypub"` | `false` | `true` | Migration provenance (many allowed) |
| Archived Lemmy | `"activitypub"` | `false` | `true` | Migration provenance |

**Constraint change:** Multiple accounts of the same protocol are allowed when `archived = true`. Only one active write-capable account per protocol. The `add_linked_account` upsert-by-protocol logic changes to: upsert by `(protocol, archived)` — allow multiple archived entries, replace active entries.

### 4.6 Subscription Model Replaces Per-Platform "Connected Accounts"

```
BEFORE:
  Settings → Connected Accounts:
    🦋 @alice.bsky.social          [active]
    🐘 @alice@mastodon.social      [active]
    👽 @alice@lemmy.ml             [active]
    🥧 @alice@piefed.social        [active]
    📖 @alice@mbin.xyz             [active]

AFTER:
  Settings → Your Identity:
    ✨ @alice (your Bytescape AP actor)

  Settings → Subscriptions:
    @friend@mastodon.social        [following, microblog]
    !rust@lemmy.ml                 [following, forum]
    !bytescape@lemmy.ml            [following, forum]
    @photographer@pixelfed.social  [following, gallery]
    @creator@peertube.tv           [following, video]
    https://blog.example/feed.xml  [RSS]
    
    [+ Subscribe]  — type any fediverse address, handle, or URL

  Settings → Linked Write Accounts (optional):
    🦋 @alice.bsky.social          [for Bluesky posting/replies]
    
  Settings → Imported History:
    @alice@mastodon.social         [imported May 2026, 1,247 posts]
    @alice@lemmy.ml                [imported May 2026, 53 posts]
```

**Subscription data model:**
```rust
struct Subscription {
    id: String,                 // UUID
    address: String,            // "@user@domain", "!community@domain", URL
    resolved_url: String,       // actor URL (resolved via WebFinger)
    protocol: Source,           // ActivityPub | Bluesky | Rss
    label: Option<String>,      // user-chosen display name
    ap_kind: Option<ApContentKind>, // Microblog | Forum | Gallery | Video
    subscribed_at: u64,
    last_fetched_at: u64,
    last_cursor: Option<String>, // outbox pagination cursor
    active: bool,
}
```

New redb table: `SUBSCRIPTIONS_TABLE`.

### 4.7 Frontend Filter Changes

**BEFORE:** Source-platform dropdown filter:
`🌐 All · 🦋 Bluesky · 🐘 Mastodon · 👽 Lemmy · 🥧 PieFed · 📖 mbin · 📘 FB · 📸 IG`

**AFTER:** Content-kind filter chips (already spec'd in TECH SPEC §6.2.4):
`📝 Microblog · 📸 Images · 🎬 Video · 📰 Articles · 🔗 Links · 🎵 Audio`

Plus a **secondary** source filter for edge cases:
`🌐 All Sources · ActivityPub · Bluesky · Archives · RSS`

The content-kind filter is primary. The source filter is secondary. Most users never touch the source filter.

The `ContentSource` struct on `BytescapeItem`/`FeedEntry` provides the domain without needing a platform variant:

```rust
pub struct ContentSource {
    pub protocol: Source,    // ActivityPub | Bluesky | Rss | Bytescape | Archive
    pub domain: String,      // "mastodon.social", "lemmy.ml", "pixelfed.social"
    pub ap_kind: ApContentKind, // Microblog | ForumPost | ForumComment | Photo | Video | Event
    pub community: Option<String>, // "!rust@lemmy.ml" for forum content
}

pub enum ApContentKind {
    Microblog,     // Note from Mastodon/Pixelfed/misskey/etc.
    ForumPost,     // Page/Note posted to a Group/community
    ForumComment,  // Note inReplyTo a forum post
    Photo,         // Note with Image attachments (Pixelfed)
    Video,         // Video object (PeerTube)
    Event,         // Event object
}
```

### 4.8 Migration Flow

**For a user coming from Mastodon:**

```
User opens Bytescape → creates @alice (AP actor)
  → "Import from previous platform"
  → Selects "Mastodon"
  → Enters mastodon.social instance URL
  → (Optional) enters old credentials for full import
  → Bytescape fetches:
    1. All posts via Mastodon API (existing mastodon connector code reused once for import)
    2. Following list
    3. Followers list
    4. Profile metadata
  → Posts stored in vault: source=ActivityPub, domain="mastodon.social", author_did=<old>, imported=true
  → Following list converted to subscriptions
  → Old identity added to ApActor.alsoKnownAs
  → Old identity saved as LinkedAccount with archived=true
  → (Optional) Mastodon Move activity if old credentials provided:
     Sends Move(old=Mastodon, new=Bytescape) → old followers auto-update
  → COMPLETE: User's post history in vault, follows migrated, identity linked
```

**For a user coming from Lemmy/PieFed:**

```
User opens Bytescape → creates @alice (AP actor)
  → "Import from previous platform"
  → Selects "Lemmy" (or "PieFed")
  → Enters lemmy.ml instance URL
  → (Optional) enters old credentials
  → Bytescape fetches:
    1. All posts via Lemmy API (existing lemmy connector code reused once for import)
    2. Subscribed communities list
  → Posts stored in vault: source=ActivityPub, domain="lemmy.ml", author_did=<old>
  → Communities converted to subscriptions:
     "!rust@lemmy.ml" → subscription (ap_kind=Forum)
  → Bytescape AP actor sends Follow(Group) to each community
     (standard AP — works without Move, the community accepts any AP actor)
  → Old identity added to ApActor.alsoKnownAs
  → COMPLETE: Post history imported, communities followed from new identity
```

**Key insight for Lemmy:** Move doesn't exist on Lemmy, but it's not needed. The Bytescape AP actor can `Follow(Group)` any Lemmy community via standard ActivityPub. `Follow` from `@alice@bytescape` to `!rust@lemmy.ml` works identically to `Follow` from `@alice@lemmy.ml`. The community's inbox doesn't care which server the actor is on. The `alsoKnownAs` declaration proves: "This is the same person, now at a new address."

---

## 5. Implementation Phases

### Phase 1: Local-First AP Identity (Sprint v29)

| Task | Agent | Description |
|------|-------|-------------|
| Source enum consolidation | Backend | 11 → 5 variants, update all references |
| Unified AP reader | Backend | New `activitypub/reader.rs` — fetch outbox from any AP actor, normalize to BytescapeItem |
| Local AP actor server | Backend | axum server on local port, actor document, inbox, outbox, WebFinger |
| ApActor.alsoKnownAs | Backend | Add field to ApActor, populate from keychain, serialize in to_activitystreams() |
| Decommission per-platform connectors | Backend | Archive mastodon/lemmy/mbin/piefed connector code, preserve import utilities |
| Subscription data model | Backend | Subscription struct, SUBSCRIPTIONS_TABLE, CRUD commands |
| LinkedAccount restructure | Backend | Add `write_capable`, `archived` fields, change upsert logic |
| Migration import flow | Backend | Reuse existing import code once per platform, add `alsoKnownAs` and subscription conversion |
| ContentKind + ContentSource types | Content | TypeScript types for new filter model |
| Subscription UI | Content | Settings screen: subscription list, add/remove UI |
| Source filter → content-kind filter | Frontend | Replace platform dropdown with content-kind chips |
| Connected Accounts → Identity + History | Frontend | Settings rewrite: identity section, subscriptions, write accounts, imported history |
| P2P AP delivery | Backend | Extend bytescape/1.0 protocol with AP_DELIVERY message type |

### Phase 2: Hosted Identity (when bytescape.social deploys)

- `did:web` identity registration
- DID Document with `alsoKnownAs` links
- Bluesky PDS migration (import repo, PLC rotation)
- AT↔AP bridge
- Move activity support for Mastodon
- Public reachability for AP actor

### Phase 3: Federation Maturity (future)

- Community stations for always-on relay
- Web portal (WASM Iroh)
- Email engine
- Full nomadic identity (FEP-ef61)

---

## 6. Impact Analysis

### What Gets Simpler

| Area | Before | After |
|------|--------|-------|
| Source enum | 11 variants, 1 per platform | 5 variants, 1 per protocol |
| Connector files | 7 live + 2 archive | 2 live + 2 archive |
| User onboarding | Link N accounts | Create 1 identity, subscribe |
| Credential storage | 5-7 keychain entries | 1-2 (write accounts) |
| Content reading | Authenticated per-platform API calls | Public outbox fetches |
| Frontend filters | Per-platform source dropdown | Content-kind chips + optional source |
| AP code | Scaffold (types exist, no live use) | Live protocol handler |
| Code duplication | 5 connectors with overlapping AP logic | 1 unified AP reader |

### What Gets More Complex

| Area | Before | After | Mitigation |
|------|--------|-------|------------|
| AP outbox parsing | N/A (API calls) | Must handle OrderedCollection pagination, object normalization | Existing Mastodon connector already parses AP objects — reuse normalization logic |
| Local server lifecycle | 1 server (Warp media) | 2 servers (Warp media + Axum AP) | Server manager pattern, shared port allocation |
| Content-type detection | Source platform determines type | Must detect from AP object structure | Heuristic: Page+Group=forum, Note+Image=gallery, Video=PeerTube, Note=microblog |
| Migration import | One-shot archive import | Two-step: import old data + link identity | Existing import code reused; alsoKnownAs is additive |

### Risk Assessment

| Risk | Likelihood | Impact | Mitigation |
|------|-----------|--------|------------|
| AP outbox parsing edge cases | Medium | Feed shows wrong content type or missing items | Start with Mastodon (most common AP outbox format), add Lemmy/PieFed variants incrementally |
| Local AP server not reachable from fediverse | High | Can't receive follows/replies from external servers | Acceptable for Phase 1 — reading works, writing works outbound, P2P federation works locally. Phase 2 fixes reachability. |
| Connector code removal breaks import functionality | Medium | Can't import old archives | Preserve import/parse functions, only remove live API/auth code |
| Per-platform API features lost (DMs, polls, etc.) | Low | Some platform-specific features unavailable | These features weren't implemented yet anyway. DMs route through P2P, not per-platform APIs. |

---

## 7. Success Criteria

1. User creates ONE Bytescape identity and immediately sees a subscription prompt: "Add a person, community, or feed URL to follow"
2. Subscribing to `@user@mastodon.social`, `!community@lemmy.ml`, and `@creator@pixelfed.social` all work through the same code path
3. The unified feed shows microblog posts, forum threads, and gallery photos interleaved chronologically with content-kind badges
4. Migrating from an old platform imports the user's post history into the vault and converts their follows to subscriptions
5. The AP actor document shows `alsoKnownAs` linking all previous identities
6. `cargo check` passes. Source enum has 5 variants. Per-platform AP connectors are archived.
7. No new credential prompts for reading content. Write credentials are optional and clearly labeled.
