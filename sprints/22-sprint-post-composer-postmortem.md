# Sprint 22 Post-Mortem: Post Composer

## What Was Built

### Sprint 22a — Backend
- **`POST /api/posts/create`** — Full post creation endpoint with validation (300 char limit, visibility check), Bytescape DB storage via `PostRow::create`, and cross-posting to Bluesky (`create_post`) and Mastodon (`post_status`)
- **`POST /api/media/upload`** — Image + video upload support with 10MB/100MB limits, dimension detection (PNG/JPEG/GIF/WebP), S3 + local storage, metadata stored in `media` table via `create_for_user()`
- **Bluesky `create_post()`** — Calls `com.atproto.repo.createRecord` with `app.bsky.feed.post`, supports:
  - Text + `createdAt` timestamp
  - `build_bluesky_facets()` for hashtag detection
  - `build_image_embed()` — downloads remote media, uploads blobs via `upload_blob_to_bluesky()`, builds `app.bsky.embed.images`
  - `build_link_embed()` — fetches OG tags (`og:title`, `og:description`, `og:image`), builds `app.bsky.embed.external` link card
- **Mastodon `post_status()` + `upload_media()`** — Calls `POST /api/v1/statuses` with `status`, `media_ids[]`, `visibility`, and multipart media upload to `POST /api/v1/media`
- **Visibility mapping** — public/followers/friends mapped to platform-specific values
- **Migration 015** — `ALTER TABLE media ADD COLUMN user_id`, `ALTER COLUMN post_id DROP NOT NULL`, `CREATE INDEX idx_media_user_id`

### Sprint 22b — Frontend
- **`ComposerModal.tsx`** — Full composer modal component:
  - Textarea with 300-char limit + live counter
  - Media file upload (image + video) with previews and remove buttons
  - Bluesky + Mastodon platform checkboxes (default: all checked)
  - Visibility dropdown: Public / Followers only / Friends (mutual follows)
  - Post button (disabled when empty or over limit)
  - Dark backdrop (click-to-close)
- **Floating FAB button** in `FeedScreen.tsx` — circular `+` button fixed to bottom-right corner
- **Feed refresh** — `bytescape:refreshFeed` custom event dispatched after successful post; `FeedLayout.tsx` listens and reloads feed
- **Styles** — ~190 lines of CSS for FAB, modal overlay, textarea, media previews, platform checkboxes, visibility dropdown, char counter

## Files Changed

| File | Changes |
|------|---------|
| `bytescape-server/src/api/posts.rs` | NEW — `POST /api/posts/create` + `POST /api/media/upload` handlers |
| `bytescape-server/src/api/mod.rs` | Wired `posts::routes()` into router |
| `bytescape-server/src/oauth/bluesky.rs` | `create_post()`, `upload_blob_to_bluesky()`, `build_image_embed()`, `build_link_embed()`, `build_bluesky_facets()`, OG tag helpers |
| `bytescape-server/src/oauth/mastodon.rs` | `post_status()`, `upload_media()`, `post_json()` helper |
| `bytescape-server/src/db/posts.rs` | `PostRow::create()` now accepts `visibility: &str` param |
| `bytescape-server/src/db/media.rs` | Added `user_id` field, `create_for_user()` method, `LEFT JOIN` in `vault()` |
| `bytescape-server/migrations/015_media_user_id.sql` | NEW — Alter `media` table for user-owned uploads |
| `bytescape-server/src/activitypub/inbox.rs` | Updated `PostRow::create()` call to pass `"public"` for visibility |
| `bytescape-frontend/src/components/ComposerModal.tsx` | NEW — Full composer modal |
| `bytescape-frontend/src/screens/FeedScreen.tsx` | Floating FAB + ComposerModal integration |
| `bytescape-frontend/src/components/FeedLayout.tsx` | Added `bytescape:refreshFeed` event listener |
| `bytescape-frontend/src/utils/api.ts` | Added `NewPostData` interface |
| `bytescape-frontend/src/styles.css` | ~190 lines of composer styles |

## Verification
- `cargo build` ✅
- `cargo test` ✅ (14/14 pass)
- `npx tsc --noEmit` ✅
- `npm run build` ✅

## What Is NOT Working Yet
- **Polls** — Requires separate schema + platform-specific polling APIs
- **Scheduled posts** — Requires background job scheduler (e.g., `tokio-cron-scheduler` or Redis queue)
- **Quote posts** — Requires reference handling + UI for embedding another post
- **Post replies / threading** — Requires parent post tracking + thread UI
- **Custom circles** — Requires new DB schema for circles + membership + visibility filtering
- **"Go live" / camera recording** — Requires WebRTC + streaming infrastructure
- **Lemmy cross-posting** — Can be added in a follow-up sprint (API is `POST /api/v3/post`)
- **Emoji picker** — Frontend-only, can be added later
- **Mention/hashtag typeahead** — Basic @ and # parsing only; no autocomplete dropdown

## Decisions Made
- Used 300-character limit (Bluesky's limit) as the universal cap for this sprint. Mastodon supports 500 chars but we use the stricter limit to avoid truncation issues.
- Media upload stores files as `user_id`-owned blobs (not tied to a `post_id` yet), so they can be reused across posts or drafts.
- Link card extraction uses simple HTTP fetch + HTML regex parsing for OG tags. No JavaScript execution (good for security/speed).
- Visibility "followers" and "friends" both map to Mastodon "private" and Bluesky "public" (Bluesky has no follower-only posts natively).

---

## Phase D — Post-Mortem Questions

1. **What did you think of the result?** Please test creating a post with text, images, and link cards. Does it appear on Bytescape feed, bsky.app, and your Mastodon timeline?

2. **What should we change about the process?** The sprint scope was large (media upload + cross-posting + link cards). Should we have split it into smaller sprints (e.g., text-only first, then media, then link cards)?

3. **What should the next sprint focus on?**
   - Option A: **Post composer polish** (emoji picker, mention/hashtag typeahead, polls)
   - Option B: **Post replies & threading** (reply to posts, view threads, nested comments)
   - Option C: **Search** (functional search bar for people/feeds/hashtags)
   - Option D: **Custom circles** (create lists of friends, set post visibility per circle)
   - Option E: **Media gallery fix** (images not rendering full size in feed)

Please test the composer and let me know your feedback!
