# Bytescape — Backend Architecture

**Date:** 2026-05-28

## Executive Summary

The backend is a Rust/axum HTTP server that serves as the core of Bytescape. It provides a REST API for the frontend SPA, handles ActivityPub federation with other fediverse instances, manages OAuth flows for Bluesky/Mastodon/Lemmy integration, runs background tasks for RSS polling and chat synchronization, and stores all data in PostgreSQL.

## Technology Stack

| Category | Technology | Justification |
|----------|-----------|---------------|
| Language | Rust (edition 2024) | Memory safety, concurrency, performance |
| Web Framework | axum 0.8 | Ergonomic async handlers, tower middleware |
| Database | PostgreSQL 16 via sqlx 0.8 | Type-safe SQL, async, JSONB support |
| Auth | JWT (jsonwebtoken 9) + Argon2id | Stateless auth, secure password hashing |
| Federation | ActivityPub (HTTP Signatures, Ed25519) | W3C standard for decentralized social |
| Object Storage | aws-sdk-s3 1 + Local fallback | S3/MinIO with local filesystem fallback |
| Background Tasks | tokio::spawn | Async background workers |
| HTTP Client | reqwest 0.12 | Async HTTP for external API calls |

## Architecture Pattern

**Layered architecture** with modules organized by domain:
- **Router layer** (`api/`) — HTTP handler functions, request validation, response serialization
- **Service layer** (`oauth/`, `activitypub/`) — Business logic for external integrations
- **Data layer** (`db/`) — Database CRUD operations using sqlx query_as

## Data Architecture

### Database (20 migrations, 20+ tables)

| Table | Purpose | Key Columns |
|-------|---------|-------------|
| `users` | Local accounts | id (UUID PK), username, email, password_hash, public_key, avatar_url, header_url, theme, interests[], widget_layout (JSONB), widget_themes (JSONB) |
| `ap_actors` | ActivityPub actors | id (UUID PK), user_id (FK), username, domain, public_key |
| `posts` | Local + imported posts | id (UUID PK), user_id (FK), content, source, ap_object_id, metadata (JSONB) |
| `follows` | Outgoing follows | user_id (FK), target_actor_url |
| `followers` | Incoming AP followers | user_id (FK), actor_url, inbox_url |
| `linked_accounts` | Bluesky/Mastodon/Lemmy bindings | user_id (FK), platform, account_id, access_token, token_metadata (JSONB) |
| `subscriptions` | Interest/feed subscriptions | user_id (FK), category, value, source |
| `wall_posts` | Profile guestbook | user_id (FK), author_id (FK), content |
| `reactions` | Emoji reactions | user_id (FK), post_id, emoji, metadata (JSONB) |
| `events` | Calendar events | id (UUID PK), ap_object_id, name, content, content_html, start_time, end_time, location (JSONB), picture_url, source |
| `delivery_queue` | Outbound AP delivery | user_id (FK), activity (JSONB), inbox_url, retries, last_error |
| `media` | Media attachments | id (UUID PK), user_id (FK), post_id (FK), url, mime_type |
| `rss_feed_items` | Cached RSS items | user_id (FK), url, title, content, published_at |
| `chat_messages` | Bluesky chat cache | conversation_id, sender, text, created_at |
| `matrix_events` | Matrix protocol events | room_id, event_type, content (JSONB) |
| `forum_communities` | Forum groups | id (UUID PK), name, description, created_by (FK) |
| `forum_topics` | Forum discussion threads | id (UUID PK), community_id (FK), title, content, author_id (FK) |
| `forum_replies` | Forum replies | id (UUID PK), topic_id (FK), content, author_id (FK) |
| `exchange_listings` | Marketplace items | id (UUID PK), title, description, price, category, seller_id (FK) |
| `exchange_messages` | Exchange DMs | listing_id (FK), sender_id (FK), content |

### Key Relationships
- `users` → `ap_actors` (1:1)
- `users` → `posts`, `follows`, `followers`, `linked_accounts`, `subscriptions`, `wall_posts`, `reactions`, `events` (1:N)
- `events` → `event_rsvps`, `event_comments` (1:N)
- `posts` → `reactions`, `media` (1:N)
- `users` → `import_sessions` (1:N)

## API Design

**70+ REST endpoints** organized by domain module. All responses are JSON. Authentication via `Authorization: Bearer <JWT>` header. Error responses follow `{"error": "code", "message": "..."}` format.

### Auth (4 endpoints)
- `POST /api/auth/signup` — Create account (username, email, password, public_key)
- `POST /api/auth/login` — Authenticate (email, password) → JWT
- `POST /api/auth/google` — Google OAuth sign-in/sign-up
- `DELETE /api/account` — Delete account (cascading)

### Profile (12 endpoints)
- `GET /api/profile/me` — Own profile with all fields
- `PUT /api/profile/me` — Update profile
- `GET /api/profile/{username}` — Public profile
- `GET /api/profile/{username}/feed` — Profile feed with filters
- `POST /api/profile/{username}/{follow|unfollow}` — Follow management
- `GET|POST /api/profile/{username}/wall` — Guestbook
- `GET /api/profile/{username}/{following|friends}` — Social graph

### Feed (8 endpoints)
- `GET /api/feed` — Aggregated feed from all sources
- `GET /api/feed/{bluesky|mastodon|hashtag|search|interests|combined}`
- `GET /api/discover` — Trending content
- `GET /api/feed/comments` — Comment threads
- `POST /api/feed/reaction` — Emoji reactions

### Accounts (6 endpoints)
- `GET /api/accounts` — List linked accounts
- `POST /api/accounts/link` — Link external account
- `DELETE /api/accounts/{id}` — Unlink
- `GET /api/friends` — Mutual follows

### Subscriptions (5 endpoints)
- `GET|POST /api/subscriptions` — List/Create
- `POST /api/subscriptions/bootstrap` — Create from interest IDs
- `PATCH /api/subscriptions/{id}` — Update status
- `DELETE /api/subscriptions/{id}`

### Events (12 endpoints)
- `GET|POST /api/events` — List/Create
- `GET /api/events/discover` — External discovery
- `GET /api/events/my-rsvps`
- `POST|DELETE /api/events/{id}/rsvp` — RSVP (going/maybe/not_going)
- `POST|DELETE /api/events/{id}/reaction` — Emoji reactions
- `GET|POST|DELETE /api/events/{id}/comments`

### Posts (3 endpoints)
- `POST /api/posts/create` — Create post (with cross-posting)
- `POST /api/media/upload` — Upload media
- `DELETE /api/posts/{id}`

### RSS (4 endpoints)
- `GET|POST /api/rss/subscriptions` — Manage RSS feeds
- `GET /api/rss/feed` — Aggregated RSS items

### Chat (6 endpoints)
- `GET|POST /api/chat/conversations` — List/Create
- `GET|POST /api/chat/conversations/{id}/messages`
- `POST /api/chat/sync` — Trigger Bluesky DM sync

### Matrix (6 endpoints, custom C-S API)
- `GET /.well-known/matrix/client`
- `POST /_matrix/{v}/login` — Login
- `POST /_matrix/{v}/createRoom`
- `POST /_matrix/{v}/rooms/{id}/{join|invite}`
- `GET /_matrix/{v}/rooms/{id}/messages`
- `PUT /_matrix/{v}/rooms/{id}/send/{type}/{txn}`
- `GET /_matrix/{v}/sync`

### OAuth (7 endpoints)
- `GET /api/auth/{bluesky|mastodon|fediverse}/authorize`
- `GET /api/auth/{bluesky|mastodon}/callback`
- `GET /api/oauth/{bluesky|mastodon}/check`
- `GET /oauth/client-metadata.json`

### ActivityPub (6 endpoints)
- `GET /@{username}` — Actor profile (JSON-LD)
- `POST /@{username}/inbox` — Receive activities
- `GET /@{username}/outbox` — Paginated outbox
- `GET /@{username}/{followers|following}`
- `GET /.well-known/webfinger` — Resource discovery

### Vault (3 endpoints)
- `GET /api/vault` — List media
- `POST /api/vault/upload` — Upload
- `DELETE /api/vault/{id}`

### Forums (5 endpoints)
- `GET /api/forums/communities` — List communities
- `POST /api/forums/communities/{slug}/topics` — Create topic
- `GET /api/forums/communities/{slug}/topics`
- `POST /api/forums/topics/{id}/reply`
- `GET /api/forums/topics/{id}`

### Exchange (8 endpoints)
- `GET|POST /api/exchange/listings`
- `GET|PUT|DELETE /api/exchange/listings/{id}`
- `POST /api/exchange/listings/{id}/message`
- `GET /api/exchange/listings/{id}/messages`
- `POST /api/exchange/listings/{id}/accept`

## Background Jobs

| Task | Schedule | Description |
|------|----------|-------------|
| `rss_sync::start_background_polling` | Every 5 minutes | Fetches RSS feeds for all subscriptions |
| `bluesky_chat::start_background_sync` | Continuous loop | Polls Bluesky chat API for new messages |
| `delivery::start_delivery_worker` | Event-driven | Processes outbound ActivityPub delivery queue with backoff |
| `bootstrap_event_follows` | On startup | Queues Follow activities for known event sources |

## Environment Configuration (16 variables)

| Variable | Required | Dev Default | Prod Value |
|----------|----------|-------------|------------|
| `DATABASE_URL` | Yes | — | `postgres://...` |
| `JWT_SECRET` | Yes | — | Random 64-char |
| `DOMAIN` | No | `bytescape.social` | `bytescape.social` |
| `S3_ENDPOINT` | No | `http://localhost:9000` | S3 endpoint |
| `FRONTEND_URL` | No | `http://127.0.0.1:1420` | `https://bytescape.social` |
| `BLUESKY_CLIENT_ID` | No | `http://127.0.0.1:8080/...` | `https://bytescape.social/...` |
| `BLUESKY_REDIRECT_URI` | No | `http://127.0.0.1:8080/...` | `https://bytescape.social/...` |
| `MASTODON_REDIRECT_URI` | No | `http://127.0.0.1:8080/...` | `https://bytescape.social/...` |

## External Integrations

| Platform | Auth Method | API Used |
|----------|------------|----------|
| Bluesky | App password (Bearer) + OAuth (DPoP) | `com.atproto.*` XRPC |
| Mastodon | OAuth 2.0 (Bearer token) | REST API v1/v2 |
| Lemmy | JWT credential login | REST API v3 |
| Mobilizon | None (public GraphQL) | `searchEvents`, `event(uuid:)` |
| Gancio | None (public REST) | Event endpoints |
| Google | OAuth 2.0 | tokeninfo endpoint |
| Fediverse | Platform detection via `/.well-known/nodeinfo` | — |

## Testing Strategy

- 14 server tests (core routes)
- No separate test database setup
- CLI-based testing via `cargo test`
