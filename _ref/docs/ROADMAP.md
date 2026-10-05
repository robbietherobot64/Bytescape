# Bytescape Roadmap

## Current State

Bytescape is an **AT Protocol-native social platform**: a Personal Data Server (PDS) running in a Rust/axum binary, sharing one Postgres database and one media store. Users get one identity (a DID), one set of canonical content (a PDS repo), and federation via the Bluesky network through firehose. Mastodon is supported as an **open web client** via REST API — users can link their Mastodon accounts for cross-posting and content aggregation.

**What's built:**
- PDS hosting (signed repos, MST, DID, OAuth server, firehose emit)
- Firehose consumer (WebSocket → Postgres derived index)
- ATProto OAuth server (DPoP + PAR)
- Import system (the killer feature, 100% built): Facebook/Instagram/Threads ZIP import, social graph matching, RSS subscriptions, find-friends
- Feed aggregation (100% built): real-time fan-out across Bluesky XRPC, Mastodon REST, RSS, and local DB
- Account linking (100% built): Bluesky OAuth, Mastodon OAuth
- Profile system (100% built): MySpace-inspired widget grid, 13 widget types, 4 themes, custom CSS
- Frontend (built): React SPA, tab navigation, code-split bundles, login/onboarding
- Auth (built): JWT, Argon2, refresh token rotation, email verification

## Primary User

**Walled-garden refugees** — billions of people trapped in Facebook/Instagram who want to leave but have nowhere feature-rich enough to go.

**North star:** "Import your history, find your friends. That's the sauce."

## Project Structure

| Directory | Purpose |
|-----------|---------|
| `bytescape-server/` | Rust server (axum, PDS, AppView) |
| `bytescape-frontend/` | Frontend React SPA |
| `sprints/` | Sprint planning documents |
| `docs/` | Project documentation and architecture |
| `docs/archives/` | Archived documents from previous architecture versions |
| `_bmad-output/` | WDS design artifacts (trigger map, scenarios, page specs) |

## Sprint Sequencing

| Sprint | Focus | Duration | Status |
|--------|-------|----------|--------|
| **Investigation** | Spike: validate rsky-pds integration in our axum + Postgres binary | 3-5 days | ✅ Done |
| **Sprint 1** | PDS foundation: SqlxPostgresStorage, account management (secp256k1 keys), XRPC record CRUD, DID document hosting | 2-3 weeks | ✅ Done |
| **Sprint 2** | Firehose: emit (subscribeRepos) + consumer (WebSocket → Postgres index). AppView index wiring. | 1-2 weeks | ✅ Done |
| **Sprint 3** | ATProto OAuth server (DPoP + PAR). Native post write path migration. | 1-2 weeks | ✅ Done |
| **Sprint 4** | Integration: firehose consumer, AppView queries, cross-platform testing | 1 week | ✅ Done |
| **Sprint 5** | Architecture cleanup: identity model FK constraints, documentation updates | 1 week | ✅ Done |
| **Sprint 6** | Documentation: Update all docs to reflect AT-only architecture with Mastodon open web client | 1-2 days | ✅ Done |
| **Sprint 7** | Frontend PDS wiring + GoToSocial interop | 1 week | ✅ Done |
| **Sprint 8** | AppView firehose consumer (14M+ posts), feed redesign, Bluesky OAuth, CI/CD | 1 week | ✅ Done |
| **Sprint 9** | Feed architecture rewrite (6-file module), two-phase loading, global search, word-boundary matching, NSFW filter, interest picker preservation, Bluesky cross-post (repo scope fix) | 3 days | ✅ Done |
| **Sprint 10** | Mobile feed polish (Popular/New filter + mobile tweaks), YouTube embeds, PostCard menu actions (mute/follow/report), feed polish pass | 2-3 days | Next (pending approval) |

**Estimated timeline to 1.0:** 6-10 weeks of focused sprint work post-investigation.

## What's Done

### ATProto OAuth Server (Sprint 3 — completed July 2026)
- **Resource Server metadata**: `/.well-known/oauth-protected-resource` with authorization_servers
- **Authorization Server metadata**: `/.well-known/oauth-authorization-server` with all required fields (issuer, endpoints, scopes, PKCE S256, PAR, DPoP ES256)
- **PAR endpoint**: `POST /oauth/par` — validates request, fetches client metadata (with localhost dev exception), stores request, returns `request_uri` + DPoP-Nonce header
- **Authorization endpoint**: `GET /oauth/authorize` — looks up PAR request, auto-approves, generates auth code, redirects with `code` + `state` + `iss`
- **Token endpoint**: `POST /oauth/token` — handles `authorization_code` grant with PKCE S256 verification, issues DPoP-bound access (15min) + refresh tokens, returns `sub=DID` + `scope`
- **Token refresh**: rotation (old refresh token invalidated, new pair issued)
- **DPoP nonce management**: server-issued nonces with 5min expiry
- **Session storage**: `oauth_sessions` table tracks tokens, DID, client_id, scope, expiry

### Firehose + AppView Index (Sprint 2 — completed July 2026)
- **Firehose emit**: createRecord/putRecord/deleteRecord emit events to `pds_firehose_seq` after each commit (seq, did, commit CID, rev, ops, CAR-encoded blocks)
- **subscribeRepos WebSocket**: `GET /xrpc/com.atproto.sync.subscribeRepos` with cursor support for replay + live streaming
- **Firehose consumer**: background task polls `pds_firehose_seq`, decodes CAR blocks, writes to `pds_indexed_records` (derived index)
- **Consumer offset tracking**: `pds_consumer_offset` table for restart recovery
- **AppView query migration**: `getRecord` and `listRecords` read from `pds_indexed_records` (derived index) instead of loading MST directly
- **CAR block decoder**: uvarint + CID parsing + DAG-CBOR decode in consumer

### PDS Foundation (Sprint 1 — completed July 2026)
- **SqlxPostgresStorage**: rsky-repo's `RepoStorage` + `ReadableBlockstore` traits implemented against Postgres (pds_ipld_blocks, pds_repo_roots, pds_accounts tables)
- **Account management**: `createAccount` endpoint generates secp256k1 keypair, creates `did:web` DID, stores account, initializes empty signed repo
- **XRPC record CRUD**: createRecord, getRecord, listRecords, putRecord, deleteRecord — all persisted via signed MST commits using rsky-repo
- **DID document hosting**: instance (`/.well-known/did.json`) + per-user (`/{handle}.{domain}/.well-known/did.json`) with real secp256k1 keys, persisted across restarts
- **createSession + getSession**: stub auth (OAuth in Sprint 3)
- Records persist across server restarts (Postgres-backed, verified)

### Server Foundation
- Axum server skeleton, Postgres schema (26 migrations), config, unified error types
- DB CRUD: users, posts, media, follows, followers, import_sessions, delivery_queue, forums, exchange, events, RSS
- 14 server tests, zero clippy warnings, zero risky production unwraps

### Auth & Signup
- Password hashing (Argon2id), JWT (15-min access + 30-day refresh rotation)
- POST /api/auth/signup, /api/auth/login, /api/auth/refresh
- Email verification, hCaptcha

### Import System (the killer feature — 100% built, unchanged)
- Facebook GDPR ZIP import (streaming multipart, regex extraction)
- Instagram GDPR ZIP import
- Threads archive import
- Unified /api/import endpoint with auto-detection
- Social graph matching (imported_contacts → social_graph_matches)
- RSS feed subscriptions with 5-min background polling
- Find-friends: categorize contacts as matched / rss_candidate / unreachable

### Account Linking
- Bluesky: full OAuth PAR flow
- Mastodon: OAuth flow (register app → authorize → exchange → import follows + hashtags)
- Google OAuth: consent → token exchange → import job

### Profile System
- MySpace-inspired 3-column widget grid (12-column CSS Grid)
- 13 widget types, 4 themes, custom theme editor
- Profile editing: display_name, bio, theme, avatar/header upload, extended fields
- Mobile responsive accordion layout (≤900px)

### Other Features (built, retained)
- Events: Mobilizon discovery + local events, RSVP, comments
- Forums: communities, topics, replies
- Exchange: marketplace listings, categories, messaging
- Vault: file upload, gallery, lightbox
- Post composer: text/media/link with cross-posting to Bluesky + Mastodon
- Emoji reactions: per-post voting
- Interest system: 55 interests across 10 categories

### Frontend
- api.ts — universal bridge (Tauri IPC fallback, server fetch for web)
- Login flow, account setup, onboarding screens
- 3-column FeedLayout with CategorySidebar, FeedColumn, SocialPanel
- TabBar with browser-style tabs + close buttons
- Code-split frontend: 233KB main chunk, lazy-loaded screens

### Codebase Tidy-Up (Sprint 22)
- 71 clippy warnings → 0, 17 risky production unwraps → 0
- Frontend bundle: 1.3MB → 233KB
- Root directory cleaned, .gitignore updated

## Post-1.0 Roadmap (3-year feature surface)

These are retention features, not the launch wedge. The wedge is import + find-friends.

1. **Custom lexicons** (`com.bytescape.*`): widget-grid profiles, forums, events, marketplace — published with versioned schemas + compat policy
2. **PDS account migration:** repo export as CAR, portable identity between PDSes
3. **Video + livestreaming**
4. **Stories + check-ins**
5. **E2EE DMs:** vodozemac (Matrix's Olm/Megolm primitives) as standalone library with custom key distribution
6. **URL routing migration:** tab-based → URL-based (/@handle, /g/:group, /e/:event) for shareable links
7. **CSS modularization:** split 3,536-line styles.css by feature
8. **Algorithmic transparency:** document feed ranking signals

## Open Source Launch Plan

1. Write CONTRIBUTING.md (clone → build → first change in 60 min)
2. Update ARCHITECTURE.md (this document, kept current)
3. Set up demo on bytescape.social
4. Announce on Bluesky with "import your Facebook archive" headline
5. Apply for NLnet/NGI Zero funding (reframed: user data sovereignty via PDS, cross-ecosystem bridge as interoperability contribution)
