# Sprint 36: Combined Posts in Feed

## Target scope
Backend (feed.rs, posts.rs, cross_posts.rs) + Frontend (PostCard.tsx, api.ts types)

## Background context

When a user cross-posts from Bytescape to Mastodon + Bluesky, three posts appear in their "All Sources" feed: the local Bytescape post, the Mastodon copy, and the Bluesky copy. The user wants ONE combined card with platform badges.

Additionally, per user spec: "don't show our own posts in our own feed." Own posts appear on the profile only. The All Sources feed shows external platform timelines, with cross-posted copies from the user themselves collapsed into a single card with source labels.

## Constraints from Memory

- `cross_posts` table already exists (migration 036) with: id, post_id, user_id, platform, external_url, created_at
- `cross_posts` stores `external_url` but deletes need the raw platform post ID — adding `external_id` column
- The `.tab-bar-left` must always be exactly 280px wide
- External platform posts have `reaction_counts: null` from the API; frontend must merge native likes_count with DB-stored reactions
- Downvote is mutually exclusive with all other positive votes

## Required changes

### 1. Migration 037: Add `external_id` column to `cross_posts`

File: `bytescape-server/migrations/037_cross_posts_external_id.sql`
```sql
ALTER TABLE cross_posts ADD COLUMN IF NOT EXISTS external_id TEXT;
ALTER TABLE cross_posts ADD COLUMN IF NOT EXISTS external_handle TEXT;
```
- `external_id`: the raw platform post ID (Mastodon status ID, Bluesky AT-URI, or rkey)
- `external_handle`: the author handle on the external platform (for dedup matching against timeline posts)

### 2. Update `CrossPostRow` to include new columns

File: `bytescape-server/src/db/cross_posts.rs`
- Add `external_id: Option<String>` and `external_handle: Option<String>` fields
- Update `create()` to accept and bind these new params
- Add `find_by_user_and_external_handle()` query for dedup matching

### 3. Store `external_id` and `external_handle` when cross-posting

File: `bytescape-server/src/api/posts.rs` (create_post_handler)
- After successful Mastodon cross-post: store `external_id = status_id` (extract from response), `external_handle = "@user@instance"`
- After successful Bluesky cross-post: store `external_id = at_uri` (full AT-URI), `external_handle = "@handle.bsky.social"`
- Update `CrossPostRow::create()` calls to pass new params

### 4. Exclude user's own cross-posted copies from the aggregated feed

File: `bytescape-server/src/api/feed.rs` (aggregated_feed)
- After fetching Bluesky/Mastodon timelines, query `cross_posts` for this user
- For each external post in the timeline, check if `external_id` or `external_handle` matches a `cross_posts` entry owned by this user
- If match: skip adding it to `all_posts` (it's a duplicate of the local Bytescape post)
- This preserves OTHER users' posts, only skips the viewer's own cross-posted copies

### 5. Add `cross_posts` array to FeedPost response

File: `bytescape-server/src/api/feed.rs`
- Add `cross_posts: Vec<CrossPostBadge>` to `FeedPost` struct
- `CrossPostBadge { platform: String, external_url: String, ok: bool }`
- For local Bytescape posts, query `cross_posts` table and populate the array
- For external posts, leave empty

### 6. Frontend: render combined card with platform badges

File: `bytescape-frontend/src/components/PostCard.tsx`
- If `post.cross_posts` is non-empty, render platform badges next to the source badge:
  - 🐘 Mastodon (clickable link to external_url)
  - 🦋 Bluesky (clickable link to external_url)
- These badges indicate "also posted to" — no separate cards rendered

### 7. Exclude own posts from All Sources feed (profile only)

File: `bytescape-server/src/api/feed.rs` (aggregated_feed)
- Exclude any post where `post.is_own == Some(true)` from the feed response
- Own posts are viewable only on the profile page

## Files to modify

| File | Changes |
|------|---------|
| `migrations/037_cross_posts_external_id.sql` | New migration: add external_id, external_handle columns |
| `src/db/cross_posts.rs` | Add fields to struct, update create(), add find_by_user_and_external_handle() |
| `src/api/posts.rs` | Store external_id and external_handle in cross_posts on create |
| `src/api/feed.rs` | Dedup own cross-posts from timelines, add cross_posts to FeedPost, exclude own posts from feed |
| `src/api/profile.rs` | Ensure own posts still show on profile with cross_posts badges |
| `frontend/src/components/PostCard.tsx` | Render cross_posts badges |
| `frontend/src/utils/api.ts` | Add cross_posts field to FeedPost type |

## Verification

1. `cargo build` passes
2. `cargo test` — all existing tests + new unit test for cross_posts dedup
3. `cargo clippy` clean
4. `npm run build` passes
5. Manual test: post to Bytescape + Mastodon + Bluesky, verify feed shows ONE card with both badges
6. Manual test: own posts do NOT appear in All Sources feed
7. Manual test: own posts DO appear on profile with badges

## Boundaries

- Do NOT change the cross-post creation logic (leave create_post_handler flow as-is)
- Do NOT modify the delete handler (Sprint 37)
- Do NOT modify the follow button (Sprint 38)
- Do NOT touch emoji reactions or comment system

## Post-sprint handoff

After completion, update ROADMAP.md: Sprint 36 done — combined posts in feed.