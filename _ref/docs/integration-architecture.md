# Bytescape — Integration Architecture

**Date:** 2026-05-28

## Overview

Bytescape has two primary parts (backend server and frontend SPA) plus 4 external platform integrations. This document maps how they communicate.

## Part Integration: Backend ↔ Frontend

### REST API (HTTP/1.1, JSON)

```
Frontend (React SPA) ──HTTP──> Backend (axum :8080)
     │                            │
     │  POST /api/auth/login      │  JWT issued
     │  GET  /api/profile/me      │  Profile data
     │  GET  /api/feed            │  Aggregated posts
     │  POST /api/posts/create    │  Cross-post to platforms
     └────────────────────────────┘
```

- **Protocol:** Plain HTTP (REST)
- **Serialization:** JSON
- **Auth:** JWT Bearer tokens in `Authorization` header
- **Port:** 8080 (backend), 1420 (frontend Vite dev server)
- **CORS:** Permissive in development (`CorsLayer::permissive()`)

### OAuth Callback Flow

```
User ──> Bluesky/Mastodon ──> Backend callback ──> Frontend (URL redirect)
                                                      │
                                                      ▼
                                              OAuthCallback.tsx detects
                                              ?provider=X&success=true/false
```

- Backend redirects to frontend URL with query params after OAuth completes
- Frontend reads params via `useEffect` + `URLSearchParams`
- Notification shown via state, tab auto-switched to Accounts

### Event Bus (Frontend-only)

Custom `window.dispatchEvent` events used for cross-component communication:

| Event | Purpose | Payload |
|-------|---------|---------|
| `bytescape:viewProfile` | Navigate to user's profile | `{ handle, source }` |
| `bytescape:accountLinked` | Refresh linked accounts list | — |
| `bytescape:refreshFeed` | Reload feed after action | — |
| `bytescape:openInterests` | Open interest picker in feed | — |
| `bytescape:viewOwnProfile` | Reset to own profile | — |

## External Platform Integrations

### Bluesky

```
┌───────────┐      XRPC API       ┌──────────┐
│  Bluesky  │ ◄───────────────── │  Backend │
│  PDS/BSky │      com.atproto.*  │          │
│           │ ──────────────────► │          │
│           │   DPoP OAuth 2.0    │          │
└───────────┘                     └──────────┘
```

- **Auth:** App password (Bearer token) via `com.atproto.server.createSession`; OAuth with DPoP for login flow
- **Endpoints used:** `getTimeline`, `getAuthorFeed`, `getPostThread`, `searchPosts`, `getLikes`, `like`, `repost`, `reply`, `createRecord`, `chat.bsky.conversation.*`
- **Chat:** Background sync via tokio task, polls `listMessages` periodically
- **Rate limiting:** ~3000 req/hr per app password (Bluesky PDS limit)

### Mastodon / Lemmy

```
┌────────────┐    OAuth 2.0 / REST    ┌──────────┐
│  Mastodon  │ ◄──────────────────── │  Backend │
│  Instance  │    /api/v1/timelines   │          │
│            │    /api/v2/search      │          │
│            │    /api/v1/statuses    │          │
│  Lemmy     │    /api/v3/post/like   │          │
│            │    /api/v3/user/login  │          │
└────────────┘                        └──────────┘
```

- **Mastodon Auth:** App registration → OAuth authorize → code exchange → Bearer
- **Lemmy Auth:** JWT via `POST /api/v3/user/login`
- **Platform detection:** `/.well-known/nodeinfo` → detects Mastodon, Pixelfed, Lemmy, PeerTube, PieFed

### ActivityPub (Federation)

```
┌──────────────┐  HTTP Signatures   ┌──────────┐
│  Fediverse   │ ◄──────────────── │  Backend │
│  Instance    │  inbox/outbox      │          │
│  (remote)    │  WebFinger         │          │
│              │  Actor documents   │          │
└──────────────┘                    └──────────┘
```

- **Inbound:** Accepts Follow, Create(Note/Article/Event), Like, Announce, Undo(Follow), Delete
- **Outbound:** Delivery queue with exponential backoff (max 5 retries)
- **Signatures:** Ed25519 + PEM; HTTP Signature normalization per draft-cavage-http-signatures
- **Actor ID:** `https://bytescape.social/@username`
- **WebFinger:** `/.well-known/webfinger?resource=acct:username@bytescape.social`

### Google

```
User ──> Google OAuth ──> Backend ──> tokeninfo endpoint (verify)
             │                            │
             └────────────────────────────┘
                 ID token verification
```

- **Auth:** OAuth 2.0 ID token, verified against Google's `tokeninfo` endpoint
- **New user flow:** Server generates Ed25519 keypair, creates account, returns JWT

### RSS

```
┌──────────┐  HTTP GET    ┌──────────┐
│ RSS Feed  │ ◄────────── │  Backend │
│ (XML)     │             │  5-min   │
│           │             │  polling │
└──────────┘              └──────────┘
```

- Background task polls all subscribed RSS feeds every 5 minutes
- Items cached in `rss_feed_items` table
- Feed aggregated via `GET /api/rss/feed`

### S3/MinIO (Media Storage)

```
Frontend ──> POST /api/media/upload ──> Backend ──> S3/MinIO
                                                       │
                                                       ▼
                                               ./uploads/ (local fallback)
```

- Primary: S3-compatible storage via `aws-sdk-s3`
- Fallback: Local filesystem (`./uploads/avatars/`, `./uploads/headers/`)

## Chat Systems

### Bluesky DMs

```
Backend ──> chat.bsky.conversation.listMessages ──> Bluesky
                  ↓
           chat_messages table
                  ↓
     GET /api/chat/conversations/{id}/messages
```

### Mini-Matrix C-S API

```
Frontend ──> matrix-js-sdk ──> Backend (/_matrix/*) ──> matrix_events table
```

Custom lightweight Matrix-compatible server implemented in `api/matrix.rs`:

- `POST /_matrix/{v}/login` — Login (returns user_id + access_token)
- `POST /_matrix/{v}/createRoom` — Create room
- `POST /_matrix/{v}/rooms/{id}/join` — Join by invite token
- `POST /_matrix/{v}/rooms/{id}/invite` — Generate invite token
- `GET /_matrix/{v}/rooms/{id}/messages` — Room messages
- `PUT /_matrix/{v}/rooms/{id}/send/{eventType}/{txnId}` — Send message
- `GET /_matrix/{v}/sync` — Sync state (room list + messages)
- `GET /.well-known/matrix/client` — Homeserver discovery
