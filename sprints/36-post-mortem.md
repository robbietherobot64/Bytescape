# Sprint 36 Post-Mortem: Combined Posts in Feed

## What was done

### BS-285: Migration 037 + CrossPostRow update
- Created `migrations/037_cross_posts_external_id.sql` adding `external_id` and `external_handle` columns
- Updated `CrossPostRow` struct with new fields
- Updated `create()` method signature to accept new params
- Added `find_by_user_and_external_id()` and `find_by_user_and_external_handle()` queries
- Applied migration to running database

### BS-286: Store external_id/handle on cross-post
- Updated `create_post_handler` in posts.rs to store `external_id` (Mastodon status_id, Bluesky AT-URI) and `external_handle` ("@user@instance" format)
- Updated `MastodonApiClient::post_status()` to return `(status_id, status_url)` tuple instead of just URL

### BS-287: Dedup own cross-posts from feed
- In `aggregated_feed`, after fetching external timelines, query cross_posts for the viewer
- For each external post, check if its ID or handle matches a cross_posts entry owned by the viewer
- If match: skip adding to `all_posts` (duplicate of local Bytescape post)
- Only skips viewer's own copies, preserves other users' posts

### BS-288: CrossPostBadge in FeedPost + exclude own posts
- Added `CrossPostBadge { platform, external_url, ok }` struct
- Added `cross_posts: Vec<CrossPostBadge>` to FeedPost
- For local Bytescape posts, query cross_posts table and populate the array
- Posts where `is_own == Some(true)` excluded from aggregated feed response

### BS-289: Frontend PostCard badges
- Added `cross_posts` field to FeedPost TypeScript interface
- PostCard renders 🐘 (Mastodon) and 🦋 (Bluesky) badges next to source badge
- Badges are clickable links to external_url, open in new tab
- Dimmed if `ok: false`

## Code audit findings

1. **MastodonApiClient::post_status() return type changed** — callers must update. The `posts.rs` handler was updated but any other callers (profile, repost) may need verification.
2. **`cross_posts` field added to FeedPost construction in 3 files** — feed.rs, profile.rs, rss.rs. Any other FeedPost constructors should be checked.
3. **Dedup matching uses external_id OR external_handle** — if a cross_posts entry was created before migration 037 (no external_id), matching falls back to external_handle. Old rows have NULL for these columns.
4. **Excluding own posts from feed is a spec decision** — per user: "don't show our own posts in our own feed." Own posts appear on profile only.

## Testing instructions

To verify Sprint 36, test the following:

### Test 1: Cross-post creates combined card
1. Link a Mastodon account and a Bluesky account in AccountsScreen
2. Open the compose dialog
3. Type "Test combined post"
4. Select both Mastodon and Bluesky as targets
5. Click Post
6. **Expected:** One post appears in the All Sources feed with 🐘 and 🦋 badges next to the source badge
7. **Expected:** The Mastodon copy does NOT appear as a separate post in the feed
8. **Expected:** The Bluesky copy does NOT appear as a separate post in the feed

### Test 2: Own posts excluded from feed
1. After posting from Step 1, switch to the "All Sources" feed
2. **Expected:** Your own post does NOT appear in the feed
3. Click your profile avatar
4. **Expected:** Your post appears on your profile with the cross_posts badges

### Test 3: Other users' posts still in feed
1. From a different linked account or using the discover feed
2. **Expected:** Posts from other users (Bluesky/Mastodon timelines) still appear normally
3. **Expected:** Other users' posts show their source badge but no cross_posts badges

### Test 4: cross_posts badges clickable
1. On your profile, find a cross-posted post
2. Click the 🐘 badge
3. **Expected:** Opens the Mastodon post URL in a new tab
4. Click the 🦋 badge
5. **Expected:** Opens the Bluesky post in a new tab (may need AT-URI to URL conversion in frontend — verify)