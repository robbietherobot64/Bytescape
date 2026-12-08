# Adversarial Code Review — Federation & Cross-Platform

**Date:** 2026-07-02
**Reviewer:** PM Agent (adversarial mode)
**Scope:** Line-by-line verification of ActivityPub, Bluesky, Mastodon, Lemmy integrations
**Method:** Read every critical file, cross-reference with database state, identify lies in documentation

---

## Executive Summary

The federation engine is **more complete than documented** — Sprint A actually delivered working delivery, Accept, and Create handlers. However, **critical stubs remain** that block real-world federation: Like inbound, Delete inbound, media in outbound Notes, and Like/Announce outbound.

Cross-platform integration (Bluesky/Mastodon/Lemmy) is **mostly functional** but has two critical gaps: follow-status queries external APIs without local caching (causing lag), and the cross_posts table is empty because posting was failing before recent fixes.

**Documentation was lying.** FEDERATION.md claimed "Partial" for Like and Announce, but they are **stubs** (log-only, no action taken). The compliance review's Priority 1 (Federation Core) was marked as "needed" but was actually **already done**.

---

## Findings by Component

### 1. ActivityPub Inbox (inbox.rs)

| Handler | Status | Evidence |
|---------|--------|----------|
| `handle_follow` | ✅ WORKS | Stores follower (line 50-51), builds Accept (line 55), enqueues delivery (line 60-66) |
| `handle_accept` | ✅ WORKS | Logs only — correct behavior (no local follow state to update for remote follows) |
| `handle_create` | ⚠️ PARTIAL | Stores post (line 111-122) but does NOT extract media attachments (no `attachment` field handling) |
| `handle_like` | ❌ STUB | Line 143-149: logs only, no favourite tracking, no count increment |
| `handle_announce` | ❌ STUB | Line 152-156: logs only, no boost tracking |
| `handle_undo` | ⚠️ PARTIAL | Undo(Follow) works (line 168-175), Undo(Like) falls through to no-op |
| `handle_delete` | ❌ STUB | Line 186-191: logs only, does NOT delete from database |

**Critical:** Receiving a Delete from Mastodon/Bluesky does NOT remove the post from Bytescape's database.

### 2. ActivityPub Outbox (outbox.rs)

| Handler | Status | Evidence |
|---------|--------|----------|
| GET /outbox | ✅ WORKS | Returns paginated OrderedCollection with Create(Note) activities |
| POST Create | ✅ WORKS | Stores post (line 160-177), builds Create activity (line 179-185), enqueues to ALL follower inboxes (line 188-192) |
| POST Delete | ✅ WORKS | Builds Delete(Tombstone) (line 205-208), enqueues to all follower inboxes (line 211-215) |
| POST Follow | ✅ WORKS | Builds Follow activity (line 222-224), enqueues (line 227-231), stores locally (line 233) |
| POST Undo(Follow) | ✅ WORKS | Builds Undo (line 240-242), enqueues (line 245-249), removes local follow (line 251) |
| POST Undo(Like) | ❌ STUB | Line 256-259: logs only |
| POST Like | ❌ STUB | Line 270-273: logs only |
| POST Announce | ❌ STUB | Line 270-273: logs only |
| POST Update | ❌ STUB | Line 270-273: logs only |

### 3. Delivery Worker (delivery.rs)

| Aspect | Status | Evidence |
|--------|--------|----------|
| Polling | ✅ WORKS | `tokio::time::sleep(Duration::from_secs(30))` (line 12) |
| HTTP Signing | ✅ WORKS | `signatures::signed_post(...)` (line 46) |
| Retry with backoff | ✅ WORKS | Exponential backoff: `60 * 2^retries` capped at 3600s (line 56) |
| Max retries | ✅ WORKS | `item.retries >= item.max_retries` check (line 23) |
| Error handling | ✅ WORKS | Marks failed, logs warnings |

### 4. Cross-Post Storage (posts.rs:195-201, 318-324)

| Aspect | Status | Evidence |
|--------|--------|----------|
| Bluesky storage | ✅ CODE EXISTS | `CrossPostRow::create(...)` called after successful post (line 195-201) |
| Mastodon storage | ✅ CODE EXISTS | `CrossPostRow::create(...)` called after successful post (line 318-324) |
| Database state | ❌ EMPTY | `SELECT COUNT(*) FROM cross_posts` returned 0 entries |

**Root cause:** cross_posts is empty because Mastodon posting was failing (📷 placeholder fix wasn't in the running binary) and Bluesky posting may have been failing before the app password fix. The code to store cross-posts exists and should work now that posting is fixed.

### 5. Follow-Status Pipeline (feed.rs)

| Component | Status | Evidence |
|-----------|--------|----------|
| `enrich_with_follow_status` | ⚠️ PARTIAL | Queries Mastodon relationships API (line 2301-2314), Bluesky follows (line 2325-2335), Lemmy community follows (line 2339-2349). Does NOT check local follows table. |
| `feed_follow_status` | ⚠️ PARTIAL | Checks local follows table (line 2240), but only matches by actor URL format. Mastodon/Bluesky follows are NOT stored locally by `feed_follow`. |
| `feed_follow` | ⚠️ PARTIAL | Calls external API (Mastodon follow_account, Bluesky follow_user, Lemmy follow_community) but does NOT store result in local follows table (except Bytescape local follows at line 2093-2094). |
| `profile.follow_user` | ✅ WORKS | Stores in follows table (line 1137-1144), enqueues AP Follow for remote users (line 1176-1190). |

**Root cause of follow-status lag:** `feed_follow` doesn't store Mastodon/Bluesky/Lemmy follows locally. `enrich_with_follow_status` queries external APIs on every feed load, causing 1-2s lag. The fix is to store follows locally when `feed_follow` succeeds.

### 6. Delete Handler (posts.rs:559-761)

| Post Type | Status | Evidence |
|-----------|--------|----------|
| Local Bytescape (UUID) | ✅ WORKS | Validates ownership (line 576), federates delete via cross_posts (line 585-642), enqueues AP Delete (line 652-668), deletes from DB (line 673-677) |
| Bluesky cached (at://) | ✅ WORKS | Extracts rkey (line 691), calls delete_record (line 693), deletes from cached_posts (line 701-705) |
| Mastodon cached (numeric) | ✅ WORKS | Calls delete_status (line 717), deletes from cached_posts (line 725-729) |
| Lemmy cached (lemmy:) | ✅ WORKS | Calls delete_post (line 741), deletes from cached_posts (line 749-753) |

### 7. Media Attachment Federation

| Direction | Status | Evidence |
|-----------|--------|----------|
| Inbound (receive) | ❌ MISSING | `handle_create` stores post but does NOT extract `attachment` field from incoming Note |
| Outbound (send) | ❌ MISSING | `note_content_to_ap_object` does NOT include `attachment` array in Note object |

---

## Documentation Lies

### FEDERATION.md (before update)

| Claim | Reality | Severity |
|-------|---------|----------|
| "Like: Partial" | Like is a **stub** (logs only, no action) | HIGH |
| "Announce: Partial" | Announce is a **stub** (logs only, no action) | HIGH |
| "Undo (Follow, Like): Working" | Undo(Follow) works, Undo(Like) is a **stub** | HIGH |
| "Media attachments on outbound posts are not yet federated" | ✅ This was accurate | N/A |

### activitypub-compliance-review.md (before update)

| Claim | Reality | Severity |
|-------|---------|----------|
| "Follow handler: Auto-accepts, logs Accept but doesn't deliver" | Accept IS delivered (enqueued to sender's inbox) | MEDIUM |
| "Create/Note: Posts created but not delivered to followers" | Posts ARE delivered to all follower inboxes | MEDIUM |
| "Outbox POST: Outbox is read-only stub" | Outbox POST Create/Delete/Follow all work | HIGH |
| Priority 1 (Federation Core) marked as "needed" | Already implemented in Sprint A | HIGH |

---

## Sprint Plan (Updated)

### Sprint 40: Federation Gaps (1-2 days)
**Goal:** Make Like/Announce/Delete inbound/outbound functional

1. **Like inbound** — Record favourite in a `post_likes` table, increment like count on post
2. **Delete inbound** — Delete post from database when receiving Delete activity
3. **Media in outbound Notes** — Add `attachment` array to Note object with image/video URLs
4. **Like outbound** — Send Like activity to source server when user clicks ❤️
5. **Announce outbound** — Send Announce activity when user boosts

### Sprint 41: Cross-Platform Persistence (1-2 days)
**Goal:** Fix follow-status lag and populate cross_posts table

1. **Store follows locally** — `feed_follow` stores Mastodon/Bluesky/Lemmy follows in local follows table
2. **Fix follow-status** — `enrich_with_follow_status` checks local follows FIRST, falls back to external API
3. **Verify cross_posts storage** — Test that posting to Bluesky/Mastodon populates cross_posts table
4. **Fix Mastodon instance flexibility** — Allow linking any instance, not just those with third-party app registration

### Sprint 42: Combined Feed (1 day)
**Goal:** Deduplicate cross-posted content

1. **Dedup logic** — Collapse viewer's own cross-posted copies into single card
2. **Source labels** — Show which platforms a post was shared to
3. **Own posts on profile** — Show only on profile, not in All Sources feed

### Sprint 43: Bluesky Delete Federation (0.5 day)
**Goal:** Fix Bluesky delete from Bytescape UI

1. **Verify AT-URI extraction** — Ensure rkey is correctly extracted from AT-URI
2. **Test delete_record** — Verify com.atproto.repo.deleteRecord works with correct parameters
3. **Error handling** — Show meaningful error if Bluesky delete fails

### Sprint 44: Follow Button Correctness (0.5 day)
**Goal:** Fix follow button state on feed posts

1. **Local follows for external platforms** — Store follows locally when following via feed_follow
2. **Instant state** — Include is_following in feed response (no API call needed)
3. **3-state button** — Follow → Pending → Following → Unfollow

---

## Critical Path

```
Sprint 40 (Federation Gaps)
    ↓
Sprint 41 (Cross-Platform Persistence)
    ↓
Sprint 42 (Combined Feed)
    ↓
Sprint 43 (Bluesky Delete) + Sprint 44 (Follow Button)
    ↓
Engine solid → Resume BMAD scenarios
```

**Total estimated time:** 4-5 days for engine completion

---

## Verification Commands

```bash
# Check database state
psql -U bytescape -d bytescape -c "SELECT COUNT(*) FROM cross_posts;"
psql -U bytescape -d bytescape -c "SELECT COUNT(*) FROM follows;"

# Check server logs for federation
tail -f /tmp/bytescape-server.log | grep -E "\[cross_post\]|\[FOLLOW\]|delivery_worker"

# Test ActivityPub endpoints
curl -s http://localhost:8080/@lovingisliving | jq .inbox
curl -s "http://localhost:8080/.well-known/webfinger?resource=acct:lovingisliving@localhost:8080" | jq
```
