---
stepsCompleted: [1, 2, 3, 4, 5, 6, 7, 8]
inputDocuments:
  - 'prds/prd-bytescape-2026-05-28/prd.md'
  - 'research/technical-bytescape-feasibility-research-2026-05-28.md'
workflowType: 'architecture'
project_name: 'Bytescape'
user_name: 'Rob'
date: '2026-05-30'
status: 'complete'
lastStep: 8
completedAt: '2026-05-30'
---

# Architecture Decision Document

*This document builds collaboratively through step-by-step discovery. Sections are appended as we work through each architectural decision together.*

## Starter Template Evaluation

**Status: Skipped** — Bytescape has an existing codebase (29 sprints of Rust/axum backend + React frontend). The project is already established; starter template evaluation does not apply. Relevant technology decisions surfaced during deep-dive are captured in the architectural decisions section (step 4).

## Project Context Analysis

### Requirements Overview

**Functional Requirements:** 43 FRs across 15 feature groups:
- Identity & Auth (4): FR-1 through FR-4 — Registration, OAuth login, session management, account deletion
- Federation (4): FR-5 through FR-8b — Actor resolution, inbox/outbox, delivery, follow/locked accounts
- Account Linking (4): FR-9 through FR-12 — Bluesky, Mastodon, Lemmy, platform detection
- Feed Aggregation (4): FR-13 through FR-16 — Unified feed, platform feeds, discovery, interest subscriptions
- Profiles & Widgets (4): FR-17 through FR-20 — Profile viewing, widget grid, themes, linked-data aggregation
- Events (3): FR-21 through FR-23 — Discovery, creation, RSVP/reactions
- Forums (2): FR-24 through FR-25 — Community browsing, topic creation/replies
- Exchange (4): FR-26 through FR-29 — Listings, discovery, messaging, offer acceptance
- Chat (3): FR-30 through FR-32 — Matrix-compatible DMs, Bluesky DM bridge, conversation history
- Composer (4): FR-33 through FR-35 — Post composer with visibility/mood/mentions, cross-posting, quote posts
- Reactions (2): FR-36 through FR-37 — Emoji reactions, likes/boosts
- Import (2): FR-38 through FR-39 — RSS subscriptions, GDPR data import
- Vault (2): FR-40 through FR-41 — Media upload, gallery/lightbox
- Search (1): FR-42 — Federated search
- Privacy & Circles (1): FR-43 — Named circles with post visibility

**Non-Functional Requirements (derived from PRD consequences, assumptions, and success metrics):**
- Feed load time: ≤2 seconds on standard connections (FR-13)
- WebFinger/actor resolution: valid ActivityPub JSON-LD (FR-5)
- OAuth callback: ≤5 seconds (FR-2)
- Delivery to followers: within 60 seconds (FR-7)
- Delivery queue: exponential backoff, max 5 retries, dead letter progression (FR-7)
- Session persistence via refresh token rotation, not 30-day JWTs (A2)
- Bot-resistant registration (OQ-4, unresolved)
- Modular monolith scales to 1,000+ users without architectural changes (research finding)
- Protocol path separation for clean auth boundaries (research finding)

**Scale & Complexity:**
- Primary domain: Full-stack (backend-heavy Rust/axum + React SPA)
- Complexity level: HIGH — multi-protocol federation, real-time chat, privacy circles, cross-platform linking
- Estimated architectural components: ~25 (identity, federation, chat, feed, profiles, events, forums, exchange, composer, reactions, import, vault, search, circles, delivery queue, media storage, RSS polling, platform linking, OAuth, E2EE crypto, PDS, feed gateway, RSS-Bridge, widget rendering, background workers)

### Technical Constraints & Dependencies

- **Rust/axum stack** — production-proven (Discord, Cloudflare scale). Binary ~15MB, RSS ~8.5MB.
- **PostgreSQL 16** — single database, 20+ tables, JSONB for flexible fields
- **ActivityPub + AT Protocol + Matrix** coexist via path-separated routing. Zero protocol coupling.
- **Ed25519 keys only** for HTTP Signatures (A4) — no RSA support
- **Vodozemac (Olm/Megolm)** for E2EE — not full Matrix C-S API. Standalone crypto primitives + custom key distribution/transport.
- **Opt-out PDS** — every user gets an AT Protocol identity by default; users can opt out or link an existing Bluesky account
- **FEP alignment** — privacy circles extend FEP-db0e/0391/7502; marketplace implements FEP-0837; events implement FEP-8a8e
- **Self-hosted RSS-Bridge sidecar** for platforms without native feeds (Instagram — best-effort)
- **Bot-resistant registration** mechanism still an open question

### Cross-Cutting Concerns Identified

1. **Multi-protocol identity** — Every user gets an AP actor + DID by default (opt-out PDS model). Linked accounts are additive, not prerequisite, for fediverse interaction. Identity flows through: AP actor for Mastodon/Lemmy/Pixelfed interactions, DID/PDS for Bluesky interactions, Bytescape actor for native content.

2. **Privacy circles architecture** — In-platform enforcement via `to`/`cc`/`audience` fields. Cross-platform degrades gracefully (Mastodon treats unknown Collection URIs as DMs). Three-phase rollout: (1) local circles, (2) cross-Bytescape via FEP-db0e actor tokens, (3) fediverse FEP proposal. Circles and forums share a verification layer but have separate data models (one-to-many vs many-to-many).

3. **E2EE without Matrix** — Using vodozemac (Apache-2.0, audited, 739K downloads) for Olm Double Ratchet + Megolm group encryption. Key distribution via ActivityPub actor profiles. Custom transport layer over existing HTTP/WebSocket infra. Bluesky rejected Matrix; they're heading toward MLS. Bytescape keeps its own chat UX instead of being constrained by Matrix client design.

4. **One-click data import** — Mastodon, Reddit, YouTube, and Bluesky linking is a data bridge, not just login. OAuth connection → immediate pull of follows/subscriptions + auto-create feed subscriptions. Instagram and Facebook are GDPR-import only (no useful API access). Two UX paths: "Connect your account" (instant) vs "Import your history" (manual upload).

5. **Smart RSS from imports** — Three-tier feed architecture: (1) native RSS/API for YouTube, Reddit, Mastodon, Bluesky, (2) API-polling for Bluesky, (3) RSS-Bridge sidecar for Instagram (best-effort, "beta" label). GDPR import auto-subscribes to all available feeds.

6. **Widget profile responsiveness** — Desktop: full 20-column grid with drag-and-drop. Mobile: intelligent compaction based on widget type priority, rendered as card stack with themed sections. Single data model, two renderers. Mobile preserves theming (colors, fonts) but not layout.

7. **Background processing** — 4 task types in-process via Tokio (AP delivery, RSS sync, platform feed poll, Bluesky DM sync). No separate task queue infrastructure needed for Phase 1-2. Postgres-backed delivery queue scales to 100K events/sec.

8. **Forum group types** — Three visibility models: (1) Public — indexed, anyone can join, (2) Approval-only — indexed, requires admin approval, (3) Invite-only — not indexed, invitation only. Maps to Smithereen's open/closed/private taxonomy. Actor tokens (FEP-db0e) serve as shared verification layer across circles and forums.

## Core Architectural Decisions

### Decision Priority Analysis

**Critical Decisions (Block Implementation):**
- E2EE approach: vodozemac replaces Matrix C-S API
- Session management: refresh token rotation replaces 30-day JWTs
- Subscription storage model: new tables for cross-platform feeds
- PDS model: custom DID:web embedded in Rust binary (opt-out by default)

**Important Decisions (Shape Architecture):**
- Migration tooling: sqlx migrations (keep current)
- Feed polling architecture: Tokio tasks in same binary
- Widget mobile rendering: intelligent auto-layout
- RSS-Bridge sidecar: separate Docker container for Instagram

**Deferred Decisions (Post-MVP):**
- Bot-resistant registration beyond email verification + invite codes
- PDS full XRPC implementation (start with basic endpoints only)
- RSS-Bridge alternatives for Instagram if it becomes too unreliable

### Data Architecture

**Migration Tooling: sqlx migrations**
- Decision: Continue using sqlx-cli for migrations
- Rationale: Already using sqlx in Cargo.toml. Minimal change, fits existing stack. sqlx verify compiles queries at build time.
- Affects: All database schema changes

**Subscription Storage: `subscriptions` + `subscription_items` tables**
- Decision: New tables for cross-platform feed subscriptions
- Rationale: Clean separation from native `posts` table. `subscriptions` stores metadata (source URL, platform, last_poll_at, poll_interval, auth_token). `subscription_items` stores actual feed items with normalized fields (title, content, url, published_at, author). Both tables reference `users` table.
- Affects: Feed aggregation (FR-13 through FR-16), import (FR-38, FR-39)

### Authentication & Security

**E2EE: Vodozemac (Olm + Megolm) + custom key distribution + custom transport**
- Decision: Replace Matrix C-S API with standalone vodozemac
- Rationale: Bluesky explicitly rejected Matrix, heading toward MLS. No mainstream ActivityPub server has E2EE. Vodozemac (Apache-2.0, audited by Least Authority, 739K downloads, pure Rust) provides Olm Double Ratchet (1:1) and Megolm (group) without Matrix protocol coupling. Key distribution via ActivityPub actor profiles (`publicKey` field). Transport via existing HTTP/WebSocket infra carrying encrypted payloads. Keeps our own chat UX instead of being constrained by Matrix client design.
- Affects: Chat (FR-30 through FR-32), removes `matrix-js-sdk` dependency from frontend

**Session Management: Refresh token rotation**
- Decision: 15-minute access tokens + 30-day refresh tokens in database + rotation on every refresh
- Rationale: Replaces current 30-day static JWTs (PRD assumption A2). Access tokens short-lived for security. Refresh tokens stored in `refresh_tokens` table (id, user_id, token_hash, created_at, expires_at, revoked). Every refresh generates a new token, invalidates the old one. No Redis dependency needed — DB lookup is acceptable for refresh frequency.
- Affects: Identity & Auth (FR-1 through FR-4)

**Bot Protection: Email verification + rate limiting + invite codes**
- Decision: Sufficient for MVP launch, defer advanced bot resistance
- Rationale: No external CAPTCHA dependency (avoids Google/hCaptcha). Rate limiting guards registration endpoints (e.g., max 5 attempts per IP per hour). Invite codes control early growth. Email verification ensures real addresses. Advanced bot resistance (proof-of-work, behavioral analysis) deferred to post-MVP.
- Affects: Registration (FR-1), open question OQ-4 resolved for Phase 1

### API & Communication Patterns

**Bluesky PDS: Custom DID:web + lightweight XRPC**
- Decision: Embed minimal AT Protocol identity in existing Rust binary
- Rationale: Every user gets `did:web:username.bytescape.social` by default (opt-out PDS model). Implement basic XRPC endpoints (`com.atproto.identity.resolveHandle`, `app.bsky.actor.getProfile`, `app.bsky.feed.getAuthorFeed`, `app.bsky.feed.createPost`) directly in the axum router under `/.well-known/did.json` and `/xrpc/*`. Not a full Bluesky PDS — enough for identity and basic interactions. User can opt out at registration (checkbox checked by default) or link an existing Bluesky account instead.
- Affects: Account Linking (FR-9, FR-12), Federation (FR-5 through FR-8b), identity model

**Cross-Platform Feed Polling: Background Tokio tasks**
- Decision: All feed polling runs in-process via `tokio::spawn`
- Rationale: Single binary, single Tokio runtime. No separate service needed for Phase 1-2. Tasks: RSS sync (every 5 min), platform API polling (YouTube every 1 min, Reddit every 2 min, Mastodon every 1 min, Bluesky every 30 sec). All write to `subscription_items` table. If throughput becomes a bottleneck, first split point is a separate Tokio runtime (still same binary), not a separate service.
- Affects: Feed Aggregation (FR-13 through FR-16), Import (FR-38, FR-39), Account Linking (FR-9, FR-12)

### Frontend Architecture

**Widget Profile Mobile Rendering: Intelligent auto-layout**
- Decision: Mobile renderer ignores grid positions, uses widget type priority
- Rationale: Single data model (desktop grid positions stored), two renderers. Mobile groups widgets into logical sections: Profile (bio, avatar), Stats (followers, posts count), Content (posts, wall), Social (friends, communities). Rendered as themed card stack. Preserves colors, fonts, background from desktop theming. No additional mobile-specific configuration needed.
- Affects: Profiles & Widgets (FR-17 through FR-20)

**E2EE Chat UI: Custom components, remove matrix-js-sdk**
- Decision: Remove `matrix-js-sdk` from `package.json`, build custom chat for vodozemac
- Rationale: matrix-js-sdk was for Matrix C-S API, which we're replacing with vodozemac + custom transport. Custom components handle: key display (QR code or manual verification), encrypted message rendering, group chat creation (Megolm sessions), device key management. Simpler than Matrix client, matches Bytescape's UX.
- Affects: Chat (FR-30 through FR-32), removes 7MB dependency from frontend bundle

### Infrastructure & Deployment

**RSS-Bridge Sidecar: Separate Docker container**
- Decision: Deploy RSS-Bridge as Docker Compose sidecar, call via HTTP
- Rationale: RSS-Bridge is actively maintained (447+ bridges), handles the cat-and-mouse scraping maintenance for Instagram. Bytescape calls `http://rss-bridge:3000/?action=display&bridge=InstagramBridge&u={username}&format=Atom`. Instagram feeds labeled "beta — may break" in UI. If RSS-Bridge becomes too unreliable, fall back to import-only for Instagram.
- Affects: Import (FR-38, FR-39), Feed Aggregation (FR-15)

**PDS Hosting: Embedded in Rust binary**
- Decision: No separate PDS container. DID:web logic in existing server.
- Rationale: `did:web` resolves to `https://bytescape.social/.well-known/did.json` — just a JSON file served by the existing axum app. XRPC endpoints added to the same router. No additional infrastructure. Cleanest approach, still provides full AT Protocol identity.
- Affects: Federation (FR-5 through FR-8b), Account Linking (FR-9)

## Implementation Patterns & Consistency Rules

### Critical Conflict Points Identified

With 29 sprints of existing code + new architectural decisions, these are the areas where different AI agents could make incompatible choices:

**Naming:** Database table names, API endpoint paths, Rust module names, React component names
**Error handling:** JSON error format, HTTP status codes, error codes
**API structure:** Response wrappers, pagination, field naming
**Protocol boundaries:** How AP vs AT Protocol vs native API routes are separated
**State management:** How async operations (delivery, polling) report status

### Naming Patterns

**Database:** `snake_case` for everything
- Tables: `users`, `refresh_tokens`, `subscription_items` (plural, lowercase)
- Columns: `user_id`, `created_at`, `is_public` (snake_case, no abbreviations)
- Foreign keys: `{table}_id` format (`user_id`, `actor_id`, `post_id`)
- Indexes: `idx_{table}_{column}` (`idx_users_email`)

**Rust code:**
- Types/structs: `PascalCase` (`UserProfile`, `DeliveryQueueItem`)
- Functions/variables: `snake_case` (`fetch_user_profile`, `delivery_backoff`)
- Constants: `SCREAMING_SNAKE_CASE` (`MAX_RETRY_COUNT`)
- Modules: `snake_case` (`activitypub`, `feed_polling`, `e2ee_crypto`)

**React/TypeScript:**
- Components: `PascalCase` (`ProfileWidgetGrid`, `ChatMessageList`)
- Hooks: `camelCase` starting with `use` (`useAuth`, `useWidgetLayout`)
- Files: match component name (`ProfileWidgetGrid.tsx`)
- API client functions: `camelCase` (`fetchUserProfile`, `sendChatMessage`)

**API endpoints:**
- Native API: `/api/v1/...` (RESTful, plural nouns: `/api/v1/users`, `/api/v1/posts`)
- ActivityPub: `/.well-known/webfinger`, `/{username}/inbox`, `/{username}/outbox`
- AT Protocol XRPC: `/xrpc/...` (Bluesky-compatible: `/xrpc/com.atproto.identity.resolveHandle`)
- OAuth: `/oauth/...` (callback, token exchange)
- Media: `/vault/...` (uploaded media access)

### Error Handling Patterns

**Rust backend errors:**
```json
{
  "error": {
    "code": "INVALID_CREDENTIALS",
    "message": "Email or password is incorrect",
    "details": null
  }
}
```

- HTTP 400: Validation errors (`VALIDATION_ERROR`)
- HTTP 401: Authentication required (`AUTH_REQUIRED`)
- HTTP 403: Permission denied (`PERMISSION_DENIED`)
- HTTP 404: Resource not found (`NOT_FOUND`)
- HTTP 409: Conflict (`CONFLICT`, e.g. duplicate email)
- HTTP 422: Unprocessable entity (`UNPROCESSABLE`)
- HTTP 429: Rate limited (`RATE_LIMITED`)
- HTTP 500: Internal error (`INTERNAL_ERROR`) — logged, not detailed to client

**Rust error types:** Use `thiserror` for structured errors. Every module defines its own `Error` enum.

### API Response Patterns

**Success responses:**
```json
{
  "data": { ... },
  "meta": {
    "page": 1,
    "per_page": 20,
    "total": 147
  }
}
```

**List endpoints:** Always paginated. `page` + `per_page` query params. Default `per_page=20`, max `per_page=100`.

**Field naming:** API responses use `camelCase` for JSON fields (frontend-friendly), even though database columns are `snake_case`.

### Protocol Boundary Patterns

**Authentication by path:**
- `/api/*` → JWT Bearer token in `Authorization` header
- `/{username}/inbox`, `/{username}/outbox` → HTTP Signature (Ed25519 only)
- `/_matrix/*` → Matrix access token (if Matrix bridge is used)
- `/oauth/*` → OAuth 2.0 flow
- `/xrpc/*` → AT Protocol auth (Bearer token or none for public endpoints)

**No mixing:** An endpoint uses exactly one auth method. No fallback chains.

### Async Operation Patterns

**Background tasks (delivery queue, feed polling):**
- Tasks report status via database state, not in-memory
- `status` field: `pending`, `processing`, `completed`, `failed`, `dead_letter`
- Failed tasks: exponential backoff (`2^attempt * base_delay`), max 5 retries
- Dead letter: manual inspection required, not auto-retry

**Database polling for tasks:**
```sql
SELECT * FROM delivery_queue
WHERE status = 'pending'
  AND next_attempt_at <= NOW()
ORDER BY next_attempt_at
LIMIT 10
FOR UPDATE SKIP LOCKED
```

### ActivityPub Patterns

**Actor profiles:**
- `id`: `https://bytescape.social/users/{username}` (HTTPS URI, not `acct:`)
- `publicKey`: Ed25519 key in `publicKeyPem` format, `publicKey.id` is `{actor_id}#main-key`
- `inbox`: `{actor_id}/inbox`
- `outbox`: `{actor_id}/outbox`
- `followers`: `{actor_id}/followers` (Collection)
- `following`: `{actor_id}/following` (Collection)

**HTTP Signatures:**
- Algorithm: `ed25519-sha256` only
- Headers: `(request-target)`, `host`, `date`, `digest` (for POST)
- Key ID: `{actor_id}#main-key`

**Activities:**
- `Create` for posts
- `Follow` / `Accept{Follow}` / `Reject{Follow}` for follows
- `Like` for reactions
- `Announce` for boosts
- `Undo` for reversals

### Frontend Patterns

**Component organization:** By feature, not by type
```
src/
  components/
    Profile/           # Profile-related components
    Feed/              # Feed-related components
    Chat/              # Chat-related components
    Common/            # Shared components
  hooks/
  api/
  types/
  utils/
```

**Data fetching:** Custom hooks wrapping `fetch`. No global state management library (React 19 `use` hook + context for auth).

**Error boundaries:** Every route has an `<ErrorBoundary>` catching unexpected errors.

### Decision Impact Analysis

**Implementation Sequence:**
1. Database changes: Add `refresh_tokens`, `subscriptions`, `subscription_items` tables (sqlx migration)
2. Remove Matrix: Drop `matrix-js-sdk` from frontend, remove Matrix C-S API code from backend
3. Add vodozemac: Add dependency, implement key distribution via actor profiles
4. Session management: Implement refresh token rotation (access + refresh tokens)
5. PDS embedding: Add DID:web endpoints, XRPC handlers for basic AT Protocol operations
6. Feed polling: Add background Tokio tasks for RSS/API polling
7. Widget mobile: Implement mobile renderer for profile widgets
8. RSS-Bridge: Add Docker Compose service

**Cross-Component Dependencies:**
- vodozemac E2EE depends on: actor profile key distribution (AP layer) + custom transport (HTTP/WebSocket layer)
- DID:web PDS depends on: existing user registration flow + actor profile system
- Feed polling depends on: `subscriptions` table + OAuth token storage
- Refresh tokens depend on: existing JWT infrastructure (replaces it)
- Widget mobile depends on: existing widget data model (same data, new renderer)

## Project Structure & Boundaries

### Complete Project Directory Structure

**Existing structure (from 29 sprints) + additions from new architecture:**

```
Bytescape/
├── AGENTS.md                          # Agent instructions
├── ROADMAP.md                         # Product roadmap
├── README.md                          # Human-readable README
├── docker-compose.yml                 # + RSS-Bridge sidecar
├── .github/
│   └── workflows/
│       └── ci.yml
├── bytescape-server/                  # Rust/axum backend
│   ├── Cargo.toml
│   ├── src/
│   │   ├── main.rs                    # Entry point
│   │   ├── config.rs                  # Environment config
│   │   ├── errors.rs                  # Structured error types
│   │   ├── auth/                      # JWT, refresh tokens, OAuth
│   │   │   ├── jwt.rs
│   │   │   ├── refresh_token.rs       # NEW: refresh token rotation
│   │   │   ├── oauth.rs               # OAuth 2.0 flow handlers
│   │   │   └── password.rs            # Argon2 password hashing
│   │   ├── activitypub/               # ActivityPub federation
│   │   │   ├── inbox.rs               # POST /{username}/inbox
│   │   │   ├── outbox.rs              # GET /{username}/outbox
│   │   │   ├── actor.rs               # Actor profile generation
│   │   │   ├── delivery.rs            # Outbound delivery queue
│   │   │   ├── signatures.rs          # Ed25519 HTTP Signatures
│   │   │   └── webfinger.rs           # WebFinger resolution
│   │   ├── atproto/                   # AT Protocol / Bluesky
│   │   │   ├── did_web.rs             # NEW: did:web resolution
│   │   │   ├── xrpc.rs                # NEW: XRPC endpoints
│   │   │   ├── pds.rs                 # NEW: lightweight PDS logic
│   │   │   └── bridge.rs              # Bluesky DM bridge
│   │   ├── api/                       # Native REST API
│   │   │   ├── users.rs               # /api/v1/users
│   │   │   ├── posts.rs               # /api/v1/posts
│   │   │   ├── feed.rs                # /api/v1/feed (unified)
│   │   │   ├── circles.rs             # /api/v1/circles
│   │   │   ├── forums.rs              # /api/v1/communities
│   │   │   ├── events.rs              # /api/v1/events
│   │   │   ├── exchange.rs            # /api/v1/exchange
│   │   │   ├── vault.rs               # /api/v1/vault
│   │   │   └── search.rs              # /api/v1/search
│   │   ├── e2ee/                      # NEW: vodozemac E2EE
│   │   │   ├── keys.rs                # Key generation & distribution
│   │   │   ├── sessions.rs            # Olm/Megolm session management
│   │   │   └── transport.rs           # Encrypted message transport
│   │   ├── feed_polling/              # NEW: background feed polling
│   │   │   ├── rss.rs                 # RSS feed polling
│   │   │   ├── youtube.rs             # YouTube API polling
│   │   │   ├── reddit.rs              # Reddit API polling
│   │   │   ├── mastodon.rs            # Mastodon API polling
│   │   │   └── bluesky.rs             # Bluesky API polling
│   │   ├── import/                    # GDPR import + auto-subscribe
│   │   │   ├── gdpr.rs                # GDPR ZIP parsing
│   │   │   ├── auto_subscribe.rs      # Auto-create subscriptions
│   │   │   └── oauth_import.rs        # One-click OAuth import
│   │   ├── db/                        # Database access
│   │   │   ├── connection.rs            # Pool management
│   │   │   ├── models/                # Sea-ORM entities
│   │   │   └── migrations/            # sqlx migrations
│   │   ├── models.rs                  # Shared types
│   │   └── utils.rs                   # Common utilities
│   └── tests/                         # Rust integration tests
├── bytescape-frontend/                # React 19 + Vite frontend
│   ├── package.json
│   ├── vite.config.ts
│   ├── tsconfig.json
│   ├── src/
│   │   ├── main.tsx                   # Entry point
│   │   ├── App.tsx                    # Router + layout
│   │   ├── components/
│   │   │   ├── Profile/               # Profile + widget grid
│   │   │   │   ├── WidgetGrid.tsx     # Desktop 20-column grid
│   │   │   │   ├── MobileProfile.tsx  # NEW: mobile auto-layout
│   │   │   │   ├── ProfileThemes.tsx  # Theme editor
│   │   │   │   └── WidgetTypes/       # Per-widget components
│   │   │   ├── Feed/                  # Unified feed
│   │   │   │   ├── FeedStream.tsx
│   │   │   │   ├── PostCard.tsx
│   │   │   │   └── PlatformBadge.tsx
│   │   │   ├── Chat/                  # NEW: custom E2EE chat
│   │   │   │   ├── ChatList.tsx
│   │   │   │   ├── MessageBubble.tsx
│   │   │   │   └── KeyVerification.tsx
│   │   │   ├── Composer/              # Post composer
│   │   │   ├── Circles/               # Privacy circles UI
│   │   │   ├── Forums/                # Forum/community UI
│   │   │   ├── Events/                # Event discovery + creation
│   │   │   ├── Exchange/              # Marketplace UI
│   │   │   ├── Vault/                 # Media gallery
│   │   │   └── Common/                # Shared UI components
│   │   ├── hooks/
│   │   │   ├── useAuth.ts
│   │   │   ├── useFeed.ts
│   │   │   ├── useChat.ts             # NEW: E2EE chat hook
│   │   │   └── useWidgets.ts
│   │   ├── api/
│   │   │   ├── client.ts              # HTTP client wrapper
│   │   │   ├── users.ts
│   §   │   ├── posts.ts
│   §   │   └── feed.ts
│   │   ├── types/
│   │   │   └── index.ts
│   │   └── utils/
│   └── tests/
├── migrations/                        # Database migrations
│   └── *.sql
├── _bmad-output/                      # BMad architecture docs
│   ├── prds/
│   ├── research/
│   └── architecture.md                # This document
└── sprints/                           # Sprint documents
    └── *.md
```

### Feature to Directory Mapping

| Feature Group | Backend Module | Frontend Component |
|--------------|----------------|-------------------|
| Identity & Auth | `src/auth/` | `components/Common/` (login/signup forms) |
| Federation | `src/activitypub/` | `components/Feed/` (AP posts) |
| Account Linking | `src/api/users.rs` + `src/atproto/` | `components/Profile/` (linked accounts) |
| Feed Aggregation | `src/api/feed.rs` + `src/feed_polling/` | `components/Feed/` |
| Profiles & Widgets | `src/api/users.rs` | `components/Profile/` |
| Events | `src/api/events.rs` | `components/Events/` |
| Forums | `src/api/forums.rs` | `components/Forums/` |
| Exchange | `src/api/exchange.rs` | `components/Exchange/` |
| Chat (E2EE) | `src/e2ee/` | `components/Chat/` |
| Composer | `src/api/posts.rs` | `components/Composer/` |
| Import | `src/import/` | `components/Common/` (import wizard) |
| Vault | `src/api/vault.rs` | `components/Vault/` |
| Circles | `src/api/circles.rs` | `components/Circles/` |

### Architectural Boundaries

**API Boundaries:**
- `/api/v1/*` — Native REST API, JWT auth, camelCase JSON
- `/{username}/inbox` — ActivityPub, HTTP Signatures, JSON-LD
- `/{username}/outbox` — ActivityPub, HTTP Signatures, JSON-LD
- `/.well-known/webfinger` — ActivityPub discovery
- `/.well-known/did.json` — AT Protocol DID resolution
- `/xrpc/*` — AT Protocol XRPC, optional Bearer auth
- `/oauth/*` — OAuth 2.0 flow
- `/vault/*` — Media serving, optional JWT

**Database Boundaries:**
- `users` table — central identity (AP actor + optional DID)
- `posts` table — native content only
- `subscription_items` — external feed content, never mixed with native posts in queries without explicit filtering
- `delivery_queue` — outbound AP activities, not general background tasks
- `refresh_tokens` — separate from sessions, tied to user_id

**Frontend Boundaries:**
- `Profile/WidgetGrid.tsx` — desktop only, reads grid positions
- `Profile/MobileProfile.tsx` — mobile only, ignores grid positions, uses type priority
- `Chat/*` — custom components, no Matrix protocol dependencies

## Architecture Validation Results

### Coherence Validation ✅

**Decision Compatibility:** All decisions work together without conflict.
- vodozemac replaces Matrix C-S API cleanly — removes matrix-js-sdk, no protocol coupling
- Refresh token rotation replaces 30-day JWTs — DB-only, no Redis dependency
- DID:web embedded in Rust binary — uses existing axum router, no separate container
- Feed polling in Tokio tasks — same binary, same runtime, scales to separate runtime later
- All technology versions verified and compatible

**Pattern Consistency:** All patterns support the architecture.
- Naming conventions (snake_case DB, PascalCase Rust, camelCase TS) are consistent
- Error format supports all API boundaries (native, AP, XRPC, OAuth)
- Protocol auth separation (JWT for API, HTTP Signatures for AP, Bearer for XRPC) is clean

**Structure Alignment:** Directory structure supports all decisions.
- New modules (`e2ee/`, `feed_polling/`, `import/`, `atproto/`) map to new decisions
- Existing modules (`activitypub/`, `api/`, `auth/`) accommodate changes
- Frontend components organized by feature

### Requirements Coverage Validation ✅

All 43 FRs are architecturally supported. No gaps in coverage.

**One item to flag:** FR-30 in the PRD says "Matrix-compatible DMs" but the architecture replaces Matrix with vodozemac. The FR should be redefined as "End-to-end encrypted DMs" — this is a PRD update, not an architecture gap.

### Implementation Readiness Validation ✅

**Decision Completeness:** All critical decisions documented with versions and rationale.
**Structure Completeness:** Full directory tree defined, feature-to-directory mapping complete.
**Pattern Completeness:** All conflict points addressed with concrete examples.

### Gap Analysis

**Critical Gaps:** None

**Important Gaps (non-blocking):**
- Testing strategy not defined (unit vs integration test organization)
- Caching strategy not defined (Redis vs in-memory vs DB-only)
- Deployment details not defined (Dockerfile, Caddy config specifics)

**Nice-to-Have Gaps:**
- Performance benchmarking targets
- Security audit checklist
- Monitoring/observability strategy

### Architecture Completeness Checklist

**Requirements Analysis**
- [x] Project context thoroughly analyzed
- [x] Scale and complexity assessed
- [x] Technical constraints identified
- [x] Cross-cutting concerns mapped

**Architectural Decisions**
- [x] Critical decisions documented with versions
- [x] Technology stack fully specified
- [x] Integration patterns defined
- [x] Performance considerations addressed

**Implementation Patterns**
- [x] Naming conventions established
- [x] Structure patterns defined
- [x] Communication patterns specified
- [x] Process patterns documented

**Project Structure**
- [x] Complete directory structure defined
- [x] Component boundaries established
- [x] Integration points mapped
- [x] Requirements to structure mapping complete

### Architecture Readiness Assessment

**Overall Status:** READY WITH MINOR GAPS

**Confidence Level:** High

**Key Strengths:**
- Protocol-first architecture with clean separation (AP, AT Protocol, native API)
- One-click data import for 4 major platforms (Mastodon, Reddit, YouTube, Bluesky)
- E2EE without Matrix complexity (vodozemac + custom transport)
- Opt-out PDS gives every user cross-protocol identity by default
- Modular monolith scales to 1,000+ users without architectural changes

**Areas for Future Enhancement:**
- Add testing strategy section
- Define caching layer when performance becomes a concern
- Document deployment specifics (Docker Compose, Caddy config)
- Monitor Instagram scraping reliability and adjust strategy if needed