# Sprint 21 Post-Mortem: Bluesky Like/Unlike + Profile Links

## What Was Built

### Sprint 21a — Backend
- **Fixed Bluesky like**: `like_post()` now accepts the **actual CID** from the post data (not derived from URI). This fixes the `cid <-> uri mismatch` errors.
- **Implemented Bluesky unlike**: New `delete_like()` function calls `com.atproto.repo.deleteRecord` with the stored like record `rkey`.
- **Stored like rkey**: Added `metadata JSONB` column to `reactions` table (migration `012_reactions_metadata.sql`). `like_post` returns `rkey`, which gets stored as `{"bluesky_like_rkey": "..."}` in the reaction row. Unlike reads it back to call `deleteRecord`.
- **Fixed `format_handle`**: Bluesky handles now default to `@handle.bsky.social` instead of `@handle@mastodon.social`.
- **Added `author_url`**: `FeedPost` struct now includes `author_url` — `https://bsky.app/profile/{handle}` for Bluesky, and `account.url` for Mastodon.

### Sprint 21b — Frontend
- **Added `author_url` to `FeedPost` interface** in `api.ts`.
- **Updated `PostCard.tsx` click handler**: If `post.author_url` exists, opens it in a new tab via `window.open`. Falls back to `bytescape:viewProfile` event for Bytescape internal profiles.
- **Preserved existing behavior**: Lemmy has its own header branch (not affected). Mastodon and Bytescape still behave correctly.

## Files Changed

| File | Changes |
|------|---------|
| `bytescape-server/src/oauth/bluesky.rs` | Fixed `like_post` signature/return + added `delete_like` |
| `bytescape-server/src/db/reactions.rs` | Added `metadata` field, `find_by_user_post_platform`, `update_metadata` |
| `bytescape-server/migrations/012_reactions_metadata.sql` | New migration adding `metadata JSONB` column |
| `bytescape-server/src/db/mod.rs` | Included migration 012 |
| `bytescape-server/src/api/feed.rs` | Added `cid` + `author_url` to `FeedPost`, fixed `format_handle`, wired Bluesky unlike + metadata storage |
| `bytescape-frontend/src/utils/api.ts` | Added `author_url?: string` to `FeedPost` |
| `bytescape-frontend/src/components/PostCard.tsx` | Open `author_url` in new tab on author click |
| `ROADMAP.md` | Marked items as completed |

## Verification
- `cargo check` ✅
- `cargo build` ✅
- `npx tsc --noEmit` ✅ (5 pre-existing matrix errors, none in changed files)

## What Is NOT Working Yet
- **Bluesky OAuth**: App-password Bearer auth works. OAuth DPoP token is not yet supported — needs DPoP proof regeneration on each API call.
- **Bluesky negative reactions**: Mapped to nothing (Bluesky has no downvote).
- **PieFed**: Still unsupported.

## Decisions Made
- Used `author_url` field instead of complex routing. Clean and simple.
- Stored Bluesky like rkey in generic `metadata` JSONB column (not a separate table). This keeps the schema flexible.
- Renumbered migration from `011_reactions_metadata.sql` → `012_reactions_metadata.sql` to avoid collision with pre-existing `011_matrix.sql`.

---

## Phase D — Post-Mortem Questions

1. **What did you think of the result?** Does clicking on a Bluesky author now correctly open bsky.app? Does the like/unlike show up on the actual Bluesky post?

2. **What should we change about the process?** Should we have split the backend/frontend into two sprints from the start, or was the combined approach (single backend sprint with frontend embedded) better?

3. **What should the next sprint focus on?**
   - Option A: **PieFed support** (token-based auth, no dynamic app registration)
   - Option B: **Media gallery fix** (images not rendering full size, lightbox issues)
   - Option C: **Post composer** (write and publish to linked accounts from Bytescape)
   - Option D: **Search** (functional search bar for people/feeds/hashtags)

Please test the Bluesky reactions and profile links, then let me know your feedback!
