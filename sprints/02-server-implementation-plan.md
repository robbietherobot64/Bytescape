# Server Implementation Plan — bytescape.social

**Escape Hatch — planning document**
**Status:** Draft for review
**Date:** 2026-05-19

---

## 1. Crate Structure

```
bytescape-server/
├── Cargo.toml
├── src/
│   ├── main.rs              # Entry point, server startup
│   ├── config.rs            # Environment/config loading
│   ├── app.rs               # App state, router construction
│   │
│   ├── db/
│   │   ├── mod.rs           # Pool setup, migrations
│   │   ├── schema.rs        # Diesel/SeaORM schema
│   │   ├── users.rs         # User CRUD
│   │   ├── posts.rs         # Post CRUD
│   │   ├── media.rs         # Media CRUD
│   │   ├── subscriptions.rs # Subscription CRUD
│   │   ├── imports.rs       # Import session tracking
│   │   └── follows.rs       # Follows/followers
│   │
│   ├── identity/
│   │   ├── mod.rs           # Identity creation, key management
│   │   ├── did.rs           # did:web DID Document generation
│   │   ├── webfinger.rs     # /.well-known/webfinger
│   │   └── keys.rs          # Ed25519 key generation (accepting client keys)
│   │
│   ├── activitypub/
│   │   ├── mod.rs           # Router: /@{user}/inbox, outbox, followers, following
│   │   ├── actor.rs         # Actor document generation (+ alsoKnownAs)
│   │   ├── inbox.rs         # POST /@{user}/inbox — receive activities
│   │   ├── outbox.rs        # GET /@{user}/outbox — published activities (paginated)
│   │   ├── followers.rs     # Followers/following collections
│   │   ├── webfinger.rs     # /.well-known/webfinger
│   │   ├── activities.rs    # Activity types (Create, Follow, Accept, Like, Announce)
│   │   ├── signatures.rs    # HTTP signature verification + signing
│   │   └── delivery.rs      # Outbound activity delivery to remote inboxes
│   │
│   ├── api/                 # REST API for the frontend
│   │   ├── mod.rs           # Routes: /api/...
│   │   ├── auth.rs          # Signup, login, Bluesky OAuth
│   │   ├── profile.rs       # Profile CRUD, customization
│   │   ├── feed.rs          # Feed endpoints (following, subscriptions)
│   │   ├── vault.rs         # Vault/file browser endpoints
│   │   ├── imports.rs       # Import trigger, status
│   │   └── admin.rs         # Moderation, federation control
│   │
│   ├── import/
│   │   ├── mod.rs           # Import dispatcher
│   │   ├── facebook.rs      # Facebook JSON export parser
│   │   ├── bluesky.rs       # Bluesky AT Protocol fetcher
│   │   ├── instagram.rs     # Instagram JSON export parser
│   │   ├── mastodon.rs      # Mastodon API fetcher
│   │   ├── twitter.rs       # Twitter JSON export parser
│   │   ├── rss.rs           # RSS/Atom feed parser
│   │   └── ap_outbox.rs     # Generic AP outbox fetcher
│   │
│   ├── storage/
│   │   ├── mod.rs           # Storage trait + implementations
│   │   ├── s3.rs            # S3-compatible blob storage
│   │   └── local.rs         # Local filesystem (dev/testing)
│   │
│   └── worker/
│       ├── mod.rs           # Background job queue
│       ├── import_jobs.rs   # Async import processing
│       └── delivery_jobs.rs # AP outbound delivery retries
```

**Relationship to existing codebase:**
- `src/activitypub/` extends the existing `src-tauri/src/activitypub/` — same logic, adapted for multi-user + Postgres
- `src/import/` ports from existing `src-tauri/src/commands/import.rs` — the parsers are reusable; the Tauri command layer is replaced with async worker jobs
- `src/identity/` ports from existing `src-tauri/src/keychain_encrypted.rs` — the crypto primitives are the same; key storage moves from file to DB
- Everything else (API layer, auth, storage, worker queue) is new

---

## 2. Technology Choices

| Layer | Choice | Rationale |
|-------|--------|-----------|
| **HTTP framework** | **axum** v0.7+ | Existing v29 codebase uses it. Best Rust async HTTP framework. |
| **Database** | **Postgres** 16+ | Production-grade, concurrent, standard. Diesel or SeaORM for schema. |
| **ORM** | **SeaORM** | Async-native, works well with axum. More flexible than Diesel for dynamic queries. |
| **Object storage** | **S3-compatible** (MinIO → DO Spaces) | Confirmed. |
| **Background jobs** | **SQLite-backed job queue** inside Postgres (simple) or **Bull-equivalent** (pg_graphql) | Minimal dependencies. Import jobs and delivery retries. |
| **HTTP client** | **reqwest** | Already in dependency tree. Used for AP delivery, Bluesky API, RSS fetching. |
| **Crypto** | **ed25519-dalek** + **Web Crypto API** (client-side) | Key generation can happen in browser. Server only ever sees public keys. |
| **Frontend** | React + TypeScript + Vite (TBD) | Decision deferred — server works independently of frontend choice. |

---

## 3. Core Data Flow: Signup to First Activity

### 3.1 Signup Flow (Web)

```
User visits bytescape.social
    → Clicks "Sign up" or "Sign up with Bluesky"
    → [Sign Up] User enters username + email + password
        → Browser: Web Crypto API generates Ed25519 keypair
        → Browser stores private key in localStorage (encrypted with password hash)
        → Browser sends public key + username + email to server
        → Server: creates user record in Postgres
        → Server: creates AP actor record
        → Server: serves POST /api/auth/signup → { token, actor_url }
        → Frontend redirects to onboarding (import prompt + profile setup)
    
    → [Sign up with Bluesky] Bluesky OAuth flow
        → User authorizes Bytescape on bsky.social
        → Server receives Bluesky did + handle + access token 
        → Server generates @username@bytescape.social (auto or user-chosen)
        → Same: browser generates Ed25519 keypair, sends public key
        → Server creates user + AP actor + links Bluesky did as alsoKnownAs
        → Server fetches Bluesky posts (background, async)
        → User lands in Bytescape with partially imported Bluesky history + AP identity active
```

### 3.2 Identity Creation Flow

```
1. Browser generates Ed25519 keypair (Web Crypto API)
    → privateKey stored in localStorage, encrypted
    → publicKey sent to server as hex/bytes

2. Server creates:
    ┌─ users table:
    │   username, display_name, email, public_key (hex),
    │   ap_actor_id (UUID), created_at
    │
    └─ ap_actors table:
        username, domain ("bytescape.social"), public_key (hex),
        also_known_as (JSON array), inbox_url, outbox_url,
        followers_url, following_url,
        created_at

3. Server serves:
    GET /.well-known/did.json
    → {"id": "did:web:bytescape.social:{username}",
       "verificationMethod": [{"publicKeyMultibase": "..."}],
       "service": [{"id": "#ap", "type": "ActivityPub",
                     "serviceEndpoint": "https://bytescape.social/@{username}"}]}
    
    GET /.well-known/webfinger?resource=acct:username@bytescape.social
    → {"subject": "acct:username@bytescape.social",
       "links": [{"rel": "self", "type": "application/activity+json",
                  "href": "https://bytescape.social/@username"}]}
    
    GET /@username
    → Full AP actor document (JSON-LD)
```

### 3.3 Import Flow (Async)

```
User triggers import:
    → POST /api/imports → { source, file_upload (or API credentials) }
    → Server creates ImportSession record (status: "pending")
    → Server enqueues background job
    → Frontend shows "Import in progress — we'll notify you when it's done"
    
Background job:
    → Parses archive / fetches API
    → For each post:
        1. Normalize to internal schema
        2. Store media blobs → S3
        3. Create Post record in DB
        4. If this is a user's own content from a previous platform:
           → Update user's alsoKnownAs if not already set
    → For each follow/subscription:
        1. Convert to Subscription record
        2. For fediverse follows: send AP Follow activity to target
    → Mark ImportSession as "completed"
    → Notify user (in-app or email)
```

### 3.4 Federation Flow (Inbound)

```
Remote server sends activity to POST /@user/inbox
    → 1. HTTP signature verification
    → 2. Parse activity type (Follow, Create, Like, Announce, etc.)
    → 3. Validate activity (check object exists, check permissions)
    → 4. Apply side effects:
        - Follow: create follow record, send Accept back
        - Create(Note): store post in user's feed, fan out to followers
        - Like: record like
        - Announce: record boost
    → 5. Return 202 Accepted
```

### 3.5 Federation Flow (Outbound)

```
User creates a post / follows someone / likes something
    → 1. Create local record in DB
    → 2. Build AP activity (Create(Note), Follow, Like, etc.)
    → 3. Look up recipients:
        - Post: all followers' inboxes
        - Follow: target actor's inbox
        - Like: target post's author's inbox
    → 4. For each recipient inbox:
        - Sign HTTP request with user's key
        - POST activity to inbox
        - On failure: retry with exponential backoff (background job)
```

---

## 4. Postgres Schema (Minimal MVP)

```sql
-- Users
CREATE TABLE users (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    username        TEXT NOT NULL UNIQUE,  -- "alice"
    display_name    TEXT NOT NULL,
    email           TEXT UNIQUE,
    public_key      TEXT NOT NULL,          -- hex-encoded Ed25519 public key
    bio             TEXT DEFAULT '',
    avatar_url      TEXT,
    header_url      TEXT,
    theme           TEXT DEFAULT 'default', -- theme picker
    custom_css      TEXT DEFAULT '',       -- custom CSS overrides
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- AP Actor (one per user, auto-created on signup)
CREATE TABLE ap_actors (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id         UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    username        TEXT NOT NULL,          -- same as user's username
    domain          TEXT NOT NULL DEFAULT 'bytescape.social',
    public_key      TEXT NOT NULL,          -- same as user's public_key
    also_known_as   JSONB DEFAULT '[]',    -- ["did:plc:...", "https://old.instance/@user"]
    inbox_count     INTEGER DEFAULT 0,     -- cached counts for actor doc
    outbox_count    INTEGER DEFAULT 0,
    followers_count INTEGER DEFAULT 0,
    following_count INTEGER DEFAULT 0,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(username, domain)
);

-- Posts (unified — both imported and native)
CREATE TABLE posts (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id         UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    source          TEXT NOT NULL,          -- "bytescape" | "activitypub" | "bluesky" | "archive"
    source_url      TEXT,                  -- original URL on source platform
    ap_object_id    TEXT UNIQUE,           -- AP object URI (for federation dedup)
    content         TEXT NOT NULL,         -- HTML content
    content_type    TEXT NOT NULL DEFAULT 'microblog',
    -- microblog | article | image | video | audio | link | event
    community       TEXT,                  -- "!rust@lemmy.ml" for forum content
    reply_parent_id UUID REFERENCES posts(id),
    visibility      TEXT NOT NULL DEFAULT 'public',
    -- public | followers | private
    created_at      TIMESTAMPTZ NOT NULL,  -- original post timestamp
    imported_at     TIMESTAMPTZ,           -- when imported to Bytescape
    is_imported     BOOLEAN DEFAULT false,
    import_session_id UUID REFERENCES import_sessions(id),
    likes_count     INTEGER DEFAULT 0,
    shares_count    INTEGER DEFAULT 0,
    replies_count   INTEGER DEFAULT 0
);

-- Media attachments
CREATE TABLE media (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    post_id         UUID NOT NULL REFERENCES posts(id) ON DELETE CASCADE,
    storage_url     TEXT NOT NULL,          -- S3 URL
    thumbnail_url   TEXT,                  -- S3 URL (resized)
    mime_type       TEXT NOT NULL,
    width           INTEGER,
    height          INTEGER,
    alt_text        TEXT,
    location_lat    DOUBLE PRECISION,
    location_lng    DOUBLE PRECISION,
    taken_at        TIMESTAMPTZ,           -- camera timestamp
    file_size       BIGINT,                -- bytes
    md5_hash        TEXT                   -- for dedup
);

-- Follows / Subscriptions
CREATE TABLE follows (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    follower_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    followed_actor  TEXT NOT NULL,          -- AP actor URL
    follow_type     TEXT NOT NULL DEFAULT 'person',
    -- person | community | hashtag | rss
    label           TEXT,                  -- user-chosen display name
    status          TEXT NOT NULL DEFAULT 'pending',
    -- pending | accepted | rejected
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(follower_id, followed_actor)
);

-- Followers (incoming from AP — cached for actor document)
CREATE TABLE followers (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    actor_id        TEXT NOT NULL,          -- remote AP actor URL
    inbox_url       TEXT NOT NULL,          -- where to deliver activities
    user_id         UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    accepted        BOOLEAN DEFAULT true,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(actor_id, user_id)
);

-- Import sessions (tracks migration progress)
CREATE TABLE import_sessions (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id         UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    source          TEXT NOT NULL,          -- "facebook" | "bluesky" | "instagram" | etc.
    status          TEXT NOT NULL DEFAULT 'pending',
    -- pending | running | completed | failed
    total_posts     INTEGER DEFAULT 0,
    imported_posts  INTEGER DEFAULT 0,
    total_media     INTEGER DEFAULT 0,
    imported_media  INTEGER DEFAULT 0,
    error_message   TEXT,
    started_at      TIMESTAMPTZ,
    completed_at    TIMESTAMPTZ,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- Outbound delivery queue (for AP delivery retries)
CREATE TABLE delivery_queue (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id         UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    activity        JSONB NOT NULL,         -- full AP activity JSON
    inbox_url       TEXT NOT NULL,          -- target inbox
    retries         INTEGER DEFAULT 0,
    max_retries     INTEGER DEFAULT 5,
    last_error      TEXT,
    status          TEXT NOT NULL DEFAULT 'pending',
    -- pending | delivering | completed | failed
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    next_retry_at   TIMESTAMPTZ            -- for exponential backoff
);

-- Indexes
CREATE INDEX idx_posts_user_id ON posts(user_id);
CREATE INDEX idx_posts_created_at ON posts(created_at DESC);
CREATE INDEX idx_posts_source ON posts(source);
CREATE INDEX idx_posts_content_type ON posts(content_type);
CREATE INDEX idx_import_sessions_user_id ON import_sessions(user_id);
CREATE INDEX idx_follows_follower_id ON follows(follower_id);
CREATE INDEX idx_followers_user_id ON followers(user_id);
CREATE INDEX idx_delivery_queue_status ON delivery_queue(status)
    WHERE status = 'pending';
```

---

## 5. Import Pipeline Detail

### Import source priority and approach:

| Source | Method | Data Available | Complexity |
|--------|--------|---------------|------------|
| **Facebook** | ZIP upload (GDPR export) | Posts, photos, videos, comments, reactions, friends, events, messages | Medium — parsing is straightforward JSON, media extraction is heavy |
| **Bluesky** | AT Protocol API (authenticated) | All posts + media via `com.atproto.repo.getRecord` | Low — structured data, no parsing |
| **Instagram** | ZIP upload (GDPR export) | Photos, videos, captions, comments | Medium — similar to Facebook, less structured |
| **Mastodon** | Mastodon API + AP outbox | Posts, media, follows, lists | Medium — API provides structured data |
| **Twitter** | ZIP upload (GDPR export) | Tweets, media, DMs (partial) | Medium — JSON is straightforward, media linking is complex |
| **RSS** | Feed URL (ongoing subscription) | Posts, media enclosures | Low — standard format, one parser for all sources |
| **Generic AP** | AP actor outbox (URL) | Any public AP content | Medium — must handle varied AP object shapes |

### Facebook Import (Reference Implementation)

Facebook's GDPR export ZIP contains:
- `posts/` — posts with timestamps, content, and media references
- `photos/` — photo metadata and image files
- `videos/` — video metadata and files
- `comments/` — comments on posts and photos
- `reactions/` — likes/reactions
- `friends/` — friends list
- `messages/` — Messenger chat history (stored in /inbox/)

**Processing order:**
1. Parse `profile_information/profile_information.json` → set user bio, avatar
2. Parse `posts/` → create Post records (with `source: "archive"`, `imported: true`)
3. Parse `photos/` and `videos/` → upload media to S3, create Media records linked to Posts
4. Parse `comments/` → create Post records with `reply_parent_id` linking to original posts
5. Parse `friends/` → convert to Follow records (will attempt to find on AP if possible)
6. Update `alsoKnownAs` with Facebook profile URL
7. Mark ImportSession as completed
8. Notify user

---

## 6. API Routes

### Authentication
```
POST /api/auth/signup            — Create account (public key sent from browser)
POST /api/auth/signup/bluesky    — Sign up with Bluesky OAuth
POST /api/auth/login             — Email/password login
POST /api/auth/login/bluesky     — Login with Bluesky OAuth
POST /api/auth/logout            — Invalidate session
POST /api/auth/refresh           — Refresh JWT
```

### Profile
```
GET    /api/profile/me            — Current user's full profile
PUT    /api/profile/me            — Update profile (bio, display name, theme, custom CSS)
GET    /api/profile/{username}    — Public profile (feed + info)
GET    /api/profile/{username}/feed — Public feed (paginated, filterable by source + date)
GET    /api/profile/{username}/gallery — Public media gallery
```

### Feed
```
GET    /api/feed                  — Authenticated user's following feed
GET    /api/feed/subscriptions    — Content from communities/hashtags
GET    /api/feed/notifications    — Notifications (follows, likes, replies)
```

### Posts
```
POST   /api/posts                 — Create post
GET    /api/posts/{id}            — Get single post with thread
DELETE /api/posts/{id}            — Delete post
POST   /api/posts/{id}/like       — Like post
POST   /api/posts/{id}/reply      — Reply to post
POST   /api/posts/{id}/share      — Share/boost post
```

### Vault
```
GET    /api/vault                 — All media (paginated, filterable)
GET    /api/vault/media/{id}      — Single media detail
GET    /api/vault/stats           — Total counts by source
GET    /api/vault/export          — Export all data as JSON
```

### Imports
```
POST   /api/imports               — Start new import
GET    /api/imports               — List import sessions
GET    /api/imports/{id}          — Import progress/status
DELETE /api/imports/{id}          — Cancel import
```

### ActivityPub
```
GET    /@{username}                   — Actor document (JSON-LD)
POST   /@{username}/inbox             — Receive activities
GET    /@{username}/outbox            — Published activities (paginated)
GET    /@{username}/followers         — Followers collection
GET    /@{username}/following         — Following collection
GET    /.well-known/webfinger         — WebFinger
GET    /.well-known/did.json          — DID Document (per-user — needs subdomain or path)
GET    /.well-known/nodeinfo          — Server metadata
GET    /.well-known/host-meta         — Legacy discovery
```

### Admin
```
GET    /api/admin/instances          — Known remote instances
PUT    /api/admin/instances/{domain} — Block/limit instance
GET    /api/admin/reports            — User reports
```

---

## 7. Deployment Architecture

```
                   Cloudflare Tunnel
                         │
                    bytescape.social:443
                         │
                       Caddy
                    (reverse proxy) 
                         │
                    ┌────┴────┐
                    │         │
               *.bytescape   Axum Server
               .social       (port 8080)
               subdomains    │
                    │    ┌───┴──────────────┐
                    │    │                  │
                    │  Postgres 16       MinIO (S3)
                    │  (port 5432)    (port 9000)
                    │
               Static files
               (React SPA via Vite build)
```

### Docker Compose MVP

```yaml
services:
  caddy:
    image: caddy:alpine
    ports: ["80:80", "443:443"]
    volumes: ["./Caddyfile:/etc/caddy/Caddyfile", "caddy_data:/data"]
    
  postgres:
    image: postgres:16-alpine
    environment:
      POSTGRES_DB: bytescape
      POSTGRES_PASSWORD: ${DB_PASSWORD}
    volumes: ["pgdata:/var/lib/postgresql/data"]
    healthcheck: { test: ["CMD", "pg_isready"] }
    
  minio:
    image: minio/minio
    command: server /data --console-address ":9001"
    volumes: ["minio_data:/data"]
    environment:
      MINIO_ROOT_USER: ${MINIO_ACCESS_KEY}
      MINIO_ROOT_PASSWORD: ${MINIO_SECRET_KEY}
    
  server:
    build: .
    ports: ["8080:8080"]
    environment:
      DATABASE_URL: postgres://bytescape:${DB_PASSWORD}@postgres/bytescape
      S3_ENDPOINT: http://minio:9000
      S3_ACCESS_KEY: ${MINIO_ACCESS_KEY}
      S3_SECRET_KEY: ${MINIO_SECRET_KEY}
      DOMAIN: bytescape.social
      RUST_LOG: info
    depends_on:
      postgres: { condition: service_healthy }
      minio: { condition: service_started }

volumes:
  pgdata:
  minio_data:
  caddy_data:
```

---

## 8. Migration from Current Codebase

### What stays (with adaptation):
| Module | Adaptation Needed |
|--------|-------------------|
| `activitypub/actor.rs` | Add multi-user support, `alsoKnownAs` from DB, Postgres-backed |
| `activitypub/server.rs` | Change from single-user localhost to multi-user production server |
| `activitypub/reader.rs` | Reuse as-is — fetches AP outboxes, normalizes to internal format |
| `activitypub/signatures.rs` | Reuse as-is — HTTP signature verification is protocol-level |
| `keychain_encrypted.rs` | **Replaced** — key storage moves from encrypted file to DB + client-side |
| `commands/import.rs` parsers | **Port logic, remove Tauri command wrapper** — the Facebook/Instagram/Bluesky parsing code is reusable; the Tauri IPC interface is replaced with async worker jobs |
| `connectors/` (archived) | Reuse mastodon/lemmy API parsers for import — they already speak the APIs |
| `FeedEntry`, `BytescapeItem` schemas | Reuse as Post model |
| `Source` enum | Reuse with 5-variant model |
| `ApContentKind` | Reuse |
| Redb schemas | **Replace with Postgres** — the schema patterns are reusable but the storage engine changes |

### What gets dropped:
| Module | Reason |
|--------|--------|
| Tauri IPC layer (`commands/`, `lib.rs` setup, background tasks) | Moving to web-first. Desktop app will be a wrapper around the web app. |
| Tauri-specific plugins (dialog, fs, opener) | Web app doesn't need them |
| P2P/Iroh (for now) | Deferred to power-user phase |
| Redb entirely | Replaced by Postgres on server side |
| `Media server` (Warp) | Media served through S3 URLs |
| All background startup tasks | Server handles its own lifecycle |
| `DataProvider` interface (frontend) | Replaced by direct REST API calls |
| Tauri IPC `invoke()` calls (frontend) | Replaced by `fetch()` to REST API |

---

## 9. Implementation Priority Order

| Step | Description | Effort | Depends On |
|------|------------|--------|------------|
| 1 | Create `bytescape-server` crate, axum skeleton, config loading | Small | Nothing |
| 2 | Postgres schema + migrations (SeaORM) | Small | Step 1 |
| 3 | Auth: signup with key generation, login, JWT | Medium | Steps 1-2 |
| 4 | Identity: did.json, webfinger, actor document | Medium | Steps 1-3 |
| 5 | ActivityPub: inbox + outbox + signatures + delivery | Large | Steps 1-4 |
| 6 | Profile: public profile page, bio, avatar, theme | Medium | Steps 1-4 |
| 7 | Posts: CRUD, feed endpoint, reply, like | Medium | Steps 1-4 |
| 8 | Vault: media upload, gallery, file browser | Medium | Steps 1-4 |
| 9 | Import pipeline: Facebook parser (first) + Bluesky API | Large | Steps 1-8 |
| 10 | Bluesky OAuth signup flow | Medium | Steps 1-7 |
| 11 | RSS import + subscription | Medium | Steps 1-7 |
| 12 | Background worker queue | Medium | Steps 1-2 |
| 13 | Admin/moderation | Small | Steps 1-7 |
| 14 | Docker Compose + deployment | Small | All above |

---

## 10. Answered Decisions

### 10.1 Client-Side Keys + Recovery

**Decision:** Encrypt private key with user's password before localStorage. Create a blind escrow recovery bundle (encrypted with recovery code) stored on the server. If user loses their device, they can recover via:
- Recovery code (like the existing v29 escrow system)
- Email-based recovery (send recovery link)
- Bluesky OAuth as fallback identity proof

This mirrors the existing `identity_init_full_recovery` pattern from the codebase.

### 10.2 `did:web` Multi-User via Subdomains

**Decision:** Each user gets `{username}.bytescape.social` as a wildcard subdomain. Caddy handles this. Example:
- `alice.bytescape.social/.well-known/did.json` → Alice's DID Document
- `bob.bytescape.social/.well-known/did.json` → Bob's DID Document

The DID identifier becomes `did:web:bytescape.social:alice` which resolves to `alice.bytescape.social/.well-known/did.json` per the `did:web` spec.

### 10.3 Primary Signup Path

**Decision:** Email/password is the PRIMARY signup path. This puts users in a fresh slate state by default, with import/connect as an explicit opt-in step. Bluesky and Mastodon signup options appear prominently below the email option and automatically import history from whichever service was used.

### 10.4 Post Content Format

**Decision:** Structured JSON with facets/mentions/hashtags. Maximum flexibility for rendering, filtering, and future features. The content field stores content blocks (text runs, media embeds, link cards, polls) as structured data, not pre-rendered HTML. Rendering happens on read.

This aligns with AT Protocol's approach (Bluesky facets) and the existing v29 rich text pipeline.
