# Bytescape Engine Status & Sprint Plan

**Date:** 2026-07-31 (updated after AP Subtraction)
**Purpose:** Comprehensive assessment of what's built, what's missing, and what sprints are needed

---

## 1. What We Have Built (Code-Level Graph)

### AT Protocol PDS

| Component | File | Status | Notes |
|-----------|------|--------|-------|
| SqlxPostgresStorage | `pds/storage.rs` | ✅ Complete | Implements RepoStorage + ReadableBlockstore against Postgres |
| Account management | `pds/accounts.rs` | ✅ Complete | createAccount generates secp256k1 keypair, creates did:web DID |
| XRPC record CRUD | `pds/xrpc.rs` | ✅ Complete | createRecord, getRecord, listRecords, putRecord, deleteRecord |
| DID document hosting | `pds/did.rs` | ✅ Complete | Instance + per-user DID documents with real secp256k1 keys |
| Firehose emit | `pds/firehose.rs` | ✅ Complete | createRecord/putRecord/deleteRecord emit events to pds_firehose_seq |
| subscribeRepos WebSocket | `pds/subscribe.rs` | ✅ Complete | GET /xrpc/com.atproto.sync.subscribeRepos with cursor support |
| ATProto OAuth server | `pds/oauth.rs` | ✅ Complete | DPoP + PAR, token endpoint, refresh rotation |
| Firehose consumer | `pds/consumer.rs` | ✅ Complete | Background task polls pds_firehose_seq, decodes CAR blocks, writes to pds_indexed_records |

### Mastodon Integration (Open Web Client)

| Component | File | Status | Notes |
|-----------|------|--------|-------|
| OAuth flow | `oauth/mastodon.rs` | ✅ Complete | Register app → authorize → token |
| Post creation | `oauth/mastodon.rs` | ✅ Complete | POST /api/v1/statuses |
| Post deletion | `oauth/mastodon.rs` | ✅ Complete | DELETE /api/v1/statuses/{id} |
| Follow/Unfollow | `oauth/mastodon.rs` | ✅ Complete | POST /api/v1/accounts/{id}/follow |
| Like/Unlike | `oauth/mastodon.rs` | ✅ Complete | POST /api/v1/statuses/{id}/favourite |
| Media upload | `oauth/mastodon.rs` | ✅ Complete | Multipart upload |
| Feed fetch | `oauth/mastodon.rs` | ✅ Complete | home timeline |

### Bluesky Integration (AT Protocol Client)

| Component | File | Status | Notes |
|-----------|------|--------|-------|
| App password auth | `oauth/bluesky.rs` | ✅ Complete | create_session |
| Post creation | `oauth/bluesky.rs` | ✅ Complete | create_record |
| Post deletion | `oauth/bluesky.rs` | ✅ Complete | delete_record |
| Follow/Unfollow | `oauth/bluesky.rs` | ✅ Complete | createRecord/deleteRecord |
| Like/Unlike | `oauth/bluesky.rs` | ✅ Complete | like/deleteLike |
| Reply | `oauth/bluesky.rs` | ✅ Complete | create_reply with CID fetch |
| Media upload | `oauth/bluesky.rs` | ✅ Complete | Blob upload + compression |
| Feed fetch | `oauth/bluesky.rs` | ✅ Complete | getTimeline |

### Cross-Platform Features

| Component | File | Status | Notes |
|-----------|------|--------|-------|
| Cross-post API | `api/posts.rs` | ✅ Complete | POST /api/posts/create |
| Cross-post tracking | `db/cross_posts.rs` | ✅ Complete | Table exists, CRUD exists |
| Delete federation | `api/posts.rs` | ⚠️ Partial | Detects platform, but cross_posts empty |
| Follow-status | `api/feed.rs` | ⚠️ Partial | Queries external API, not persisted |
| Emoji federation | `api/feed.rs` | ⚠️ Partial | Maps to platform actions, not persisted |

---

## 2. What's Missing (Dependency Graph)

### Layer 1: PDS Core (COMPLETED)

```
AT Protocol PDS
├── ✅ SqlxPostgresStorage
├── ✅ Account management
├── ✅ XRPC record CRUD
├── ✅ DID document hosting
├── ✅ Firehose emit
├── ✅ subscribeRepos WebSocket
├── ✅ ATProto OAuth server
└── ✅ Firehose consumer
```

### Layer 2: AppView Features

```
AppView Features
├── ✅ Import system (Facebook/Instagram/Threads)
├── ✅ Social graph matching
├── ✅ Feed aggregation
├── ✅ Profile system (widget grid)
├── ⚠️ Cross-post persistence (cross_posts table exists but not populated)
├── ⚠️ Follow-status persistence (queries API but doesn't store)
├── ⚠️ Delete federation (detects platform but cross_posts empty)
├── ⚠️ Like/emoji federation (maps to platform but not persisted)
└── ⚠️ Combined feed dedup (depends on cross_posts)
```

### Layer 3: Platform Integration

```
Platform Integration
├── ✅ Bluesky OAuth
├── ✅ Mastodon OAuth
├── ⚠️ Mastodon instance flexibility (some instances block app registration)
└── ⚠️ Bluesky delete federation (debug needed)
```

---

## 3. Dependency Chain

```
Layer 1 (PDS Core)
    ↓
Layer 2 (AppView Features)
    ↓
Layer 3 (Platform Integration)
    ↓
UI Features (Feed, Profile, etc.)
```

**Critical path:** Layer 1 → Layer 2 → Layer 3 → UI

---

## 4. Sprint Plan

### Sprint 10: Mobile Feed Polish

**Goal:** Polish mobile feed experience with Popular/New filter and mobile tweaks

**Cards:**
1. Add Popular/New filter to mobile feed
2. Implement mobile-specific layout tweaks
3. Add YouTube embeds support
4. Implement PostCard menu actions (mute/follow/report)
5. General feed polish pass

**Dependencies:** None

**Verification:**
- Mobile feed shows Popular/New filter
- YouTube videos embed correctly
- PostCard menu actions work on mobile
- Feed looks polished on all screen sizes

---

### Sprint 11: Cross-Platform Persistence

**Goal:** Store cross-posts, follow-status, and platform interactions locally

**Cards:**
1. Fix `create_post_handler` to populate `cross_posts` table after successful cross-post
2. Store follow records in `follows` table when following on external platforms
3. Persist emoji reactions in `reactions` table
4. Fix `enrich_with_follow_status` to check local `follows` table first, then API
5. Fix `enrich_with_reactions` to merge local reactions with platform counts

**Dependencies:** None

**Verification:**
- Post to Bluesky → cross_posts row exists
- Follow on Mastodon → follows row exists
- Refresh feed → follow button shows correct state without API call
- React with emoji → reaction stored locally

---

### Sprint 12: Combined Feed & Dedup

**Goal:** Show own posts as single card with platform badges, not duplicates

**Cards:**
1. Implement feed dedup logic — group by `cross_posts.post_id`, collapse into parent
2. Add platform badges to combined post card
3. Show "Posted to: 🦋 Bluesky, 🐘 Mastodon" on own posts
4. Fix delete to cascade to all cross-posted copies
5. Exclude own posts from All Sources feed

**Dependencies:** Sprint 11 (need cross_posts populated)

**Verification:**
- Post to both Bluesky and Mastodon → appears as ONE card with both badges
- Delete that card → deleted from both platforms
- All Sources feed doesn't show own posts

---

### Sprint 13: Mastodon Instance Flexibility

**Goal:** Support any Mastodon instance, not just ones allowing app registration

**Cards:**
1. Research Mastodon OAuth alternatives (instance-level app registration vs user-level)
2. Implement "Use Mastodon's built-in OAuth" flow for instances that block app registration
3. Handle `mastodon.social` blocking third-party app registration gracefully
4. Add instance capability detection (check `/api/v1/apps` before attempting registration)

**Dependencies:** None (independent of PDS)

**Verification:**
- Link Mastodon on mastodon.social (blocks app registration) → works via alternate flow
- Link Mastodon on indieweb.social (allows app registration) → works via standard flow

---

### Sprint 14: Bluesky Delete Federation

**Goal:** Delete posts from Bluesky when deleting from Bytescape UI

**Cards:**
1. Debug why `delete_record` returns "unexpected server response"
2. Verify AT-URI extraction from cross_posts is correct
3. Test delete flow end-to-end
4. Add error logging for delete failures

**Dependencies:** Sprint 11 (need cross_posts populated)

**Verification:**
- Post to Bluesky from Bytescape → delete from Bytescape → post removed from Bluesky

---

### Sprint 15: Follow Button Correctness

**Goal:** Follow button reflects real follow state, works on all platforms

**Cards:**
1. Fix follow-status to use `author_external_id` for Mastodon (already partially done)
2. Persist follows locally after successful external follow
3. Check local follows first in enrich_with_follow_status
4. Handle locked accounts (show "Pending" with "Cancel Request")
5. Test follow/unfollow on Bluesky, Mastodon, and native Bytescape

**Dependencies:** Sprint 11 (need local follow persistence)

**Verification:**
- Follow a Mastodon user → button shows "Unfollow" immediately
- Refresh page → still shows "Unfollow"
- Unfollow → button shows "+Follow"
- Locked account → shows "Pending" → "Cancel Request"

---

## 5. What's NOT in These Sprints

These are deferred to future work:

| Feature | Why Deferred |
|---------|-------------|
| PDS account migration (repo export as CAR) | Post-1.0 acceptable |
| Custom lexicons (`com.bytescape.*`) | Defer publish to post-1.0 with versioned schemas |
| E2EE DMs | Complex, separate decision (vodozemac) |
| URL routing migration | Tab-based works for now |
| CSS modularization | Functional, cosmetic |
| Algorithmic transparency | Document feed ranking signals post-launch |

---

## 6. Timeline

| Sprint | Duration | Focus |
|--------|----------|-------|
| Sprint 10 | 2-3 days | Mobile feed polish |
| Sprint 11 | 1-2 days | Cross-platform persistence |
| Sprint 12 | 1 day | Combined feed dedup |
| Sprint 13 | 1 day | Mastodon instance flexibility |
| Sprint 14 | 1 day | Bluesky delete federation |
| Sprint 15 | 1 day | Follow button correctness |

**Total: ~7-8 days** for a solid cross-platform integration + mobile polish

---

## 7. Answers to Your Questions

### "Do we have a spec or are we just winging it?"

We have:
- `docs/ap-subtraction-changelog.md` — documents what was removed
- `docs/architecture-backend.md` — backend architecture
- `docs/data-models.md` — database schema

What we DON'T have:
- A formal Bytescape protocol specification (the "protocol-first" product)
- Cross-platform interaction spec

### "Is it doable at this time?"

Yes. The PDS is complete. The AppView features (import, feed, profiles) are complete. The remaining work is cross-platform persistence and UI polish.

### "Should we bolt UI onto the engine after it is completed?"

The engine IS complete. The sprints above finish the cross-platform integration (Sprints 11-15) and polish the mobile experience (Sprint 10). After Sprint 15, the product is solid enough to launch.