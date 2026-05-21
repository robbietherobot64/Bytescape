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

**Decision:** Full browser vision, but **web-first launch**. Ship bytescape.social as a web app first. The desktop browser app wraps the same web app with additional native capabilities.

- **Phase 0:** Web app at bytescape.social — feed, profile, vault, import. Iterate fast on features.
- **Phase 1:** Tauri wrapper with browser chrome (tabs, URL bar, bookmarks, history).
- **Phase 2:** Full general-purpose browser with deep social integration.

### 4.2 Client-Side Key Generation

**Decision:** Worth doing if complexity is acceptable. Web Crypto API + WASM for Ed25519 key generation in-browser. Public key sent to server, private key stays client-side (localStorage for web, OS keychain for desktop). Recovery via escrow bundle (existing pattern ports directly).

### 4.3 Sign Up with Bluesky — Day One

**Decision:** Users sign up with Bluesky credentials → automatically get a `@user@bytescape.social` AP identity. Bluesky `did:plc` goes in `alsoKnownAs`. Bluesky used for auth + AT Protocol operations; AP server handles fediverse interaction. **Full AP actor (inbox/outbox) created on signup — not optional infrastructure.** AT Protocol PDS not needed day one.

### 4.4 Import Sources — As Many as Possible

**Decision:** All sources in priority order. RSS is a force multiplier — YouTube, Reddit, blogs all have RSS feeds. One adapter covers many sources.

1. Facebook JSON export
2. Bluesky AT Protocol (API)
3. Instagram JSON export
4. Mastodon / fediverse (export or API)
5. Twitter JSON export
6. RSS (YouTube, Reddit, blogs, newsletters)
7. Generic AP outbox
8. Reddit API

### 4.5 Profile Customization — Theme Picker First

**Decision:** CSS theme picker MVP (6-8 themes + custom CSS overrides). Widget builder, custom pages, full sandboxed HTML/CSS/JS in later phases.

---

## 5. Confirmed Decisions (from second review)

### 5.1 Frontend Stack

**User's take:** "The frontend has become clunky. Open to a full rewrite."

**My response (below). Decision pending.**

### 5.2 Bluesky Signup → Full AP Actor

**Decision:** Yes. Signing up with Bluesky creates a full AP actor with inbox/outbox. The server is centralized infrastructure that makes this possible. Acceptable trade-off — decentralized AP server technology doesn't exist yet. We can explore dispersing infrastructure later.

### 5.3 Server Language

**Decision:** Rust (axum). No objection. Single stack, existing codebase reuse.

### 5.4 Media Storage

**Decision:** S3-compatible (MinIO initially, DigitalOcean Spaces or similar for scale). Confirmed.

### 5.5 Import Processing

**Decision:** Async background processing. Multiple workflows:
- **API-based** (Bluesky, Mastodon, Reddit): Background job fetches posts. User can browse the site while it runs. Notification on completion.
- **Upload-based** (Facebook, Instagram, Twitter): User uploads archive → server parses in background → progress UI → notification when done.
- Facebook doesn't allow live API import of history — only via GDPR data export ZIP. That's fine, the ZIP upload flow covers it.
- **RSS-based** (YouTube, Reddit, blogs): Subscribe to feed URL → periodic background fetch. Ongoing, not one-time.

---

## 6. Frontend Framework Question

User asked: *"What would the benefit of a rewrite from first principles be, and are there any front end frameworks out there that could be better than what we are using?"*

### Current state: React + TypeScript + Vite + Tauri

**Problems with the current frontend:**
- 57 components, 25 screens, 5,346 lines of CSS in a single file (before v28 extraction started)
- `DataProvider` with 119 methods — monolithic, hard to reason about
- State spread across Zustand stores, local state, and some legacy patterns
- The feed rebuild in §6.2 was necessary because the old implementation had 30+ GB memory issues

**Benefits of a rewrite from first principles:**
- You own the architecture from the ground up — no "this was built before we knew what we were doing" cruft
- The component tree, data flow, and routing can be designed for the actual use cases (profile-first, import-first, browser-as-overlay) rather than the evolved mess of 17 sprints
- You can drop dead code paths (old Mastodon/Threadiverse connectors, per-platform source filters, unused screens)

### Options worth considering

**Stay with React + TypeScript + Vite** if you want to keep the existing component tree mostly intact. The 25 screens, stores, and types are all reusable — they just need a new server API layer instead of Tauri IPC. Vite builds fast, React has the biggest ecosystem, and Tauri wraps it natively.

**Solid.js** — same Reactive paradigm as React but with finer-grained reactivity (no virtual DOM, no re-render overhead). Smaller, faster, simpler. Components are just functions, not classes with lifecycle. JSX compatible so much of the existing markup could be ported. But smaller ecosystem, fewer libraries.

**Svelte** — compiler-based, ships minimal JS, truly reactive. Great DX, fast builds, no virtual DOM. Learning curve is shallow if you know HTML/CSS/JS. But ecosystem is smaller than React, and porting 25 screens of React would be a rewrite (not a refactor).

**Vue** — similar capability to React but with templates instead of JSX. Easier for designers to contribute. Growing ecosystem. But same rewrite cost as Svelte.

**My take:** If you're open to a rewrite and want the cleanest possible foundation for the browser vision, **Solid.js** is the most interesting option. It shares React's mental model (components, props, signals instead of state/setters), so porting is easier than Svelte or Vue, but it's genuinely smaller and faster. If you want to ship faster, **React + Vite** is fine — the current frontend works, it just needs API layer refactoring.

**But this decision can wait.** The next document should be the server implementation plan (Rust, axum, Postgres, S3), since the server is what everything depends on. The frontend can be iterated on after. **Do you want me to draft the server implementation plan next?**


