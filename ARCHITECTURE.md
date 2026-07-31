# Bytescape Architecture

## Overview

Bytescape is an **AT Protocol-native social platform**: a Personal Data Server (PDS) running in a Rust/axum binary, sharing one Postgres database and one media store. Users get one identity (a DID), one set of canonical content (a PDS repo), and federation via the Bluesky network through firehose.

Mastodon is supported as an **open web client** via REST API — users can link their Mastodon accounts for cross-posting and content aggregation.

The primary user is the **walled-garden refugee** — someone leaving Facebook/Instagram who expects feature-rich social (customizable profiles, groups, forums, events, marketplace) on the open web. The killer feature is **import your history, find your friends**: archive import + social graph matching + RSS subscriptions for people not yet on the open web.

**Core principle:** The PDS repo is the source of truth for natively-authored content. Imported content (Facebook/Instagram archives) and AppView-internal data (social graph matches, contacts, RSS) live in Postgres as derived index data — they are not PDS records.

## System Map

```
┌─────────────────────────────────────────────────────────────────────────┐
│                   bytescape-frontend (React/Vite/TypeScript)            │
│  Port 1420                                                              │
│  ┌─────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐        │
│  │ OAuth   │ │ Feed     │ │ Profile  │ │ Forums   │ │ Import   │        │
│  │ Login   │ │ (Aggreg.)│ │ (Widget  │ │ Events   │ │ FB/IG    │        │
│  │ (AT     │ │          │ │  Grid)   │ │ Market   │ │ Archives │        │
│  │ Proto)  │ │          │ │          │ │          │ │ + Find   │        │
│  └─────────┘ └──────────┘ └──────────┘ └──────────┘ │ Friends  │        │
│         │         │             │            │        └──────────┘        │
│         └─────────┴─────────────┴────────────┴────────────┘             │
│                            │                                            │
│         XRPC (read/write PDS) + HTTP /api/* (read AppView)              │
└────────────────────────────┼────────────────────────────────────────────┘
                             │
┌────────────────────────────┼────────────────────────────────────────────┐
│                   bytescape-server (Rust/Axum)                          │
│  Port 8080 — one binary, two route groups                               │
│                                                                         │
│  ┌─────────────────────────────────────────────────────────────────────┐│
│  │ PDS (source of truth) — adapted from rsky-pds (Apache-2.0)          ││
│  │  • Signed repo (MST + commit chaining)                              ││
│  │  • DID document hosting (did:web + did:plc)                         ││
│  │  • ATProto OAuth server (DPoP + PAR)                                ││
│  │  • Blob storage (CID-addressed, S3-backed)                          ││
│  │  • Firehose emit (com.atproto.sync.subscribeRepos)                  ││
│  │  • XRPC surface: com.atproto.repo.*, com.atproto.server.*           ││
│  └──────────────────────────┬──────────────────────────────────────────┘│
│                             │ canonical records                         │
│                             ▼                                           │
│  ┌─────────────────────────────────────────────────────────────────────┐│
│  │ Postgres (AppView derived index — rebuildable from firehose)        ││
│  │  • Firehose consumer writes here (native posts, follows, etc.)      ││
│  │  • Imported posts (FB/IG archives) — AppView-only, not PDS records  ││
│  │  • Social graph matches, imported contacts — AppView-internal       ││
│  │  • RSS subscriptions, cached posts, reactions, forums, events       ││
│  └──────────────────────────┬──────────────────────────────────────────┘│
│                             │ reads                                     │
│                             ▼                                           │
│  ┌─────────────────────────────────────────────────────────────────────┐│
│  │ AppView query APIs                                                  ││
│  │  • Feed aggregation                                                 ││
│  │  • Profile (widget grid)                                            ││
│  │  • Import + find-friends                                            ││
│  │  • Search, discover                                                 ││
│  │  • XRPC wrappers for ATProto AppView queries                        ││
│  │  • HTTP /api/* for frontend                                         ││
│  └──────────────────────────┬──────────────────────────────────────────┘│
│                             │                                           │
└─────────────────────────────┼───────────────────────────────────────────┘
                              │
                ┌─────────────▼─────────────┐
                │  Bluesky / ATProto         │
                │  network                   │
                │  (relays consume our       │
                │   firehose, other          │
                │   AppViews see our         │
                │   users, 44M reachable)    │
                └───────────────────────────┘
```

## Components

| Component | Status | Description |
|-----------|--------|-------------|
| **PDS core** | Built | Signed repos (MST + commit chaining), DID hosting, OAuth server, blob storage, firehose emit |
| **Firehose consumer** | Built | WebSocket client → Postgres derived index, offset tracking for restart recovery |
| **AppView query APIs** | Built | Feed aggregation, profile, import + find-friends, search, XRPC wrappers |
| **Import pipeline** | Built | Facebook/Instagram/Threads ZIP import, social graph matching, RSS subscriptions |
| **Feed aggregation** | Built | Real-time fan-out across Bluesky XRPC, Mastodon REST, RSS, and local DB |
| **Profile system** | Built | MySpace-inspired widget grid, 13 widget types, 4 themes, custom CSS |
| **Account linking** | Built | Bluesky OAuth, Mastodon OAuth, Google OAuth |
| **Auth** | Built | JWT, Argon2, refresh token rotation, email verification |
| **Frontend** | Built | React SPA, tab navigation, code-split bundles, login/onboarding |
| **Events** | Built | Mobilizon discovery + local events, RSVP, comments |
| **Forums** | Built | Communities, topics, replies |
| **Exchange** | Built | Marketplace listings, categories, messaging |
| **Vault** | Built | File upload, gallery, lightbox |

## Key Architectural Decisions

### 1. AT Protocol as the federation layer

Bytescape serves AT Protocol (as a PDS) from one binary. The PDS repo holds canonical records — when a user posts natively, the write goes to the PDS repo and the firehose consumer updates the Postgres index. ATProto relays pick up firehose events, other AppViews see the content, and Bluesky's 44M+ users can interact with it.

Mastodon is supported as an **open web client** via REST API for cross-posting and content aggregation.

### 2. PDS repo as source of truth; Postgres as derived cache

All natively-authored content (posts, follows, likes, profile data) lives in the user's PDS repo as ATProto records. The Postgres database is a **derived index** that can be rebuilt entirely from a firehose replay. This gives us:

- **Portability:** Users can move their PDS to another provider and take their content with them.
- **Rebuildability:** Schema changes, migrations, and disaster recovery all work via firehose replay — no dual-write windows, no backfill sprints.
- **Data sovereignty:** The user's canonical data is theirs, not trapped in our database.

**Exception — AppView-only data:** Imported content (Facebook/Instagram archives), social graph matches, imported contacts, and RSS subscriptions are **AppView-internal data** that lives only in Postgres. These are not the user's authored content and do not belong in their PDS repo. They are derived from archive parsing and cross-referencing against the Bytescape user table. If the Postgres index is lost, this data is re-derivable from the original archive imports (which should be re-importable), not from firehose replay.

### 3. PDS hosting

**Implementation strategy:** Use [`rsky`](https://github.com/blacksky-algorithms/rsky) library crates (`rsky-repo`, `rsky-crypto`, `rsky-identity`, `rsky-syntax`, `rsky-common`) for the hard algorithmic parts (MST, commit chaining, secp256k1 signing, DID resolution). Build the PDS *service layer* (XRPC endpoints, OAuth, account management, blob storage, firehose emit) ourselves in axum, using `rsky-pds` as a reference implementation.

**PDS signing uses secp256k1**, not Ed25519. This is the key system for PDS repo signing.

### 4. Mastodon as open web client

Mastodon is supported as an **open web client** via REST API. Users can:
- Link their Mastodon accounts for cross-posting (posts, boosts, favorites)
- Import follows and hashtags from Mastodon
- Fetch Mastodon feeds for aggregation
- Use Mastodon as an alternative client for interacting with Bytescape content

### 5. Import + find-friends is AppView-only

The killer feature — import your history, find your friends — stays in Postgres as AppView-derived data. It does not get a PDS-record representation. Reasons:

- **Imported posts are not the user's authored content.** They're mirrors of content authored on Facebook/Instagram. Putting them in the PDS repo would pollute the user's canonical repo with third-party content.
- **Social graph matches and contacts are AppView-internal matching artifacts.** They're derived from cross-referencing archive data against the user table.
- **The feed aggregation is real-time fan-out across external APIs + local DB.** It's not a firehose-derived cache (except for the native-post slice). It pulls from Bluesky XRPC, Mastodon REST, RSS, and Postgres at query time.

**What this means:** The import pipeline (`api/import.rs`, `api/import_facebook.rs`, `api/import_instagram.rs`), contact matching (`db/imported_contacts.rs`, `db/social_graph_matches.rs`), RSS subscriptions (`api/rss.rs`, `api/rss_sync.rs`), and feed aggregation (`api/feed.rs`) combine to create a cohesive user profile feed that includes imported content, connected accounts, and native posts.

### 6. Standard lexicons first, custom lexicons later

For 1.0, consume standard ATProto lexicons (`app.bsky.feed.post`, `app.bsky.actor.profile`, `app.bsky.graph.follow`) rather than publishing custom `com.bytescape.*` lexicons. Rationale:

- **Consume-only = zero freeze risk.** We read/write standard records that Bluesky already defines. No namespace to maintain, no backward-compat contract with other PDSes/AppViews.
- **Custom lexicons are a protocol contract.** Once published to the registry and referenced by other clients/PDSes, breaking a record schema is a network-level break.
- **Defer publish to post-1.0.** When we do publish `com.bytescape.*` lexicons (widget-grid profiles, forums, events, marketplace), they ship with versioned schemas from day one and a written compat policy (append-only fields, no rename, no removal without v1).

## Data Flow

### Native post (AT Protocol federation)

```
User composes post
  → POST /api/posts/create
  → Server writes app.bsky.feed.post record to user's PDS repo (signed commit)
  → PDS emits repo event on firehose
  → Firehose consumer (background task) updates Postgres index
  → ATProto relays pick up firehose event → other AppViews see it → Bluesky users see it
```

### Imported post (AppView-only, no PDS)

```
User uploads Facebook/Instagram ZIP
  → POST /api/import (multipart streaming to disk)
  → ZIP auto-detection (facebook / instagram / threads)
  → Parser extracts posts, media, contacts
  → Posts INSERT INTO posts (is_imported=true, source='facebook')
  → Contacts INSERT INTO imported_contacts
  → Social graph matching runs (cross-ref contacts vs users table)
  → Posts appear in user's feed + profile alongside native posts
  → No PDS write — imported content is AppView-derived, not canonical
```

### Find friends (AppView-internal)

```
User completes archive import
  → imported_contacts populated with names, handles, platform URLs
  → categorize_contacts() runs:
    - 'matched': contact exists in Bytescape users table → social_graph_matches
    - 'rss_candidate': contact has Mastodon handle → RSS subscription offer
    - 'unreachable': no match, no RSS path
  → GET /api/import/{session_id}/social-graph returns matches + candidates
  → Frontend shows "People you may know" + "Subscribe to their content elsewhere"
```

## Stack

| Layer | Technology | Purpose |
|-------|-----------|---------|
| **Backend** | Rust (axum 0.8, tokio, sqlx) | HTTP API, PDS, AppView |
| **PDS core** | Adapted from rsky-pds (Apache-2.0) | MST, signed repos, firehose emit, OAuth server |
| **ATProto client** | atrium-rs (MIT) | XRPC typed models (for AppView queries) |
| **Database** | PostgreSQL 16 | Derived index (rebuildable from firehose) + AppView-only data |
| **Media** | S3-compatible (MinIO/AWS) | PDS blob storage (CID-addressed) |
| **Frontend** | React 19 + Vite 7 + TypeScript | SPA, tab-based navigation, widget-grid profiles |
| **CSS** | Single styles.css (3,536 lines) | CSS variables + class overrides, no preprocessors |

## Hosting Overhead

**One process, one Postgres, one media store.** The PDS is route groups in the same axum binary.

| Resource | Current | Increase |
|----------|---------|----------|
| CPU | Feed aggregation | + MST maintenance + firehose consumer + firehose emit + PDS signing | Moderate |
| Memory | Feed cache | + Firehose consumer buffer + MST cache | Moderate |
| Disk | Postgres + media | + Repo block storage (MST nodes are small; blobs are the bulk, already stored) | Low |
| Network | External API calls (Mastodon, Bluesky) | + Firehose emit to relays + firehose consume from own PDS (3 streams) | Moderate |
| Ops complexity | Server + DB | + Data custodian (repo integrity, key management, export SLAs, DID uptime) | **Significant** |

The PDS makes Bytescape a **data custodian**. This is a new category of operational responsibility: repo integrity monitoring, key rotation procedures, GDPR-compliant export/portability SLAs, DID document uptime, abuse handling on hosted repos.

## Known Issues and Risks

| Risk | Severity | Mitigation |
|------|----------|------------|
| rsky-pds integration friction (different axum patterns, Postgres schema assumptions) | Medium | Integration spike completed; if friction resurfaces during feature work, reassess build-vs-adapt. |
| PDS operational burden (key management, repo integrity, export SLAs) | High | Accept as the cost of data sovereignty. Document runbooks before launch. Monitor repo integrity with automated checks. |
| Firehose lag → entire product lag (firehose is systemic, not per-instance) | Medium | Read-after-write compensation for the native-post path (optimistic update + firehose confirmation). Lag monitoring with alerts. |
| Custom lexicon freeze-gate discipline | Low | Consume-only for 1.0. Defer publish to post-1.0 with versioned schemas + compat policy. |

## References

- **rsky-pds** (PDS reference, Apache-2.0): https://github.com/blacksky-algorithms/rsky
- **atrium-rs** (ATProto Rust libraries, MIT): https://github.com/atrium-rs/atrium
- **AT Protocol specs**: https://atproto.com/specs
- **v1 architecture (archived)**: `docs/archives/architecture-v1.md`
- **v2.0 architecture (archived)**: `docs/archives/architecture-v2.md`
