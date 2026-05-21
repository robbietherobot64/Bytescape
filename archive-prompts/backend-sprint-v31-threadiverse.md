# Backend Sprint v31 — Threadiverse Integration (Track A)

**Priority:** HIGH — First feature sprint after v30 stabilization  
**Depends on:** Sprint v30 complete (all items verified)  
**Estimated effort:** Large (5 tasks)  
**Goal:** Enable users to subscribe to fediverse communities (`!community@instance`) and browse their posts via the unified AP reader.

---

## Mission

Sprint v29 laid the identity-first architecture with a unified AP reader and subscription model. Sprint v30 paid down stabilization debt. Now v31 delivers the first feature: **Threadiverse** integration — subscribing to Lemmy/PieFed/mbin communities and viewing their content as `ForumPost` items in the unified feed.

**Key design decisions:**
- No separate per-platform connectors (v29 decommissioned those). All community access goes through the AP reader.
- `!community@instance` subscriptions use the existing `SUBSCRIPTIONS_TABLE`. The AP reader fetches the community's `outbox` endpoint instead of a user's timeline.
- `ForumPost` and `ForumComment` `ApContentKind` variants already exist in the codebase (verified in `reader.rs` and `models/mod.rs`).

---

## Task B31-1: Subscription-Based Community Outbox Fetch 🔴 CRITICAL

When a user subscribes to `!community@instance`, the AP reader should fetch the community's ActivityPub outbox and store posts as `BytescapeItem` records with `ap_kind: ForumPost`.

**Do:**
1. Extend the subscription resolution flow in `activitypub/reader.rs` to detect `!community` syntax (prefixed with `!`).
2. When resolving a `!community@instance` subscription, fetch the actor object, then fetch its `outbox` endpoint.
3. Parse outbox entries (collection pages) and create `BytescapeItem` records with:
   - `source: Source::ActivityPub`
   - `ap_kind: ApContentKind::ForumPost` or `ApContentKind::ForumComment`
   - `community_id`: set to the actor ID
   - `community_name`: set to the actor's `preferredUsername`
4. Handle pagination — fetch the first page (up to 50 items) per subscription on each refresh.
5. Store the last-fetched page cursor on the subscription record to enable incremental sync.
6. Add a `last_fetched_at` timestamp to subscription metadata.

**Verification:** After subscribing to `!technology@lemmy.world`, the `bytescape_items` table contains ForumPost entries with correct `community_id` and `community_name`.

---

## Task B31-2: ForumPost Feed Aggregation 🟡

The unified feed should include `ForumPost` items alongside other content types, with proper content-kind filtering.

**Do:**
1. In `commands/feed_aggregation.rs`, add a feed source for subscribed communities. For each `!`-prefixed subscription, call the outbox fetch (B31-1).
2. Add `ForumPost` to the content-kind filter options. The existing `content_classification_feed_entry` function should handle it.
3. Ensure items from community subscriptions appear in the "All" and "Groups" feed tabs.
4. Deduplicate — if the same post appears in multiple subscriptions (cross-posted), keep one.

**Verification:** The unified feed shows ForumPost items when "All" tab is selected. Filtering by content kind works.

---

## Task B31-3: Upvote/Downvote Support 🟡

Allow users to interact with ForumPost items through upvote/downvote actions, federated via AP.

**Do:**
1. Create a new command `vote_forum_post(item_id: String, vote_type: String)` where `vote_type` is `"up"` or `"down"`.
2. For upvotes: send an AP `Like` activity to the community's outbox/inbox.
3. For downvotes: send an AP `Dislike` activity (or a custom `Vote` activity with `-1` value — research what the target platform supports).
4. Track the user's vote on each item locally (store in redb or inline on `BytescapeItem`).
5. Expose `upvote_count` and `downvote_count` on `BytescapeItem` for the frontend.
6. Handle toggling: if user already upvoted and clicks upvote again, undo (`Undo` activity).

**Verification:** Upvoting a ForumPost increments the count, and the activity is visible on the remote instance.

---

## Task B31-4: Community Subscription List 🟢

Provide a Tauri command for the frontend to list all subscribed communities with metadata.

**Do:**
1. Create `list_community_subscriptions()` that queries `SUBSCRIPTIONS_TABLE` for all `!`-prefixed subscriptions.
2. Return: community name, instance domain, post count in vault, last fetched timestamp, follow status.
3. Filter out non-community (user/@) subscriptions — those are handled by the existing feed system.

**Verification:** Frontend can call `list_community_subscriptions` and receive structured community data.

---

## Task B31-5: Community Discovery 🟢

Enable users to discover and subscribe to communities by handle.

**Do:**
1. Create `resolve_community_handle(handle: String)` — given `!community@instance`, resolve via WebFinger to find the actor.
2. Return community metadata: name, description, icon URL, post count (if exposed by instance).
3. On successful resolution, store as a subscription.

**Verification:** `resolve_community_handle("!technology@lemmy.world")` returns community metadata.

---

## Verification Checklist

- [ ] `cargo check` passes with zero errors and zero warnings
- [ ] `cargo test` — all tests still pass
- [ ] `npx tsc --noEmit` passes with zero errors
- [ ] `pnpm test` — all 289 frontend tests pass
- [ ] Subscribing to `!community@instance` creates ForumPost items in the vault
- [ ] ForumPost items appear in the unified feed
- [ ] Upvote/downvote on ForumPost works and federates
- [ ] Community subscription list returns correct metadata
- [ ] Community handle resolution works via WebFinger
