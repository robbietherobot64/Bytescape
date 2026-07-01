# Sprint 38 Post-Mortem: Follow Button

## What was done

### BS-294: Backend follow/unfollow endpoints (real-time)
- Added `follow_account`, `unfollow_account`, `search_accounts`, `get_relationships` to MastodonApiClient
- Added `follow_user`, `unfollow_user`, `resolve_handle`, `get_viewer_follows` to Bluesky client
- Added `follow_community`, `resolve_community_id`, `check_community_followed` to Lemmy client
- Rewrote `feed_follow` handler to use oauth module methods with proper status response
- Added `POST /api/feed/unfollow` endpoint
- Both endpoints return `{ status: "following" | "pending" | "none" }`
- Mastodon: handles `requested: true` for locked accounts (returns "pending")
- Bluesky: follows are immediate (no approval step)

### BS-295: Enrich feed with follow status
- Added `is_following` and `follow_pending` fields to FeedPost struct
- Added `enrich_with_follow_status` function that:
  - Batches Mastodon relationship queries (collects unique account IDs, one API call)
  - Fetches Bluesky viewer follows via getRelationships
  - Checks Lemmy community following status
  - Queries local follows table for Bytescape posts
- Updated all FeedPost construction sites (feed.rs, profile.rs, rss.rs)

### BS-296: Frontend stateful follow button
- Added `FollowButton` component with 3 states:
  - **Not following:** `+ Follow` (green border)
  - **Pending:** `Pending...` + `Cancel Request` button (unfollow on click)
  - **Following:** `Following` (muted gray) → click for optimistic unfollow
- Optimistic UI: button changes immediately, reverts on API error
- Loading state: disabled during API call
- Source normalization: strips `|instance` suffix from source
- Hidden on own posts (`is_own === true`)

## Code audit findings

1. **Mastodon relationship batching** — one API call with multiple IDs, reducing N+1 queries
2. **Bluesky follows are immediate** — no pending state for Bluesky posts
3. **Lemmy community follow** — checked via site response, may have latency
4. **Source normalization in frontend** — `"mastodon|indieweb.social"` → `"mastodon"` before calling backend
5. **Follow status from local DB** — for Bytescape posts, queries follows table (synced from platforms periodically)

## Testing instructions

### Test 1: Follow a Mastodon account
1. Open All Sources feed with linked Mastodon account
2. Find a post from someone you don't follow
3. Click `+ Follow`
4. **Expected:** Button immediately changes to "Following" (optimistic)
5. Refresh the feed
6. **Expected:** Button still shows "Following" (from enriched response)

### Test 2: Unfollow a Mastodon account
1. Find a post from someone you follow
2. Click "Following"
3. **Expected:** Button changes to "+ Follow" (optimistic unfollow)
4. Refresh feed
5. **Expected:** Button shows "+ Follow"

### Test 3: Follow a locked Mastodon account
1. Find a post from a locked Mastodon account (one with follow approval enabled)
2. Click `+ Follow`
3. **Expected:** Button shows "Pending..." with "Cancel Request"
4. Click "Cancel Request"
5. **Expected:** Button returns to "+ Follow"

### Test 4: Follow a Bluesky account
1. Find a Bluesky post
2. Click `+ Follow`
3. **Expected:** Button changes to "Following" (Bluesky follows are immediate)
4. Refresh feed — verify state persists

### Test 5: Own posts don't show follow button
1. Post a cross-post (appears on your profile)
2. Go to your profile
3. **Expected:** No follow button on your own posts

### Test 6: Feed loads with correct states
1. Open All Sources feed with linked accounts
2. **Expected:** Already-followed accounts show "Following"
3. **Expected:** Not-followed accounts show "+ Follow"
4. **Expected:** No visible lag (state from feed response, no per-post API call)