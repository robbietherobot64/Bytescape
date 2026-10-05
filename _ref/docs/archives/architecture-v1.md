# Bytescape Architecture

## Overview

Bytescape is a federated social network where imported digital history becomes part of your living presence on the web. A Rust/axum server powers a React SPA frontend with ActivityPub federation, Bluesky/Mastodon/Lemmy integration, and a Matrix-compatible chat system.

## System Map

```
┌─────────────────────────────────────────────────────────────────────┐
│                      bytescape-frontend (React/Vite)                │
│  Port 1420                                                         │
│  ┌─────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌─────────┐   │
│  │ Login   │ │ Feed     │ │ Profile  │ │ Events   │ │ Chat    │   │
│  │ Flow    │ │ (3-col)  │ │ (Widget  │ │ (3-col)  │ │ (Matrix │   │
│  │         │ │          │ │  Grid)   │ │          │ │  SDK)   │   │
│  └─────────┘ └──────────┘ └──────────┘ └──────────┘ └─────────┘   │
│         │              │              │              │              │
│         └──────────────┴──────────────┴──────────────┘              │
│                            │ HTTP (port 8080)                       │
└────────────────────────────┼────────────────────────────────────────┘
                             │
┌────────────────────────────┼──────────────────────────────────────┐
│                 bytescape-server (Rust/Axum)                     │
│  Port 8080                                                      │
│  ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐           │
│  │ Auth     │ │ Profile  │ │ Feed     │ │ Accounts │           │
│  │ JWT +    │ │ CRUD +   │ │ Aggreg.  │ │ BS/MA/   │           │
│  │ Argon2   │ │ Follow   │ │ + Cross  │ │ Lemmy    │           │
│  └──────────┘ └──────────┘ └──────────┘ └──────────┘           │
│  ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐           │
│  │ Events   │ │ RSS      │ │ Import   │ │ Chat     │           │
│  │ + RSVP   │ │ Sync     │ │ Google   │ │ BS DMs   │           │
│  └──────────┘ └──────────┘ └──────────┘ └──────────┘           │
│  ┌──────────┐ ┌──────────────────────────────────────┐          │
│  │ Matrix   │ │ ActivityPub Federation                │          │
│  │ Mini-CS  │ │ Inbox/Outbox/Signatures/WebFinger     │          │
│  └──────────┘ └──────────────────────────────────────┘          │
│                            │                                     │
│                            ▼                                     │
│                    ┌──────────────┐                              │
│                    │  PostgreSQL  │                              │
│                    │  20+ tables  │                              │
│                    └──────────────┘                              │
└─────────────────────────────────────────────────────────────────┘
                             │
              ┌──────────────┼──────────────────┐
              ▼              ▼                  ▼
        Bluesky AT      Mastodon/          ActivityPub
        Protocol        Lemmy REST         Federation
        (XRPC/OAuth)    (OAuth/API)        (HTTP Sig)
```

## Stack

| Layer | Technology | Purpose |
|-------|-----------|---------|
| **Backend** | Rust (axum 0.8, tokio, sqlx) | HTTP API, federation, integrations |
| **Database** | PostgreSQL 16 | 20 tables, JSONB for flexible fields |
| **Frontend** | React 19 + Vite 7 + TypeScript | SPA with tab-based navigation |
| **Auth** | JWT (30-day), Argon2id, Ed25519 | Local + OAuth federated auth |
| **Integrations** | Bluesky AT Protocol (XRPC), Mastodon/Lemmy REST, ActivityPub (HTTP Sig + Ed25519) | OAuth + credential-based linking |
| **Storage** | S3/MinIO or local filesystem | Avatars, headers, media uploads |
| **Chat** | Custom Matrix C-S API + `matrix-js-sdk` | In-app DMs via Bluesky/Mini-Matrix |

## Directory Structure

```
bytescape-server/                    # Backend (Rust)
├── src/
│   ├── main.rs                      # Entry: config, DB, router, bg tasks
│   ├── config.rs                    # AppConfig + env vars (16 vars)
│   ├── auth.rs                      # JWT + Argon2 password hashing
│   ├── error.rs                     # AppError enum (7 variants → JSON)
│   ├── identity.rs                  # did:web DID Document generation
│   ├── api/                         # HTTP route handlers (15 modules)
│   │   ├── auth.rs                  # signup, login, google, delete account
│   │   ├── profile.rs              # profile CRUD, follow/unfollow, wall, relationships
│   │   ├── feed.rs                  # aggregated feed, cross-platform reactions, comments
│   │   ├── accounts.rs             # linked account management
│   │   ├── subscriptions.rs        # interest subscriptions CRUD
│   │   ├── oauth.rs                # Bluesky/Mastodon OAuth flows
│   │   ├── events.rs              # event CRUD, discover, RSVP, comments
│   │   ├── event_sources.rs        # hardcoded event platform sources
│   │   ├── interest_sources.rs     # 55 interests → platform source mappings
│   │   ├── posts.rs               # composer, cross-posting, media upload
│   │   ├── rss.rs                 # RSS subscriptions + feed display
│   │   ├── rss_sync.rs            # 5-min background RSS polling
│   │   ├── import.rs              # Google Takeout ZIP import
│   │   ├── bluesky_chat.rs        # Bluesky DM integration + bg sync
│   │   └── matrix.rs              # Mini-Matrix C-S API
│   ├── db/                         # Database layer (19 files)
│   │   ├── mod.rs                  # Pool type, migration runner
│   │   ├── users.rs, actors.rs, posts.rs, follows.rs, followers.rs
│   │   ├── accounts.rs, subscriptions.rs, delivery.rs, wall.rs
│   │   ├── reactions.rs, events.rs, event_rsvps.rs, event_comments.rs
│   │   ├── media.rs, imports.rs, rss.rs, matrix.rs, chat.rs, chat_profiles.rs
│   ├── activitypub/                # ActivityPub federation
│   │   ├── actor.rs, inbox.rs, outbox.rs, activities.rs
│   │   ├── types.rs, signatures.rs, webfinger.rs, ed25519.rs
│   │   └── follow_collections.rs
│   └── oauth/                      # External OAuth clients
│       ├── bluesky.rs              # DPoP + Bearer auth, XRPC calls
│       ├── mastodon.rs             # OAuth + Bearer, REST API calls
│       ├── lemmy.rs                # JWT auth, Lemmy API
│       ├── mobilizon.rs            # (stub)
│       └── nodeinfo.rs             # Fediverse platform detection
├── migrations/                     # SQL migration files
└── Cargo.toml

bytescape-frontend/                  # Frontend (React/Vite)
├── src/
│   ├── main.tsx                     # Entry, global error handler
│   ├── App.tsx                      # Root: phase/tab state machine, event bus
│   ├── styles.css                   # 3536-line single CSS file
│   ├── components/
│   │   ├── TabBar.tsx              # Tab navigation + hamburger menu
│   │   ├── FeedLayout.tsx          # 3-column feed orchestrator
│   │   ├── FeedColumn.tsx          # Center feed: posts/interestpicker
│   │   ├── CategorySidebar.tsx     # Left: search + categorized items
│   │   ├── SocialPanel.tsx         # Right: friends + inline chat
│   │   ├── PostCard.tsx            # Post card: reactions, embeds, lightbox, comments
│   │   ├── ComposerModal.tsx       # Post composer modal
│   │   ├── EventsLayout.tsx        # 3-column events orchestrator
│   │   ├── EventsSidebar.tsx       # Event filters
│   │   ├── EventsColumn.tsx        # Event cards + create form
│   │   ├── EventsRightPanel.tsx    # RSVP list
│   │   ├── OAuthCallback.tsx       # OAuth redirect handler
│   │   ├── TerminalBoot.tsx        # Terminal boot animation
│   │   ├── TerminalMenu.tsx        # Keyboard-navigable menu
│   │   └── profile/               # Profile widget system (14 files)
│   │       ├── ProfileGrid.tsx     # react-grid-layout wrapper
│   │       ├── ProfileToolbar.tsx  # Edit/preview/save controls
│   │       ├── WidgetThemeEditor.tsx
│   │       ├── ProfileLayout.tsx, ProfileHeader.tsx, ProfileTabs.tsx
│   │       ├── ProfileDetails.tsx, ProfileEditForm.tsx
│   │       ├── ProfileWall.tsx, ProfilePosts.tsx
│   │       ├── ProfileSidebarLeft.tsx, ProfileSidebarRight.tsx
│   │       ├── widgetTypes.ts
│   │       └── widgets/            # 12 widget components
│   ├── screens/
│   │   ├── LoginFlow.tsx           # 12-phase login wizard
│   │   ├── LoginScreen.tsx         # Legacy login
│   │   ├── AccountSetup.tsx        # Initial profile setup
│   │   ├── FeedScreen.tsx          # Feed wrapper
│   │   ├── ProfileScreen.tsx       # Profile + widget layout
│   │   ├── AccountsScreen.tsx      # Linked accounts + RSS + import
│   │   ├── ChatScreen.tsx          # Full-screen chat
│   │   ├── EventsScreen.tsx        # Standalone events
│   │   └── Placeholder.tsx         # Future tab placeholder
│   └── utils/
│       ├── api.ts                  # Core client, auth, all API objects
│       ├── apiChat.ts              # Chat-specific API
│       ├── matrix.ts               # Matrix SDK client
│       ├── interests.ts            # 10 categories, 50+ interests
│       └── crypto.ts               # Ed25519 key generation
└── package.json

sprints/                             # 71 planning/retro documents
├── 00-framing.md → 31-*.md
├── context-summary.md
├── user-feedback.md
└── 05-sprint-protocol.md
```

## Key Architecture Decisions

### No Global State Library
Frontend manages all state via React `useState`/`useEffect` + `localStorage` + custom DOM events. No Redux/Zustand. Thoughtful context in future, but hasn't been necessary yet.

### Tab-Based Navigation (No React Router)
The app uses a phase/tab state machine in App.tsx. No URL routing. OAuth callbacks use `?provider=X&success=true` params detected by `useEffect`. Tab names: Feed (always open), Forums, Exchange, Events, Accounts, Profile, Chat.

### Custom Event Bus
Cross-component communication uses `window.dispatchEvent` with custom events: `bytescape:viewProfile`, `bytescape:accountLinked`, `bytescape:refreshFeed`, `bytescape:openInterests`.

### Widget Grid Profile
Profile uses `react-grid-layout` (20 columns, 10px row height) with `compactType: null` + `preventCollision: true` — widgets stay exactly where placed. 13 widget types. Editable in Edit mode with per-widget theme editor (colors, fonts, padding, shadow, border radius).

### Three Profile Themes
1. **Terminal** (default) — black/green monospace
2. **1999 GeoCities** — starfield, Comic Sans, hot pink
3. **XP Aero** — white/blue gradient, Segoe UI

### ActivityPub Federation
Inbox receives Follow, Create(Note/Article/Event), Like, Announce, Undo(Follow), Delete. Outbox returns paginated OrderedCollection. HTTP Signatures for inbound verification (Ed25519 + PEM). Outbound delivery queue with backoff retry (5 max).

### Bluesky OAuth with DPoP
Uses OAuth 2.0 with DPoP (Demonstration of Proof-of-Possession). Ed25519 keypair generated client-side, DPoP proof JWT signed with private key. Falls back to app passwords (Bearer token) via `com.atproto.server.createSession`.

### Mastodon/Lemmy via OAuth/REST
Mastodon: OAuth app registration → authorize → code exchange → Bearer token for REST API calls. Lemmy: JWT via `POST /api/v3/user/login`. Platform detection via `.well-known/nodeinfo` (detects Mastodon, Pixelfed, Lemmy, PeerTube, PieFed).

### Single CSS File
3536 lines, all styles in one file. No CSS modules, CSS-in-JS, or preprocessors. Theme system via CSS variables and class overrides.

## Database Schema (20 tables)

| Table | Purpose | Key Relationships |
|-------|---------|-------------------|
| `users` | Local accounts (21 profile fields) | PK for most tables |
| `ap_actors` | ActivityPub actor identities | FK → users |
| `posts` | Local + imported posts | FK → users, import_sessions |
| `follows` | Outgoing follows (local + remote) | FK → users |
| `followers` | Incoming AP followers | FK → users |
| `linked_accounts` | Bluesky/Mastodon/Lemmy bindings | FK → users |
| `subscriptions` | Interest/feed subscriptions | FK → users |
| `wall_posts` | Profile guestbook | FK → users (owner + author) |
| `reactions` | Emoji reactions on posts/events | FK → users |
| `events` | Calendar events | FK → users (received_by) |
| `event_rsvps` | Event RSVPs | FK → users, events |
| `event_comments` | Event comments | FK → users, events |
| `delivery_queue` | Outbound AP delivery | FK → users |
| `media` | Media attachment metadata | FK → posts, users |
| `import_sessions` | Data import tracking | FK → users |
| `rss_feed_items` | Cached RSS items | FK → users, subscriptions |
| `matrix_events` | Matrix protocol events | — |
| `matrix_room_members` | Matrix room membership | — |
| `chat_messages` | Bluesky chat cache | — |
| `chat_profiles` | Chat participant profiles | — |

## Environment Variables (16 total)

| Required | Variable | Default | Purpose |
|----------|----------|---------|---------|
| ✓ | `DATABASE_URL` | — | Postgres connection string |
| ✓ | `JWT_SECRET` | — | JWT signing secret |
| | `DOMAIN` | `bytescape.social` | Server domain |
| | `RUST_LOG` | `info` | Log level |
| | `S3_ENDPOINT` | `http://localhost:9000` | S3/MinIO endpoint |
| | `S3_ACCESS_KEY` | `minioadmin` | S3 access key |
| | `S3_SECRET_KEY` | `minioadmin` | S3 secret key |
| | `S3_BUCKET` | `bytescape-media` | S3 bucket (empty = local files) |
| | `S3_PUBLIC_BASE_URL` | `""` | Public S3 URL prefix |
| | `GOOGLE_CLIENT_ID` | `""` | Google OAuth client ID |
| | `GOOGLE_CLIENT_SECRET` | `""` | Google OAuth secret |
| | `BLUESKY_CLIENT_ID` | `http://localhost:8080/...` | AT Protocol OAuth client ID |
| | `BLUESKY_REDIRECT_URI` | `http://localhost:8080/...` | Bluesky OAuth redirect |
| | `MASTODON_REDIRECT_URI` | `http://localhost:8080/...` | Mastodon OAuth redirect |
| | `FRONTEND_URL` | `http://localhost:5173` | Frontend URL for callbacks |

## API Routes Summary (70+ endpoints)

### Auth (4)
`POST /api/auth/signup`, `/login`, `/google` · `DELETE /api/account`

### Profile (12)
`GET/PUT /api/profile/me` · `GET /api/profile/{username}` · `GET /api/profile/{username}/feed` · `GET /api/profile/relationships` · `POST /api/profile/{username}/{follow,unfollow}` · `GET/POST /api/profile/{username}/wall` · `GET /api/profile/{username}/{following,friends}` · `POST /api/profile/me/{avatar,header}`

### Feed (8)
`GET /api/feed`, `/api/feed/{bluesky,mastodon,hashtag,search,interests,combined}` · `GET /api/discover` · `GET /api/feed/comments` · `POST /api/feed/reaction`

### Accounts (6)
`GET /api/accounts` · `POST /api/accounts/link` · `POST /api/accounts/refresh-follows` · `DELETE /api/accounts/{id}` · `GET /api/accounts/stats` · `GET /api/friends`

### Subscriptions (5)
`GET/POST /api/subscriptions` · `POST /api/subscriptions/bootstrap` · `PATCH /api/subscriptions/{id}` · `DELETE /api/subscriptions/{id}`

### Events (12)
`GET/POST /api/events` · `POST /api/events/upload-image` · `GET /api/events/discover` · `GET /api/events/my-rsvps` · `POST/DELETE /api/events/{id}/rsvp` · `POST/DELETE /api/events/{id}/reaction` · `GET/POST/DELETE /api/events/{id}/comments/{?id}`

### Posts (3)
`POST /api/posts/create` · `POST /api/media/upload` · `DELETE /api/posts/{id}`

### RSS (4)
`GET/POST/DELETE /api/rss/subscriptions` · `GET /api/rss/feed`

### Import (1)
`POST /api/import/google`

### Chat (6)
`GET/POST /api/chat/conversations` · `GET/POST /api/chat/conversations/{id}/messages` · `POST /api/chat/sync`

### Matrix (6)
`GET /.well-known/matrix/client` · `POST /_matrix/{v}/login` · `GET /_matrix/{v}/account/whoami` · `POST /_matrix/{v}/createRoom` · `POST /_matrix/{v}/rooms/{id}/{join,invite}` · `GET /_matrix/{v}/rooms/{id}/messages` · `PUT /_matrix/{v}/rooms/{id}/send/{type}/{txn}` · `GET /_matrix/{v}/sync`

### OAuth (7)
`GET /api/auth/{bluesky,mastodon,fediverse}/authorize` · `GET /api/auth/{bluesky,mastodon}/callback` · `GET /api/oauth/{bluesky,mastodon}/check` · `GET /oauth/client-metadata.json`

### Identity (2)
`GET /api/identity/did` · `GET/POST /api/identity/also-known-as` (TODO)

### ActivityPub (6)
`GET /@{username}` · `POST /@{username}/inbox` · `GET /@{username}/outbox` · `GET /@{username}/{followers,following}` · `GET /.well-known/webfinger`

### Vault (2, stubs)
`GET /api/vault` · `GET /api/vault/media/{id}`

## Kanban Board — Completed Features (29 cards)

All completed sprints are tracked on the **Bytescape** kanban board in the `Done` column. Run `kanban .kanban/data.json` to view.

### Feature Groups on Board

| # | Feature | Sprints |
|---|---------|---------|
| 1 | Server Foundation | 01-02 |
| 2 | Auth & Signup | 03 |
| 3 | Frontend Foundation + Login | 04-05 |
| 4 | Feed Layout + Sidebar + Content | 06-08 |
| 5 | Interest System | 09 |
| 6 | Bluesky Account Linking | 10 |
| 7 | Fediverse Account Linking | 11 |
| 8 | Fediverse Login Fixes | 12-13 |
| 9 | Feedback Fixes | 14 |
| 10 | User Profiles (Backend + Frontend) | 15 |
| 11 | Events Backend | 16a |
| 12 | Profile Rebuild (Frontend) | 16b |
| 13 | Profile Linked-Data Aggregation | 17a |
| 14 | Modular Profile Widget Grid | 18 |
| 15 | Event RSVP + Widget Coords | 19 |
| 16 | Event Display + Interactions | 20 |
| 17 | Bluesky Like (Backend) | 21a |
| 18 | Mini-Matrix Backend | 21a |
| 19 | Chat UI + Bluesky Profile Links | 21b |
| 20 | Bluesky Reactions CID + Chat (Backend) | 21c-22a |
| 21 | Bluesky Chat Frontend | 22b |
| 22 | Post Composer (Backend + Frontend) | 22a-b |
| 23 | Emoji Reactions | XX |
| 24 | Chat Realtime Backend | 23a |
| 25 | Chat Realtime Frontend | 23b |
| 26 | Chat Stability | 24 |
| 27 | RSS Feeds + Google Takeout Import | 30a-b |
| 28 | Restore Field Visibility | 31 |
| 29 | Hotfixes | — |

## Known Issues

1. **Media gallery** — `GET /api/vault` endpoints are stubs
2. **Mastodon stats** — Existing linked accounts need unlink/re-link to populate
3. **Redirect URL port** — `frontend_url` must match Vite dev server (usually 5173)
4. **Inactive Lemmy communities** — Feed shows posts only for active communities
5. **PieFed** — No API support for app registration; needs token-based approach
6. **Profile wall** — Backend persistence exists, no edit/delete for wall posts
7. **Event descriptions** — Batch description fetch may fail silently; content/content_html NULL for old events
8. **Only Mobilizon events** — No events from Gancio, Mastodon, or other sources
9. **Profile filters** — Source/date filters look functional but don't actually filter
10. **Up/down arrows** — Widget editing has arrow buttons; user requested drag/drop only
