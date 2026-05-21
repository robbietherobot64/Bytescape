# Bytescape Architecture — Reboot v1

**Escape Hatch planning document**
**Status:** Draft for discussion — nothing is final until we agree
**Date:** 2026-05-19

---

## 1. Core Identity (Locked)

**What Bytescape is:**
A new federated social network where your imported digital history is a first-class part of your living profile. You escape from any platform into a sovereign, customizable home on the web.

**The value prop:**
> Import your digital life from anywhere → it gets parsed, archived beautifully → and connected to a living social ecosystem you can still interact with.
>
> Takes your dead data and makes it alive again.

**Why it's different:**
Every existing platform treats migration as a one-time export. Bytescape treats imported history as *identity provenance* — your old posts are cryptographically linked to your new identity via `alsoKnownAs`, displayed alongside your new content, and filterable by source. You don't start fresh. You bring your whole history and it becomes part of your presence.

---

## 2. Key Design Decisions (Locked from conversation)

| Decision | Choice | Rationale |
|----------|--------|-----------|
| Primary onboarding | **Web-first** (sign up at bytescape.social) | Minimizes friction. No jargon, no downloads. |
| Desktop app | **Bytescape Browser** — full web browser + deep social integration | Unique positioning. Low-friction upgrade path. |
| Identity root | `did:web:bytescape.social:{username}` | Protocol-neutral. Both AP actor and AT PDS derive from it. Cutting edge — no one has made this work at scale. |
| Protocol primary | **ActivityPub** (inbox/outbox day one) | Fediverse reachability. Real federation from launch. |
| Protocol secondary | **AT Protocol PDS** (aspirational, not day-one) | Bluesky bridge. Universal identity requires both. |
| P2P | **Deferred** but architecture must allow it later | Enough differentiation already. Power-user feature. |
| Server language | **Rust** (axum, extending existing AP server) | Heavy lifting (AP parsing, import, crypto) already written in Rust. One stack. |
| Server database | **Postgres** | Concurrent connections. Production-grade. |
| Client database | **redb** (embedded, optional for desktop app) | Offline vault. Syncs with server. |
| Profile customization | **High** — MySpace/Tumblr spirit | Users make Bytescape their home on the web. Band profiles, business pages, personal archives. |

---

## 3. Proposed Architecture

### 3.1 Identity Model — `did:web` as Universal Root

```
                          did:web:bytescape.social:{username}
                                    │
                    ┌───────────────┴───────────────┐
                    │                               │
            AP Actor (Person)               AT Protocol PDS
     https://bs.social/@user          did:plc:... (optional)
        ActivityPub world                 Bluesky / AT world
                    │                               │
                    └───────────────┬───────────────┘
                                    │
                            alsoKnownAs:
                            - did:plc:... (Bluesky)
                            - https://mastodon.social/@olduser
                            - https://facebook.com/olduser
```

**How it works:**
1. User signs up → `@username@bytescape.social` is minted
2. Server computes Ed25519 keypair → derives `did:key` → stores in DB
3. Server serves `/.well-known/did.json` with `did:web` DID Document
4. The `did:web` DID Document lists the AP actor URL as a service endpoint
5. AP actor document includes `alsoKnownAs` pointing to imported identities
6. When Bluesky PDS is added later, the DID Document gains an AT Protocol service endpoint

### 3.2 Server Components

```
bytescape.social (single deployable)
├── Caddy (reverse proxy, auto-TLS)
├── Postgres (primary database)
└── bytescape-server (Rust, axum)
    ├── Identity Service
    │   ├── Signup / login
    │   ├── Key generation & storage
    │   ├── DID Document serving
    │   └── WebFinger
    ├── ActivityPub Service
    │   ├── Inbox (POST /@{user}/inbox)
    │   ├── Outbox (GET /@{user}/outbox)
    │   ├── Followers / Following
    │   ├── HTTP Signatures
    │   └── Send activities (outbound delivery)
    ├── Import Pipeline
    │   ├── Facebook JSON parser
    │   ├── Instagram JSON parser
    │   ├── Bluesky AT Protocol import
    │   ├── Mastodon API import
    │   ├── Generic AP outbox import
    │   └── alsoKnownAs provenance generation
    ├── Profile Service
    │   ├── Public profile page
    │   ├── Feed display (filterable by source, date)
    │   ├── Media gallery
    │   ├── Profile customization (widgets, themes)
    │   └── Custom pages (band profiles, business pages)
    ├── Vault API
    │   ├── File browser (thumbnail grid + list view)
    │   ├── Metadata per file (post link, date, location)
    │   └── Offline sync for desktop clients
    ├── Feed Service
    │   ├── Following feed (AP inbox aggregation)
    │   ├── Subscriptions (communities, hashtags)
    │   └── Content-kind filters
    └── Admin / Moderation
        ├── Instance management
        ├── Federation control
        └── Reporting
```

### 3.3 The Bytescape Browser (Desktop / Mobile App)

```
Bytescape Browser (Tauri)
├── Browser Chrome
│   ├── URL bar with navigation
│   ├── Tabs (open links from feed in new tabs)
│   ├── Bookmarks
│   ├── History
│   └── Settings
├── Social Shell
│   ├── Home page (your feed)
│   ├── Profile viewer/editor
│   ├── Vault (local synced archive)
│   ├── Notifications
│   └── Identity management
└── P2P Layer (future)
    ├── Iroh node for direct connections
    ├── Offline vault sync
    └── Peer-to-peer content sharing
```

**Key insight:** The Tauri app is already a webview. "Full browser" means adding chrome UI (tabs, URL bar, bookmarks, history) around the existing rendering engine. This is a substantial frontend project but architecturally straightforward — the webview becomes the rendering surface, the Rust backend handles browser logic (URL parsing, bookmarks storage, etc.).

### 3.4 Import Pipeline

```
Source export file / API
        │
        ▼
Parser (normalize to unified schema)
        │
        ├── Content (text, media refs, metadata)
        ├── Media (images, video → blob storage)
        └── Provenance (original URL, platform, timestamp)
        │
        ▼
Vault Storage
        │
        ├── Post record (DB: source, date, content, media_ids)
        ├── Media blob (S3 / local filesystem / Iroh)
        └── Provenance link (alsoKnownAs for user identity)
        │
        ▼
Profile Display (public feed, filterable by source + date)
        │
        ▼
alsoKnownAs (user's AP actor declares old identities)
```

**Priority order for parsers:**
1. Facebook JSON export (most complete archive format, covers photos, posts, comments, reactions)
2. Bluesky AT Protocol (API-based, no export needed — fetch all posts via AT Protocol)
3. Instagram JSON export (photos, captions, comments)
4. Mastodon API / Mastodon export (posts, media, follows)
5. Generic AP outbox (catch-all for any AP-compatible platform)
6. Twitter JSON export (if still desired)

### 3.5 Data Model (Minimal MVP)

```rust
// User
struct User {
    id: Uuid,
    username: String,           // "alice"
    display_name: String,       // "Alice"
    did_key: String,            // "did:key:z6Mk..."
    ap_actor_url: String,       // "https://bytescape.social/@alice"
    web_did: String,            // "did:web:bytescape.social:alice"
    bio: String,
    avatar_url: Option<String>,
    header_url: Option<String>,
    created_at: DateTime,
}

// Post (unified — both imported and native)
struct Post {
    id: Uuid,
    user_id: Uuid,
    source: Source,              // Bytescape | ActivityPub | Bluesky | Archive
    original_url: Option<String>, // URL on original platform
    content: String,             // HTML content
    content_type: ContentKind,   // Microblog | Article | Image | Video | Audio
    created_at: DateTime,        // original post timestamp
    imported_at: Option<DateTime>,
    media_ids: Vec<Uuid>,
    community: Option<String>,   // "!rust@lemmy.ml" for forum content
    reply_parent_id: Option<Uuid>,
    visibility: Visibility,      // Public | Followers | Private
}

// Media
struct Media {
    id: Uuid,
    post_id: Uuid,
    storage_url: String,         // S3 / local path / blob hash
    thumbnail_url: Option<String>,
    mime_type: String,
    width: Option<i32>,
    height: Option<i32>,
    alt_text: Option<String>,
    location: Option<GeoPoint>,
    taken_at: Option<DateTime>,  // camera timestamp
}

// Subscription (who/what the user follows)
struct Subscription {
    id: Uuid,
    user_id: Uuid,
    target_type: TargetType,     // Person | Community | Hashtag | RSS
    target_uri: String,          // AP actor URL, community URL, hashtag, feed URL
    label: Option<String>,
    ap_kind: ContentKind,
    created_at: DateTime,
}

// Import Session (tracks a migration)
struct ImportSession {
    id: Uuid,
    user_id: Uuid,
    source: Source,
    platform: String,            // "facebook", "bluesky", "twitter"
    posts_imported: i32,
    media_imported: i32,
    started_at: DateTime,
    completed_at: Option<DateTime>,
    also_known_as_uri: String,   // added to user's AP actor
}
```

---

## 4. Gaps / Open Questions for Discussion

### 4.1 Full Browser — How Full?

Building a real web browser is a massive undertaking. The Tauri app is a webview wrapper — adding tabs, URL bar, bookmarks, history, downloads manager, settings — that's weeks or months of UI work before any social features.

**Options:**
- A) **Full browser from day one** — tabs, URL bar, bookmarks, history, the works. The social features are an overlay on the browser. This is the vision but the longest path to shipping.
- B) **Browser shell MVP** — URL bar + single-window navigation. Open links from feed in new "tabs" that are more like panels. Add full browser chrome incrementally.
- C) **Social-first, browser later** — Ship the social app first (feed, profile, vault). Add browser chrome in v2.

**Which direction?** A, B, or C? Or something else entirely?

### 4.2 Identity Key Management

`did:web` is a *did method* — it relies on the domain serving the DID Document at `/.well-known/did.json`. The private keys are managed by the server. This means:

- **The server holds signing keys** for both AP and AT Protocol identities
- Users trust bytescape.social with their keys (same as any hosted service)
- Power users can export their keys and self-host later

**Is server-held key management acceptable for MVP?** Or do we need client-side key generation from day one?

### 4.3 AT Protocol PDS — When?

The AT Protocol PDS is a separate server that must:
- Host user repositories (AT Protocol data)
- Serve XRPC endpoints
- Firehose to Bluesky Relay
- Manage `did:plc` rotation

**Are we implementing this in-house (fork/write our own PDS) or using an existing implementation (Tranquil PDS)?** And are we shipping it day one, or is it a post-MVP milestone?

### 4.4 Import vs Fetch

For imported archives (Facebook, Instagram, Twitter), the user uploads a file. For Bluesky and fediverse content, the user authenticates and we fetch their history via API.

**Does the MVP need all import sources, or do we prioritize one (Facebook JSON) for launch and add others iteratively?**

### 4.5 Profile Customization — How Deep MVP?

"High customizability" means different things:
- Custom CSS/themes
- Widget system (drag-and-drop modules)
- Custom HTML/CSS/JS (sandboxed)
- Multiple page types (personal, band, business)

**What's the MVP profile customization level?** A CSS theme picker and a bio field? A widget drag-and-drop builder? Full custom HTML?
