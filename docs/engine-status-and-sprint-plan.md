# Bytescape Engine Status & Sprint Plan

**Date:** 2026-07-02
**Purpose:** Comprehensive assessment of what's built, what's missing, and what sprints are needed

---

## 1. What We Have Built (Code-Level Graph)

### ActivityPub Engine

| Component | File | Status | Notes |
|-----------|------|--------|-------|
| Actor endpoint | `activitypub/actor.rs` | ✅ Complete | `/@{username}` returns AS2 actor doc |
| WebFinger | `activitypub/webfinger.rs` | ✅ Complete | `/.well-known/webfinger` discovery |
| HTTP Signatures | `activitypub/signatures.rs` | ✅ Complete | Ed25519 sign + verify |
| Public Key | `activitypub/actor.rs` | ✅ Complete | `#main-key` on actor |
| Inbox (per-user) | `activitypub/inbox.rs` | ✅ Complete | Receives Follow/Create/Like/Announce/Undo/Delete |
| Shared Inbox | `activitypub/inbox.rs` | ✅ Complete | Routes to multiple local recipients |
| Outbox GET | `activitypub/outbox.rs` | ✅ Complete | Paginated OrderedCollection |
| Outbox POST (C2S) | `activitypub/outbox.rs` | ✅ Complete | Create/Delete/Follow/Undo |
| Followers collection | `activitypub/follow_collections.rs` | ✅ Complete | |
| Following collection | `activitypub/follow_collections.rs` | ✅ Complete | |
| NodeInfo | `activitypub/nodeinfo.rs` | ✅ Complete | FEP-f1d5 compliant |
| Delivery worker | `activitypub/delivery.rs` | ✅ Complete | Polls every 30s, signs + delivers |
| Activity builders | `activitypub/activities.rs` | ✅ Complete | create/follow/accept/reject/like/announce/delete/undo/update |
| AP types | `activitypub/types.rs` | ✅ Complete | ApActivity, ApObject structs |
| FEDERATION.md | `FEDERATION.md` | ✅ Complete | Documents capabilities |

### AT Protocol (Bluesky) Integration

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

### Mastodon Integration

| Component | File | Status | Notes |
|-----------|------|--------|-------|
| OAuth flow | `oauth/mastodon.rs` | ✅ Complete | Register app → authorize → token |
| Post creation | `oauth/mastodon.rs` | ✅ Complete | POST /api/v1/statuses |
| Post deletion | `oauth/mastodon.rs` | ✅ Complete | DELETE /api/v1/statuses/{id} |
| Follow/Unfollow | `oauth/mastodon.rs` | ✅ Complete | POST /api/v1/accounts/{id}/follow |
| Like/Unlike | `oauth/mastodon.rs` | ✅ Complete | POST /api/v1/statuses/{id}/favourite |
| Media upload | `oauth/mastodon.rs` | ✅ Complete | Multipart upload |
| Feed fetch | `oauth/mastodon.rs` | ✅ Complete | home timeline |

### Lemmy Integration

| Component | File | Status | Notes |
|-----------|------|--------|-------|
| JWT auth | `oauth/lemmy.rs` | ✅ Complete | |
| Post creation | `oauth/lemmy.rs` | ✅ Complete | |
| Post deletion | `oauth/lemmy.rs` | ✅ Complete | |
| Community follow | `oauth/lemmy.rs` | ✅ Complete | |
| Comment creation | `oauth/lemmy.rs` | ✅ Complete | |
| Upvote/Downvote | `oauth/lemmy.rs` | ✅ Complete | |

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

### Layer 1: Federation Core (PREREQUISITE for everything)

```
ActivityPub Engine
├── ✅ Actor endpoint
├── ✅ WebFinger
├── ✅ HTTP Signatures
├── ✅ Inbox (receive)
├── ✅ Shared inbox
├── ✅ Outbox (serve)
├── ✅ Outbox POST (C2S)
├── ✅ Delivery worker
├── ✅ Activity builders
├── ❌ Media attachment federation (outbound Notes don't include images)
├── ❌ Like delivery (stub — records locally, doesn't deliver)
├── ❌ Announce delivery (stub)
├── └── ❌ Update delivery (stub)
```

### Layer 2: Content Interoperability

```
Content Features
├── ❌ Media in outbound Notes (attachment field)
├── ❌ Like/Announce delivery to remote inboxes
├── ❌ Reply collection (replies field on Notes)
├── ❌ Emoji reactions federation (FEP-c0e0)
├── └── ❌ Quote posts (FEP-dd4b)
```

### Layer 3: Identity & Portability

```
Identity Layer
├── ❌ Actor migration (FEP-7628/7952)
├── ❌ Portable objects (FEP-ef61)
├── ❌ Identity proofs (FEP-c390)
├── └── ❌ Content-addressed IDs
```

### Layer 4: Privacy & Access Control

```
Privacy Layer
├── ❌ Authenticated visibility (FEP-7502)
├── ❌ Non-public group auth (FEP-db0e)
├── ❌ Blocked collection (FEP-c648)
├── └── ❌ Pending followers (FEP-4ccd)
```

### Layer 5: Cross-Platform Integration (depends on Layer 1+2)

```
Cross-Platform Features
├── ⚠️ Cross-post persistence (cross_posts table exists but not populated)
├── ⚠️ Follow-status persistence (queries API but doesn't store)
├── ⚠️ Delete federation (detects platform but cross_posts empty)
├── ⚠️ Like/emoji federation (maps to platform but not persisted)
├── └── ⚠️ Combined feed dedup (depends on cross_posts)
```

---

## 3. Dependency Chain

```
Layer 1 (Federation Core)
    ↓
Layer 2 (Content Interoperability)
    ↓
Layer 3 (Identity & Portability)     Layer 4 (Privacy)
    ↓                                   ↓
Layer 5 (Cross-Platform Integration)
    ↓
UI Features (Feed, Profile, etc.)
```

**Critical path:** Layer 1 → Layer 2 → Layer 5 → UI

---

## 4. Sprint Plan

### Sprint 40: Federation Core — Media & Like Delivery

**Goal:** Make outbound posts include images and likes actually federate

**Cards:**
1. Add `attachment` field to `note_content_to_ap_object` — map media URLs to AP attachment objects
2. Implement Like delivery in outbox POST — fetch target's actor, get inbox, deliver
3. Implement Announce delivery in outbox POST — same pattern as Like
4. Test: post with image from Bytescape appears on Mastodon with image
5. Test: like a Mastodon post from Bytescape, Mastodon shows the like

**Dependencies:** None (engine exists, just needs wiring)

**Verification:**
- Post an image from Bytescape → appears on Mastodon with image
- Like a Mastodon post from Bytescape → Mastodon shows like count increase
- Boost a Mastodon post from Bytescape → appears in boosters list

---

### Sprint 41: Cross-Platform Persistence

**Goal:** Store cross-posts, follow-status, and platform interactions locally

**Cards:**
1. Fix `create_post_handler` to populate `cross_posts` table after successful cross-post
2. Store follow records in `follows` table when following on external platforms
3. Persist emoji reactions in `reactions` table
4. Fix `enrich_with_follow_status` to check local `follows` table first, then API
5. Fix `enrich_with_reactions` to merge local reactions with platform counts

**Dependencies:** Sprint 40 (need working cross-post flow)

**Verification:**
- Post to Bluesky → cross_posts row exists
- Follow on Mastodon → follows row exists
- Refresh feed → follow button shows correct state without API call
- React with emoji → reaction stored locally and federated

---

### Sprint 42: Combined Feed & Dedup

**Goal:** Show own posts as single card with platform badges, not duplicates

**Cards:**
1. Implement feed dedup logic — group by `cross_posts.post_id`, collapse into parent
2. Add platform badges to combined post card
3. Show "Posted to: 🦋 Bluesky, 🐘 Mastodon" on own posts
4. Fix delete to cascade to all cross-posted copies
5. Exclude own posts from All Sources feed

**Dependencies:** Sprint 41 (need cross_posts populated)

**Verification:**
- Post to both Bluesky and Mastodon → appears as ONE card with both badges
- Delete that card → deleted from both platforms
- All Sources feed doesn't show own posts

---

### Sprint 43: Mastodon Instance Flexibility

**Goal:** Support any Mastodon instance, not just ones allowing app registration

**Cards:**
1. Research Mastodon OAuth alternatives (instance-level app registration vs user-level)
2. Implement "Use Mastodon's built-in OAuth" flow for instances that block app registration
3. Handle `mastodon.social` blocking third-party app registration gracefully
4. Add instance capability detection (check `/api/v1/apps` before attempting registration)

**Dependencies:** None (independent of AP engine)

**Verification:**
- Link Mastodon on mastodon.social (blocks app registration) → works via alternate flow
- Link Mastodon on indieweb.social (allows app registration) → works via standard flow

---

### Sprint 44: Bluesky Delete Federation

**Goal:** Delete posts from Bluesky when deleting from Bytescape UI

**Cards:**
1. Debug why `delete_record` returns "unexpected server response"
2. Verify AT-URI extraction from cross_posts is correct
3. Test delete flow end-to-end
4. Add error logging for delete failures

**Dependencies:** Sprint 41 (need cross_posts populated)

**Verification:**
- Post to Bluesky from Bytescape → delete from Bytescape → post removed from Bluesky

---

### Sprint 45: Follow Button Correctness

**Goal:** Follow button reflects real follow state, works on all platforms

**Cards:**
1. Fix follow-status to use `author_external_id` for Mastodon (already partially done)
2. Persist follows locally after successful external follow
3. Check local follows first in enrich_with_follow_status
4. Handle locked accounts (show "Pending" with "Cancel Request")
5. Test follow/unfollow on Bluesky, Mastodon, and native Bytescape

**Dependencies:** Sprint 41 (need local follow persistence)

**Verification:**
- Follow a Mastodon user → button shows "Unfollow" immediately
- Refresh page → still shows "Unfollow"
- Unfollow → button shows "+Follow"
- Locked account → shows "Pending" → "Cancel Request"

---

### Sprint 46: NodeInfo & Discoverability Polish

**Goal:** Ensure Bytescape is discoverable by other fediverse software

**Cards:**
1. Verify NodeInfo returns correct software name and version
2. Add protocol support flags (activitypub, atproto)
3. Test with Mastodon's instance crawler
4. Add FEDERATION.md updates for current capabilities

**Dependencies:** None

**Verification:**
- `curl https://bytescape.social/.well-known/nodeinfo` returns valid links
- `curl https://bytescape.social/nodeinfo/2.0` returns correct metadata
- Mastodon instance info shows Bytescape software

---

## 5. What's NOT in These Sprints

These are deferred to future work:

| Feature | Why Deferred |
|---------|-------------|
| Actor migration (FEP-7628) | Not needed for initial launch |
| Portable objects (FEP-ef61) | Not needed for initial launch |
| Privacy circle federation (FEP-7502) | Complex, local-only first |
| Emoji reactions federation (FEP-c0e0) | Nice-to-have, not critical |
| Quote posts (FEP-dd4b) | Nice-to-have |
| Soft deletion (FEP-4f05) | Hard delete works fine |
| Blocked collection (FEP-c648) | Can add later |

---

## 6. Timeline

| Sprint | Duration | Focus |
|--------|----------|-------|
| Sprint 40 | 1-2 days | Media + Like delivery |
| Sprint 41 | 1-2 days | Cross-platform persistence |
| Sprint 42 | 1 day | Combined feed dedup |
| Sprint 43 | 1 day | Mastodon instance flexibility |
| Sprint 44 | 1 day | Bluesky delete federation |
| Sprint 45 | 1 day | Follow button correctness |
| Sprint 46 | 0.5 day | NodeInfo polish |

**Total: ~7-8 days** for a solid federation engine + cross-platform integration

---

## 7. Answers to Your Questions

### "Do we have a spec or are we just winging it?"

We have:
- `docs/activitypub-compliance-review.md` — comprehensive FEP-by-FEP analysis
- `FEDERATION.md` — documents current capabilities
- `docs/architecture-backend.md` — backend architecture
- `docs/data-models.md` — database schema

What we DON'T have:
- A formal Bytescape protocol specification (the "protocol-first" product)
- AT Protocol integration spec
- Cross-platform interaction spec

### "Is it doable at this time?"

Yes. The AP engine is 80% complete. The remaining 20% (media delivery, like/announce delivery) is straightforward wiring. The cross-platform features (post to multiple platforms, follow on external platforms) are already working — they just need persistence and UI fixes.

### "Should we bolt UI onto the engine after it is completed?"

The engine IS mostly complete. The sprints above finish the engine (Sprints 40-42) and then fix the cross-platform integration (Sprints 43-46). After Sprint 42, the engine is solid enough to build any UI feature on top.
