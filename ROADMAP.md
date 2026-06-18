# Bytescape Roadmap

## Current State

Bytescape is a federated social network where your imported digital history becomes part of your living presence on the web. The server foundation, auth, ActivityPub federation, and core frontend are built. WDS phases 0–4 (Project Brief, Trigger Map, UX Scenarios, UX Design) are complete, producing 11 scenarios with 43 page specs. Sprint 22 (codebase tidy-up) brought the codebase to contributor-ready state: zero clippy warnings, zero risky production unwraps, code-split frontend bundle (233KB main), clean root directory.

## Project Structure

| Directory | Purpose |
|-----------|---------|
| `bytescape-server/` | Rust server (axum, Postgres, ActivityPub) |
| `bytescape-frontend/` | Frontend React SPA |
| `tauri-browser/` | Desktop app (future Browser build) |
| `sprints/` | Sprint planning documents |
| `_bmad-output/` | WDS design artifacts (trigger map, scenarios, page specs) |
| `docs/` | Project documentation and audits |

## Design Status

WDS phases 0–4 are complete. All design artifacts are in `_bmad-output/`:

| Phase | Output | Status |
|-------|--------|--------|
| WDS-0 | Alignment sign-off | Complete |
| WDS-1 | Project brief | Complete |
| WDS-2 | Trigger map + persona prioritization | Complete |
| WDS-3 | UX scenarios (11 scenarios, 43 pages) | Complete |
| WDS-4 | UX design specs (43 page outlines) | Complete |

### Scenarios by Priority

| # | Scenario | Persona | Priority |
|---|----------|---------|----------|
| 11 | Account Lifecycle | All users | P0 (trust requirement) |
| 01 | Explorer's First Import | Digital Explorer | P1 |
| 02 | Explorer's Media Archive | Digital Explorer | P1 |
| 03 | Explorer's Quick Look (Interest Picker) | Curious Explorer | P1 |
| 04 | Exile's Social Graph Restoration | Digital Exile | P1 |
| 05 | Tired's Unified Timeline | Fediverse Tired | P1 |
| 06 | Pioneer's Discovery | Fediverse Pioneer | P2 |
| 07 | Tired's Community Hub | Fediverse Tired | P2 |
| 08 | Exile's Private Line | Digital Exile | P2 |
| 09 | Pioneer's Event Scene | Fediverse Pioneer | P3 |
| 10 | Pioneer's Marketplace | Fediverse Pioneer | P3 |

### Key Design Decisions

- OAuth-first onboarding with archive as enhancement (not the default)
- 3-interest minimum gate prevents empty feeds
- RSS feeds for people not on the fediverse (view content through the wall)
- No local/all distinction for forums — global pool organized by topic
- Mobile-first for everything except profile customization (desktop differentiator)
- Account deletion is P0 trust requirement (can't import data you can't delete)
- In-app WebView for Facebook/Instagram archive requests (mobile app)

---

## Done

### Server Foundation
- Axum server skeleton, Postgres schema (26 migrations), config, unified error types (AppError with thiserror)
- DB CRUD: users, ap_actors, posts, media, follows, followers, import_sessions, delivery_queue, forums, exchange, events, chat, RSS
- AP types, actor, signatures, WebFinger, activities, ed25519 key ops
- Axum endpoints: GET /@{username}, /.well-known/webfinger, /api/health
- 14 server tests, zero clippy warnings, zero risky production unwraps

### Auth & Signup
- Password hashing (Argon2id), JWT creation/validation (15-min access tokens)
- POST /api/auth/signup, /api/auth/login, /api/auth/refresh
- Refresh token rotation: 30-day tokens with family_id grouping (prevents reuse attacks)
- Short-lived access tokens (15 min) + long-lived refresh tokens (30 days)

### Identity & DID
- `did:web:{username}.bytescape.social` DID Document generation
- DID Document with Ed25519 Multikey, ActivityPub service endpoint, `alsoKnownAs`

### AP Federation
- POST /@{username}/inbox — receives activities, HTTP signature verification
- Activity routing: Follow → auto-accept + store follower, Create → store post, Undo(Follow) → remove follower
- GET /@{username}/outbox, /followers, /following

### Frontend Foundation
- api.ts — universal bridge (Tauri IPC fallback, server fetch for web)
- Login flow, account setup, onboarding screens
- 3-column FeedLayout with CategorySidebar, FeedColumn, SocialPanel
- TabBar with browser-style tabs + close buttons
- Code-split frontend: 233KB main chunk, lazy-loaded screen chunks, lazy-loaded matrix WASM

### Interest System
- 55 interests across 10 categories with static source mapping
- GET /api/feed/interests, POST /api/subscriptions/bootstrap

### Account Linking
- Bluesky: app passwords + OAuth PAR flow
- Mastodon: OAuth flow (register app → authorize → exchange code → import follows + hashtags)
- Lemmy: JWT credential login → import communities
- Google OAuth: consent screen → token exchange → import job creation
- PieFed: returns "unsupported" error (no dynamic app registration)

### Import System
- Facebook GDPR ZIP import (streaming multipart, regex-based content extraction)
- Instagram GDPR ZIP import (similar pipeline)
- Google Takeout ZIP import
- RSS feed subscriptions with 5-min background polling

### Profile System
- MySpace-inspired 3-column widget grid (12-column CSS Grid)
- 13 widget types, 4 themes, custom theme editor
- Profile editing: display_name, bio, theme, avatar/header upload, extended fields
- Mobile responsive accordion layout (≤900px)

### Other Features
- Events: Mobilizon AP discovery + local events, RSVP, comments
- Forums: communities, topics, replies (3-column layout)
- Exchange: marketplace listings, categories, messaging
- Chat: Matrix C-S API surface, compact sidebar chat, friend-to-DM flow
- Vault: file upload, gallery, lightbox
- Post composer: text/media/link with cross-posting to Bluesky + Mastodon
- Emoji reactions: per-post voting with platform forwarding

### Codebase Tidy-Up (Sprint 22)
- 71 clippy warnings → 0 (auto-fix + manual)
- 17 risky production unwraps → 0 (proper error handling with AppError)
- Unified AppError enum with LockPoisoned variant
- Frontend bundle: 1.3MB → 233KB (React.lazy code-splitting + Vite manualChunks)
- Root directory cleaned (files moved, orphans removed)
- .gitignore updated (ZIP files excluded)

---

## Known Issues

| Issue | Severity | Description |
|-------|----------|-------------|
| Google OAuth redirect | Yellow | Backend redirect URI needs FRONTEND_URL for production |
| Event comment delete | Green | No delete option for event comments |
| PieFed auth | Green | Platform detected but no token-based auth implemented |
| Mobile responsive | Green | Only profiles are mobile-responsive; other screens need mobile layout |
| Feed cache staleness | Yellow | Hard refresh serves stale cached posts instead of polling for latest |

---

## Next: WDS-5 Agentic Development

Translate the 43 page specs into prioritized, executable sprint documents that sub-agents can implement. Order by priority:

1. **P0**: Account Lifecycle (trust requirement before import)
2. **P1**: Explorer's First Import, Media Archive, Quick Look, Social Graph, Unified Timeline
3. **P2**: Pioneer's Discovery, Community Hub, Private Line
4. **P3**: Event Scene, Marketplace

Each sprint doc will include: target scope, background context, required changes with file paths and code sketches, files to modify, verification commands, and boundaries.

### Post-Implementation: Open Source Launch

1. Write CONTRIBUTING.md (clone → build → first change in 60 min)
2. Write ARCHITECTURE.md (module map, data flow, key decisions)
3. Set up demo on bytescape.social
4. Announce on fediverse with "import your Facebook archive" headline
5. Apply for NLnet/NGI Zero funding