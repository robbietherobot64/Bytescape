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

## 4. Answered Decisions (from user review)

### 4.1 Full Browser — Web-First Launch

**Decision:** Full browser vision, but **web-first launch**. Ship bytescape.social as a web app first. The desktop browser app wraps the same web app with additional native capabilities. This lets us iterate on functionality fast, then add browser chrome in the Tauri wrapper.

- **Phase 0:** Web app (React SPA) at bytescape.social — feed, profile, vault, import
- **Phase 1:** Tauri wrapper around the web app with browser chrome (tabs, URL bar, bookmarks)
- **Phase 2:** Browser becomes a full general-purpose web browser with deep social integration

_Impact: The React SPA from the current codebase is mostly reusable. Tauri is already set up for this — it's a webview wrapper._

### 4.2 Client-Side Key Generation

**Decision:** Worth doing if it doesn't add massive complexity. We need to investigate whether `Web Crypto API` + WASM can generate Ed25519 keys in-browser and store the encrypted secret in local storage (for web) or the OS keychain (for desktop).

- **Web:** Generate keypair in browser on signup → send public key to server → server serves DID Document pointing to public key → server never holds the private key
- **Desktop:** OS keychain via Tauri plugin (already exists)
- **Trade-off:** Lost private key = lost identity. Recovery via escrow bundle (like the current system's recovery code flow).

_Impact: The current codebase already implements this pattern — `identity_init_full_recovery` with blind escrow. The concept ports directly._

### 4.3 Sign Up with Bluesky — Day One

**Decision:** Users can sign up with their Bluesky account as a friction eliminator. This means:

- **Bluesky-logged-in users** get a generated `@user@bytescape.social` AP identity automatically
- Their Bluesky `did:plc` goes in `alsoKnownAs`
- They can use Bluesky credentials for auth, with a Bytescape-native AP identity underneath
- The AT Protocol PDS is **not** needed day one — we use Bluesky's public API for feed/post operations, and our AP server for fediverse interaction
- Full PDS hosting comes later

_Note from architect: This is essentially the v29 model (Bluesky as linked write-account, AP as primary identity). The difference is that signup flow surfaces the Bluesky option first, not as an afterthought. The current codebase already supports this pattern._

### 4.4 Import Sources — As Many as Possible

**Decision:** Every import source reduces friction and increases adoption. Priority:

1. Facebook JSON export (most complete archive: posts, photos, comments, reactions, friends list)
2. Bluesky AT Protocol (API-based, fetch all posts + media) 
3. Instagram JSON export (photos, captions, comments)
4. Mastodon / fediverse (export or API)
5. Twitter JSON export
6. **RSS** — subscribe to YouTube channels, Reddit user profiles/subreddits, blogs, newsletters
7. **Generic AP outbox** — subscribe to any AP actor's outbox as import
8. Reddit API (limited, post history only after certain point)

_Note: RSS is powerful here — a YouTube channel has an RSS feed. A Reddit user has an RSS feed for their posts. Blog has RSS. This lets us claim "import from anywhere with a feed" without custom parsers for every source._

### 4.5 Profile Customization — Theme Picker First

**Decision:** Start with CSS theme picker. Expand to widget system, custom pages, and full HTML/CSS/JS customization incrementally.

- **MVP:** Theme picker (6-8 curated themes + custom CSS overrides)
- **Phase 2:** Widget system (drag-and-drop modules: bio, gallery, recent posts, music player, guestbook)
- **Phase 3:** Custom pages (band profiles, business pages, portfolio)
- **Phase 4:** Full custom HTML/CSS/JS (sandboxed, MySpace-style)

_Impact: Theme system can reuse the existing theme engine (Cozy/Desktop/Midnight/Hacker) with minimal adaptation._

---

## 5. Remaining Gaps (Need Your Input)

### 5.1 Frontend Stack for Web-First Launch

The current codebase uses **React + TypeScript + Vite** with **Tauri** as the desktop wrapper. If we're going web-first:

- **Option A:** Keep React + Vite, deploy the current SPA as a web app. The Tauri app wraps the same SPA with browser chrome. This is zero-rewrite for the frontend.
- **Option B:** Switch to a different frontend framework (Svelte, Solid, etc.) for the web app. The Tauri app wraps whatever the web app is.

**My recommendation is A** — the frontend is already built and works. We need to refactor it (remove dependency on Tauri IPC for the web target, add server API calls via `fetch`), but the component tree, types, stores, and screens are all reusable. The `DataProvider` abstraction from v28 already anticipates this (TauriDataProvider vs RestDataProvider).

**Do you have any objection to keeping React + TypeScript for the web app?**

### 5.2 Sign-up Flow Architecture

When a user signs up with Bluesky:

1. They click "Sign up with Bluesky" → OAuth flow
2. The server creates a `@username@bytescape.social` identity
3. Their Bluesky `did:plc` is linked via `alsoKnownAs`
4. **Now what?** 

Do they get a full AP actor immediately (inbox/outbox reachable from the fediverse)? Or does the Bluesky-linked identity only use AP for reading (subscriptions, outbox fetches) while posting goes through Bluesky's API?

**I think the answer is: they get a full AP actor day one** — the server needs an inbox to receive follows from fediverse users, and an outbox to publish. The Bluesky link is for auth and for AT Protocol operations. But this means the AP server is a core component from launch, not optional infrastructure. **Is that consistent with your vision?**

### 5.3 Server Language Confirmation

I proposed Rust (axum) because the heavy lifting is already in Rust. But for rapid web-first iteration:

- **Rust:** Great performance, great for AP/AT protocol work, existing codebase. Slower iteration.
- **JS/TS (Node/Bun):** Faster iteration on the web app. Protocol work would need to be rewritten or called as a subprocess.
- **Hybrid:** Rust server for AP/import/crypto, JS frontend server for the web app.

**My recommendation is Rust-only** to keep a single stack and reuse the existing AP server, import parsers, and crypto code. The axum server from v29 is already a workable foundation — it just needs to be extended from single-user to multi-user and connected to Postgres instead of redb.

**Do you want to commit to Rust for the server, or explore other options?**

### 5.4 File / Media Storage

For the vault (imported media, profile images, post attachments):

- **S3-compatible object storage** (MinIO, DigitalOcean Spaces, AWS S3) — scalable, reliable, standard
- **Local filesystem** — simpler, but doesn't scale
- **Iroh blobs** — P2P native, but adds complexity and Iroh isn't battle-tested as a primary storage backend

**My recommendation is S3-compatible** (self-hosted MinIO initially, migrate to DO Spaces for scale). The Iroh blob system can be layered on later for P2P vault sync.

**Does S3-based storage feel right, or do you have another preference?**

### 5.5 Import Processing Model

Importing a Facebook archive (multiple GB of JSON + photos + videos) is compute-intensive. Process:

1. User uploads ZIP or connects API
2. Server parses and normalizes
3. Server processes media (thumbnails, dedup)
4. Server stores posts + media
5. Server updates user's `alsoKnownAs`

**Is synchronous processing acceptable (user waits for import to complete), or should this be async (upload → background job → notification when done)?** Facebook archives can take minutes to process.

