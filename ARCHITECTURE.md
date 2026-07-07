# Bytescape Architecture (v2.0 — Dual-Protocol Native)

> **Architectural decision:** July 2026. Replaces v1 (archived at `docs/archives/architecture-v1.md`).
> Decided via multi-agent party-mode discussion (Winston/John/Mary/Amelia, 4 rounds), Rob's review, and codebase investigation.

## Overview

Bytescape is a **dual-protocol federated social platform**: an AT Protocol Personal Data Server (PDS) and an ActivityPub server running in one Rust/axum binary, sharing one Postgres database and one media store. Users get one identity (a DID), one set of canonical content (a PDS repo), and two federation faces — visible to the Bluesky network via firehose and to the entire ActivityPub fediverse via a standard AP actor.

The primary user is the **walled-garden refugee** — someone leaving Facebook/Instagram who expects feature-rich social (customizable profiles, groups, forums, events, marketplace) on the open web. The killer feature is **import your history, find your friends**: archive import + social graph matching + RSS subscriptions for people not yet on the open web. This feature is AppView-layer and survives the pivot intact.

**Core principle:** The PDS repo is the source of truth for natively-authored content. The AP actor is a projection of that same content translated to AS2 JSON-LD. Imported content (Facebook/Instagram archives) and AppView-internal data (social graph matches, contacts, RSS) live in Postgres as derived index data — they are not PDS records and never should be.

## System Map

```
┌─────────────────────────────────────────────────────────────────────────┐
│                   bytescape-frontend (React/Vite/TypeScript)             │
│  Port 1420                                                              │
│  ┌─────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────┐       │
│  │ OAuth   │ │ Feed     │ │ Profile  │ │ Forums   │ │ Import   │       │
│  │ Login   │ │ (Aggreg.) │ │ (Widget  │ │ Events   │ │ FB/IG    │       │
│  │ (AT     │ │          │ │  Grid)   │ │ Market   │ │ Archives │       │
│  │ Proto + │ │          │ │          │ │          │ │ + Find   │       │
│  │ AP)     │ │          │ │          │ │          │ │ Friends  │       │
│  └─────────┘ └──────────┘ └──────────┘ └──────────┘ └──────────┘       │
│         │              │              │              │            │      │
│         └──────────────┴──────────────┴──────────────┴────────────┘      │
│                            │                                            │
│         XRPC (read/write PDS) + HTTP /api/* (read AppView)                │
└────────────────────────────┼────────────────────────────────────────────┘
                             │
┌────────────────────────────┼────────────────────────────────────────────┐
│                   bytescape-server (Rust/Axum)                           │
│  Port 8080 — one binary, three route groups                              │
│                                                                          │
│  ┌─────────────────────────────────────────────────────────────────────┐ │
│  │ PDS (source of truth) — adapted from rsky-pds (Apache-2.0)           │ │
│  │  • Signed repo (MST + commit chaining)                              │ │
│  │  • DID document hosting (did:web + did:plc)                        │ │
│  │  • ATProto OAuth server (DPoP + PAR)                               │ │
│  │  • Blob storage (CID-addressed, S3-backed)                         │ │
│  │  • Firehose emit (com.atproto.sync.subscribeRepos)                 │ │
│  │  • XRPC surface: com.atproto.repo.*, com.atproto.server.*          │ │
│  └──────────────────────────┬──────────────────────────────────────────┘ │
│                             │ canonical records                           │
│                             ▼                                            │
│  ┌─────────────────────────────────────────────────────────────────────┐ │
│  │ Postgres (AppView derived index — rebuildable from firehose)        │ │
│  │  • Firehose consumer writes here (native posts, follows, etc.)     │ │
│  │  • Imported posts (FB/IG archives) — AppView-only, NOT PDS records  │ │
│  │  • Social graph matches, imported contacts — AppView-internal       │ │
│  │  • RSS subscriptions, cached posts, reactions, forums, events      │ │
│  └──────────────────────────┬──────────────────────────────────────────┘ │
│                             │ reads                                       │
│              ┌──────────────┴──────────────┐                                │
│              ▼                             ▼                                │
│  ┌────────────────────┐     ┌──────────────────────────────┐             │
│  │ AP server (adapter)│     │ AppView query APIs           │             │
│  │ — Sprint A, 80%    │     │  • Feed aggregation           │             │
│  │   built             │     │  • Profile (widget grid)      │             │
│  │                     │     │  • Import + find-friends      │             │
│  │  • WebFinger        │     │  • Search, discover           │             │
│  │  • Inbox (HTTP Sig) │     │  • XRPC wrappers for ATProto  │             │
│  │  • Outbox           │     │    AppView queries            │             │
│  │  • Delivery worker  │     │  • HTTP /api/* for frontend   │             │
│  │  • Actor document   │     │                              │             │
│  │  • NodeInfo         │     │                              │             │
│  └─────────┬──────────┘     └──────────────┬───────────────┘             │
│            │                               │                             │
└────────────┼───────────────────────────────┼─────────────────────────────┘
             │                               │
   ┌─────────▼──────────┐          ┌──────────▼──────────────┐
   │  ActivityPub       │          │  Bluesky / ATProto      │
   │  fediverse         │          │  network                │
   │  (Mastodon,        │          │  (relays consume our    │
   │   GoToSocial,      │          │   firehose, other       │
   │   Akkoma, Pleroma, │          │   AppViews see our      │
   │   PeerTube, Lemmy, │          │   users, 44M reachable) │
   │   Misskey…)        │          │                         │
   └────────────────────┘          └─────────────────────────┘
```

## Key Architectural Decisions

### 1. Dual-protocol, not AP-replaced-by-AT

Bytescape serves **both** AT Protocol (as a PDS) and ActivityPub (as a standard AP server) from one binary. This is not "AT Protocol with AP as a fallback" — it's a genuine dual-protocol implementation where a user's content is simultaneously visible to both networks.

**Rationale (from party-mode discussion, July 2026):**
- Sprint A already built a working AP server (~2,400 lines: inbox, outbox, HTTP Signatures, delivery, WebFinger, NodeInfo). Throwing it away wastes completed work.
- AT Protocol provides identity portability, data sovereignty, and access to the Bluesky network (44M users via firehose). This is the "firmest foundation" Rob named.
- The two protocols serve different network populations: AT reaches the Bluesky ecosystem; AP reaches the broader fediverse (Mastodon, GoToSocial, Akkoma, Lemmy, PeerTube, Misskey). Together they solve the cold-start problem — a new user can reach both networks on day one.
- Getting AT/AP to coexist is an **integration problem** ("work it out from the start and make sure it works together"), not a bolt-on-later problem. Deferring AP creates a retrofit burden.

**What this means concretely:** The PDS repo holds canonical records. The AP actor at `@username@bytescape.social` reads from the same Postgres-derived index and serves AS2 JSON-LD. When a user posts natively, the write goes to the PDS repo; the firehose consumer updates the Postgres index; the AP delivery worker reads the new post and sends `Create` activities to AP followers. One post, two federation paths, one source of truth.

### 2. PDS repo is source of truth; Postgres is derived cache

All natively-authored content (posts, follows, likes, profile data) lives in the user's PDS repo as ATProto records. The Postgres database is a **derived index** that can be rebuilt entirely from a firehose replay. This gives us:

- **Portability:** Users can move their PDS to another provider and take their content with them.
- **Rebuildability:** Schema changes, migrations, and disaster recovery all work via firehose replay — no dual-write windows, no backfill sprints.
- **Data sovereignty:** The user's canonical data is theirs, not trapped in our database.

**Exception — AppView-only data:** Imported content (Facebook/Instagram archives), social graph matches, imported contacts, and RSS subscriptions are **AppView-internal data** that lives only in Postgres. These are not the user's authored content and do not belong in their PDS repo. They are derived from archive parsing and cross-referencing against the Bytescape user table. If the Postgres index is lost, this data is re-derivable from the original archive imports (which should be re-importable), not from firehose replay.

### 3. PDS hosting pulled to pre-1.0

Rob's directive: "Get the hard problem solved first." The PDS is the hardest single component (signed repos, MST, OAuth server, firehose emit). Building it first means the lexicon work, the AppView queries, and the AP adapter all have a correct foundation to sit on. Deferring it risks "defer-forever" and leaves Bytescape as a tenant on other people's PDSes.

**Implementation strategy:** Use [`rsky`](https://github.com/blacksky-algorithms/rsky) library crates (`rsky-repo`, `rsky-crypto`, `rsky-identity`, `rsky-syntax`, `rsky-common`) for the hard algorithmic parts (MST, commit chaining, secp256k1 signing, DID resolution). Build the PDS *service layer* (XRPC endpoints, OAuth, account management, blob storage, firehose emit) ourselves in axum, using `rsky-pds` as a reference implementation. This is NOT "adapt rsky-pds" — rsky-pds is a standalone Rocket+Diesel service that can't be imported into our axum+sqlx binary. The library crates are framework-agnostic and integrate cleanly (validated by spike, July 2026 — see `sprints/spike-assessment.md`).

**Sprint 1 status (completed July 2026):** PDS foundation is built and verified. `SqlxPostgresStorage` implements `RepoStorage` + `ReadableBlockstore` against Postgres. XRPC record CRUD (createRecord/getRecord/listRecords/putRecord/deleteRecord) works end-to-end with signed MST commits. DID document hosting (instance + per-user) serves real secp256k1 keys. Records persist across server restarts. The `Sync` bound was removed from rsky-repo's storage traits because sqlx futures are `Send` but not `Sync` — this was an overly restrictive bound that didn't affect correctness. See `sprints/01a-sprint-pds-foundation.md` and `sprints/01-pds-foundation-postmortem.md`.

**PDS signing uses secp256k1**, not Ed25519. This is a different key system from our AP HTTP Signatures (which use Ed25519 via `ed25519-dalek`). A Bytescape user has both keypairs: secp256k1 for PDS repo signing, Ed25519 for AP federation. They coexist without conflict.

### 4. AP server stays in from the start (not deferred to 1.1)

**Revised from party-mode consensus:** The original party-mode discussion leaned toward deferring AP to 1.1. Rob corrected this: AP is already 80% built, and getting AT/AP working together is a design-in-from-the-start problem, not a bolt-on-later problem. Deferring creates a retrofit burden where the AP adapter has to be wired into a PDS-first architecture that was never designed to accommodate it.

**What ships at 1.0:** Both protocols, integrated. The AP server (Sprint A) completes its remaining wiring gaps (Accept delivery, Create enqueues, Delete federation, Undo delivery — all small, days not sprints) and the HTTP Signature interop is verified against ≥2 real implementations using `activitypub-federation-rs` (Lemmy's library, MIT/Apache, production-tested).

### 5. Broad AP support, not Mastodon-only

**Federation layer (our AP actor):** Already broad. Our inbox/outbox/HTTP Signature implementation speaks the W3C ActivityPub spec, so any conformant AP server can follow/interact with Bytescape users. This is protocol-level, not implementation-specific.

**Account linking layer (OAuth client):** Currently Mastodon-specific (`oauth/mastodon.rs`). Broadening means adding OAuth client modules for:
- **GoToSocial:** Mastodon-compatible API → high reuse of existing code
- **Akkoma/Pleroma:** Similar but distinct API → moderate new code
- **PeerTube:** Video-focused API → new OAuth + API module
- **Misskey:** Distinct API → new module
- **Lemmy:** Already have `oauth/lemmy.rs`

The `oauth/` directory is already structured per-platform. Each new platform is a few days of OAuth flow + API adaptation. This is additive sprint work, not architectural rework.

### 6. Import + find-friends is AppView-only (not PDS records)

The killer feature — import your history, find your friends — stays in Postgres as AppView-derived data. It does not get a PDS-record representation. Reasons:

- **Imported posts are not the user's authored content.** They're mirrors of content authored on Facebook/Instagram. Putting them in the PDS repo as `com.bytescape.imported.post` records would pollute the user's canonical repo with third-party content.
- **Social graph matches and contacts are AppView-internal matching artifacts.** They're derived from cross-referencing archive data against the user table. ATProto has no "find friends from your Facebook archive" lexicon, and there shouldn't be one — it's an application feature, not a protocol primitive.
- **The feed aggregation is real-time fan-out across external APIs + local DB.** It's not a firehose-derived cache (except for the native-post slice). It pulls from Bluesky XRPC, Mastodon REST, RSS, and Postgres at query time.

**What this means:** The import pipeline (`api/import.rs`, `api/import_facebook.rs`, `api/import_instagram.rs`), contact matching (`db/imported_contacts.rs`, `db/social_graph_matches.rs`), RSS subscriptions (`api/rss.rs`, `api/rss_sync.rs`), and feed aggregation (`api/feed.rs`) all survive the pivot **unchanged**. They are AppView features reading from Postgres, not PDS-record features.

### 7. Custom lexicons deferred; consume standard lexicons first

For 1.0, consume standard ATProto lexicons (`app.bsky.feed.post`, `app.bsky.actor.profile`, `app.bsky.graph.follow`) rather than publishing custom `com.bytescape.*` lexicons. Rationale:

- **Consume-only = zero freeze risk.** We read/write standard records that Bluesky already defines. No namespace to maintain, no backward-compat contract with other PDSes/AppViews.
- **Custom lexicons are a protocol contract.** Once published to the registry and referenced by other clients/PDSes, breaking a record schema is a network-level break. This is not the same as evolving a Postgres table.
- **Defer publish to post-1.0.** When we do publish `com.bytescape.*` lexicons (widget-grid profiles, forums, events, marketplace), they ship with versioned schemas from day one and a written compat policy (append-only fields, no rename, no removal without v1). A regression test asserts published lexicon JSON matches the pinned file byte-for-byte (CID stability).

**Reuse before extend:** Can a feature be expressed as `app.bsky.feed.post` + embeds + threads, or does it need a custom record? If the former, no lexicon work. This applies to galleries, albums, and link cards — try standard records first.

## Data Flow

### Native post (dual-protocol federation)

```
User composes post
  → POST /api/posts/create
  → Server writes app.bsky.feed.post record to user's PDS repo (signed commit)
  → PDS emits repo event on firehose
  → Firehose consumer (background task) updates Postgres index
  → AP delivery worker reads new post from Postgres
  → Translates to AS2 Create activity
  → Delivers to all AP followers' inboxes (HTTP Signed)
  → ATProto relays pick up firehose event → other AppViews see it → Bluesky users see it
```

One post, two federation paths, one source of truth.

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
  → NO PDS write — imported content is AppView-derived, not canonical
```

### Find friends (AppView-internal)

```
User completes archive import
  → imported_contacts populated with names, handles, platform URLs
  → categorize_contacts() runs:
    - 'matched': contact exists in Bytescape users table → social_graph_matches
    - 'rss_candidate': contact has Mastodon/Reddit handle → RSS subscription offer
    - 'unreachable': no match, no RSS path
  → GET /api/import/{session_id}/social-graph returns matches + candidates
  → Frontend shows "People you may know" + "Subscribe to their content elsewhere"
```

## Stack

| Layer | Technology | Purpose |
|-------|-----------|---------|
| **Backend** | Rust (axum 0.8, tokio, sqlx) | HTTP API, PDS, AP federation, AppView |
| **PDS core** | Adapted from rsky-pds (Apache-2.0) | MST, signed repos, firehose emit, OAuth server |
| **AP federation** | activitypub-federation-rs (Lemmy, MIT/Apache) | HTTP Signature verification interop |
| **ATProto client** | atrium-rs (MIT) | XRPC typed models (for AppView queries) |
| **Database** | PostgreSQL 16 | Derived index (rebuildable from firehose) + AppView-only data |
| **Media** | S3-compatible (MinIO/AWS) | PDS blob storage (CID-addressed) + AP media |
| **Frontend** | React 19 + Vite 7 + TypeScript | SPA, tab-based navigation, widget-grid profiles |
| **CSS** | Single styles.css (3,536 lines) | CSS variables + class overrides, no preprocessors |

## What Gets Deleted / Kept / Built

### Deleted (from v1)

| Module | Reason |
|--------|--------|
| `api/matrix.rs` + `db/matrix.rs` + `db/chat.rs` + `db/chat_profiles.rs` | Matrix mini-CS removed; E2EE DMs use vodozemac (separate decision) |
| `api/bluesky_chat.rs` | Bluesky DM bridge removed; native chat via chat.bsky.convo when needed |

### Kept (unchanged or refined)

| Module | Status | Notes |
|--------|--------|-------|
| `activitypub/*` (12 files, ~2,400 lines) | ~80% built → finish wiring | Sprint A's AP server. Complete Accept/Create/Delete/Undo delivery, verify HTTP Sig interop |
| `api/import.rs` + `import_facebook.rs` + `import_instagram.rs` (~3,900 lines) | 100% built — unchanged | The killer feature. AppView-only, no PDS rework needed |
| `db/imported_contacts.rs` + `social_graph_matches.rs` | 100% built — unchanged | Find-friends matching. AppView-internal |
| `api/rss.rs` + `rss_sync.rs` | 100% built — unchanged | RSS subscriptions for people not on the open web |
| `api/feed.rs` (2,434 lines) | 100% built — refine | Feed aggregation. Add firehose-derived native-post slice alongside existing real-time fan-out |
| `api/profile.rs` (1,305 lines) | 100% built — migrate data source | Widget-grid profiles. Data source migrates from direct DB reads to PDS-record reads for native fields; imported fields stay DB |
| `oauth/bluesky.rs` (1,559 lines) | 100% built — repurpose | Currently an ATProto *client*. Becomes the account-linking layer (cross-posting, timeline fetch). The PDS server is new code (rsky-pds adaptation) |
| `oauth/mastodon.rs` + `lemmy.rs` | 100% built — broaden | Add GoToSocial, Akkoma, PeerTube, Misskey modules |
| `auth/*` (jwt, password, refresh_token) | Kept — bridge role | Local auth stays for now; ATProto OAuth is added alongside, not replacing. Eventually local auth may be deprecated once PDS OAuth is proven |
| `identity.rs` | Kept — expand | Currently generates did:web stubs. Add did:plc, real key management, PDS-backed DID docs |
| `db/posts.rs`, `db/users.rs`, `db/follows.rs`, `db/followers.rs`, `db/actors.rs`, `db/delivery.rs` | Kept — evolve | These become the AppView index tables. Posts table gains a `pds_record_uri` column linking to the PDS record. The `ap_actors` table gains PDS DID + signing key columns |

### Built new (the gap)

| Component | Source | Effort |
|-----------|--------|--------|
| **PDS core** (MST, signed repos, commit chaining) | Adapt rsky-pds (Apache-2.0, Rust, Postgres) | 5-7 days integration |
| **ATProto OAuth server** (DPoP + PAR) | Adapt rsky-pds / atrium-oauth | 5-7 days |
| **XRPC endpoints** (com.atproto.repo.*, com.atproto.server.*) | Adapt rsky-pds | 3-5 days |
| **Firehose emit** (subscribeRepos) | Adapt rsky-pds / rsky-firehose | 3-5 days |
| **DID:plc integration** | Adapt rsky-identity | 2-3 days |
| **Firehose consumer** (WebSocket client → Postgres index) | New, using rsky-firehose as reference | 3-5 days |
| **Native post write path migration** (composer → PDS → firehose → index) | Rework `api/posts.rs` create handler | 3-5 days |
| **AP wiring completion** (Accept/Create/Delete/Undo delivery) | Finish Sprint A's gaps | 2-3 days |
| **HTTP Signature interop** | Use activitypub-federation-rs, 2 Docker fixtures | 5-7 days |
| **Account migration** (repo export as CAR) | Adapt rsky-repo | 3-5 days (post-1.0 acceptable) |

## Hosting Overhead

**One process, one Postgres, one media store.** Not two services. The PDS and AP server are route groups in the same axum binary.

| Resource | v1 (current) | v2.0 (PDS + AP) | Increase |
|----------|-------------|-----------------|----------|
| CPU | AP delivery + feed aggregation | + MST maintenance + firehose consumer + firehose emit + PDS signing | Moderate |
| Memory | Feed cache + AP delivery | + Firehose consumer buffer + MST cache | Moderate |
| Disk | Postgres + media | + Repo block storage (MST nodes are small; blobs are the bulk, already stored) | Low |
| Network | AP delivery (1 stream) | + Firehose emit to relays + firehose consume from own PDS (3 streams) | Moderate |
| Ops complexity | Server + DB | + Data custodian (repo integrity, key management, export SLAs, DID uptime) | **Significant** |

The PDS makes Bytescape a **data custodian**. This is a new category of operational responsibility: repo integrity monitoring, key rotation procedures, GDPR-compliant export/portability SLAs, DID document uptime, abuse handling on hosted repos. This is the real cost of "get the hard problem solved first" — not the implementation effort, but the ongoing operational burden of being someone's identity provider.

## Primary User and Product Definition

**Primary user:** Walled-garden refugees — billions of people trapped in Facebook/Instagram who want to leave but have nowhere feature-rich enough to go.

**Product:** "AT Protocol application with novel custom lexicons, external archive import, and OAuth linking of ActivityPub accounts." Three feature surfaces serving one buyer persona:
1. **Import + find-friends** (the wedge / north star): "Import your history, find your friends." Facebook/Instagram archive import → feed → find friends who joined or subscribe via RSS. This is what users join for.
2. **Feature-rich social** (retention, 3-year roadmap): customizable profiles, groups, forums, events, marketplace, video, livestreaming, stories, check-ins. The 1.0 release is the wedge; the feature list is the roadmap.
3. **Protocol bridging** (credibility + contributor layer): ATProto native + AP federation + OAuth account linking. This serves the open-web community — not as the primary buyer, but as the credibility/contributor base that validates Bytescape as "real open web" and builds the features the refugee needs.

**Protocol is secondary to UX.** Users do not care about protocols. The protocol delivers the experience; the experience is customizable profiles, groups, forums, events, marketplace. "Bytescape is an AT Protocol application" is meaningless to the user. "Import your Facebook archive and find your friends" is the value proposition.

## Migration from v1

The database can be **wiped** — there are no production users. This eliminates all migration cost:
- No account bridge sprint (no existing users to migrate to DIDs)
- No dual-write window (no data to keep in sync)
- No backfill (no posts to rewrite as PDS records)
- Sprint A's migrations become suggestions, not constraints — the schema can be reshaped freely

**What the wipe buys us:** Freedom to redesign the `ap_actors`, `delivery_queue`, `posts`, and `users` tables to accommodate PDS columns (DID, signing key, PDS record URI) without ALTER TABLE migrations. One clean baseline migration, no legacy.

## Sprint Sequencing (proposed)

| Sprint | Focus | Duration estimate |
|--------|-------|-------------------|
| **Sprint 1** | PDS foundation: integrate rsky-pds modules, DID hosting (did:web + did:plc), repo writes, MST, XRPC record endpoints | 2-3 weeks |
| **Sprint 2** | Firehose: emit (subscribeRepos) + consumer (WebSocket → Postgres index). AppView index wiring. | 1-2 weeks |
| **Sprint 3** | ATProto OAuth server (DPoP + PAR). Native post write path migration (composer → PDS → firehose → index). | 1-2 weeks |
| **Sprint 4** | AP server completion: finish Sprint A wiring gaps + HTTP Signature interop (activitypub-federation-rs, 2 Docker fixtures). | 1-2 weeks |
| **Sprint 5** | Integration: AP delivery worker reads from firehose-derived index. End-to-end dual-protocol test (one post → both networks). Conversation-coherence acceptance test. | 1 week |
| **Sprint 6+** | Feature work: import refinement, find-friends sharpening, broad AP OAuth linking (GoToSocial, Akkoma, PeerTube), widget-grid profile PDS migration. | Ongoing |

**Estimated timeline to 1.0 (dual-protocol + import + find-friends):** 6-10 weeks of focused sprint work, pending investigation sprint to validate rsky-pds integration feasibility against our specific axum + Postgres setup.

## Known Issues and Risks

| Risk | Severity | Mitigation |
|------|----------|------------|
| rsky-pds integration friction (different axum patterns, Postgres schema assumptions) | Medium | Sprint 1 starts with a spike: build a minimal PDS endpoint using rsky-pds modules in our binary. If integration is clean, proceed; if not, reassess build-vs-adapt. |
| HTTP Signature interop quirks across AP implementations | Medium | Use activitypub-federation-rs (Lemmy's library, production-tested across the fediverse). Two Docker integration fixtures (GoToSocial + Mastodon) as the gate. 5-7 day timebox. |
| PDS operational burden (key management, repo integrity, export SLAs) | High | Accept as the cost of "get the hard problem solved first." Document runbooks before launch. Monitor repo integrity with automated checks. |
| Firehose lag → entire product lag (firehose is systemic, not per-instance) | Medium | Read-after-write compensation for the native-post path (optimistic update + firehose confirmation). Lag monitoring with alerts. |
| Broad AP OAuth linking scope creep | Low | Each platform is additive (new module in `oauth/`). Ship Mastodon + Bluesky first, add others incrementally. |
| Custom lexicon freeze-gate discipline | Low | Consume-only for 1.0. Defer publish to post-1.0 with versioned schemas + compat policy. |

## References

- **rsky-pds** (PDS reference, Apache-2.0): https://github.com/blacksky-algorithms/rsky
- **atrium-rs** (ATProto Rust libraries, MIT): https://github.com/atrium-rs/atrium
- **activitypub-federation-rs** (Lemmy's AP library, MIT/Apache): https://github.com/LemmyNet/lemmy-federation
- **AT Protocol specs**: https://atproto.com/specs
- **ActivityPub spec (W3C)**: https://www.w3.org/TR/activitypub/
- **Party-mode discussion transcript** (this decision's origin): 4 rounds, Winston/John/Mary/Amelia, July 2026
- **v1 architecture (archived)**: `docs/archives/architecture-v1.md`
- **v2.0 proposal docx (Rob's input)**: "Bytescape Protocol Choice" framework document