# Sprint Review: Emoji Reactions & Mastodon Display Fixes

## What Was Built

### Emoji Reactions (Full Stack)
- **Per-post emoji voting**: 9 emojis (❤️👍🔥😄😂😮😢😡👎) each mapped to upvote/downvote
- **Platform integration**: Mastodon favourite/unfavourite, Bluesky like/unlike, Lemmy upvote/downvote/neutral
- **Local DB persistence**: `reactions` table with per-emoji counts, one reaction per user per post
- **Toggle/remove**: Clicking the same emoji again unfavourites/unlikes and removes the reaction
- **Inline counts**: Main button shows current emoji with count + badges for other reacted emojis

### Fixes Applied
- **Mastodon double `@@`**: backend `format_handle` already added `@`, then `normalize_mastodon_post` added another `@` — removed the extra wrap
- **Broken profile URLs**: `app.tsx` `split('@')` got empty first element when handle started with `@` — added `.filter(Boolean)`
- **Bluesky like fail**: `post.id` was CID (`bafy...`) but Bluesky `like_post` needs full AT URI (`at://did:...`) — changed `normalize_bluesky_post` to store URI as `id`
- **Mastodon POST vs GET**: `MastodonApiClient::api_call()` used `.get()` for everything — favourite/unfavourite need POST. Added `post_api_call()`.
- **Mastodon remote ID 404**: Status IDs from remote instances don't exist on user's instance. Added `resolve_status_id()` via search API with `resolve=true` fallback.
- **Local counts not updating**: Frontend never updated `post.reaction_counts` after reaction. Added `localCounts` state with optimistic update.
- **Logging cleanup**: Changed `tracing::error!` to `tracing::info!` for reaction logs to prevent terminal flooding

## Files Changed

| File | Changes |
|------|---------|
| `bytescape-server/migrations/007_reactions.sql` | New `reactions` table |
| `bytescape-server/src/db/reactions.rs` | Upsert/find/delete/counts_for_posts/user_reactions_for_posts |
| `bytescape-server/src/db/mod.rs` | Include `reactions` module + migration 007 |
| `bytescape-server/src/api/feed.rs` | `post_reaction` toggle/swap/add logic, `enrich_with_reactions`, Mastodon POST fix, Bluesky ID fix |
| `bytescape-server/src/oauth/mastodon.rs` | `post_api_call()`, `resolve_status_id()` |
| `bytescape-frontend/src/components/PostCard.tsx` | Emoji picker with counts, toggle UI, optimistic counts |
| `bytescape-frontend/src/styles.css` | `.reaction-badge`, `.reaction-main.has-reaction`, `.popover-count` |
| `bytescape-frontend/src/utils/api.ts` | `reaction_counts` + `user_reaction` on `FeedPost` |
| `bytescape-frontend/src/App.tsx` | `filter(Boolean)` on split to fix empty username |

## Verification
- `cargo check` ✅
- `npx tsc --noEmit` ✅

## User Testing
- Mastodon favourite/unfavourite working on `indieweb.social`
- Bluesky like confirmed
- Toggle off confirmed
- MP4 video rendering fixed

## Dev Notes
- Start server with `RUST_LOG=info` to see reaction logs
- Reaction logs were changed from `ERROR` to `INFO` level to prevent terminal flooding
