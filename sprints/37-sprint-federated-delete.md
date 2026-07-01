# Sprint 37: Federated Delete

## Target scope
Backend (posts.rs, cross_posts.rs) + Frontend (PostCard.tsx)

## Background context

The `delete_post_handler` at `posts.rs:521` accepts `Path(post_id): Path<Uuid>`. External post IDs (Bluesky `at://did:...`, Mastodon numeric strings) are not UUID-shaped, so the route 404s before handler code runs.

For local Postscape posts that were cross-posted, delete must federate to each external platform using the stored `cross_posts` entry. If remote deletion fails, keep the local post and log the error (per user spec: "Keep the post with the post that failed, saying 'deleted locally, remote deletion failed'").

## Constraints from Memory

- Mastodon instance URLs in account metadata already include `https://` prefix — do not prepend again
- Bluesky AT Protocol blob upload limit is 2MB
- Cross-post tracking uses `cross_posts` table (migration 036 + 037 from Sprint 36)
- Bluesky delete uses `com.atproto.repo.deleteRecord` with `{ repo: did, collection, rkey }`
- Mastodon delete uses `DELETE /api/v1/statuses/{id}`

## Required changes

### 1. Change route to accept String instead of UUID

File: `bytescape-server/src/api/posts.rs`
- Change `Path(post_id): Path<Uuid>` → `Path(post_id): Path<String>`
- Detect post type:
  - If parseable as UUID → local Bytescape post
  - If starts with `at://` → Bluesky cached post
  - If numeric → Mastodon cached post
  - If starts with `lemmy:` → Lemmy cached post
  - Else: return 404

### 2. Federated delete for local Bytescape posts

File: `bytescape-server/src/api/posts.rs` (delete_post_handler)
- Verify `post.user_id == user_id` (ownership check)
- Query `cross_posts` for this post
- For each cross_post:
  - **Mastodon:** use `MastodonApiClient::delete_status(external_id)` with normalized instance URL
  - **Bluesky:** call `com.atproto.repo.deleteRecord` with `{ repo: did, collection: "app.bsky.feed.post", rkey: external_id }` — ensure PDS URL has scheme prefix
  - **Lemmy:** call `/api/v3/post/delete` with `{ post_id: external_id, deleted: true }` + JWT auth
  - Log `tracing::error!` on each remote failure
- If ANY remote delete fails:
  - Do NOT delete the local post
  - Return `{ deleted: false, errors: ["Remote deletion failed: {platform}: {error}"] }`
- If all remote deletes succeed (or no cross_posts exist):
  - Delete cross_posts rows
  - Enqueue Delete activity for ActivityPub federation (already present)
  - Delete local post
  - Return `{ deleted: true }`

### 3. Delete for cached external posts (Bluesky/Mastodon mirrored on profile)

File: `bytescape-server/src/api/posts.rs` (delete_post_handler)
- For `at://` posts: extract rkey, call Bluesky deleteRecord via linked account
- For numeric posts: call Mastodon delete_status via linked account
- For `lemmy:` posts: call Lemmy post/delete via linked account
- After remote delete succeeds, delete from `cached_posts` table

### 4. Frontend: handle delete response

File: `bytescape-frontend/src/components/PostCard.tsx`
- On delete click, call `DELETE /api/posts/{id}`
- If `deleted: true`: remove post from local state with optimistic UI
- If `deleted: false`: show error message with the remote failure detail
- No silent failures — always show feedback

## Files to modify

| File | Changes |
|------|---------|
| `src/api/posts.rs` | Change Path<Uuid> to Path<String>, add post type detection, federated delete logic, error handling |
| `src/oauth/bluesky.rs` | Add `delete_record()` method (extract from inline code in posts.rs) |
| `src/oauth/lemmy.rs` | Add `delete_post()` method |
| `frontend/src/components/PostCard.tsx` | Handle delete response errors |

## Verification

1. `cargo build` passes
2. `cargo test` — all existing tests + new test for post type detection
3. `cargo clippy` clean
4. `npm run build` passes
5. Manual test: delete a Bytescape-only post → deletes from local DB
6. Manual test: delete a cross-posted post → deletes from Mastodon, Bluesky, and local DB
7. Manual test: simulate remote failure (temporarily bad token) → post stays, error shown in UI
8. Manual test: delete a Bluesky cached post → deletes from Bluesky and cached_posts

## Testing procedures (kanban Review card)

After implementation, create a Review card with these test steps:
1. Create a post cross-posted to Mastodon + Bluesky
2. Click delete on the post
3. Verify: post disappears from Bytescape feed
4. Verify: post disappears from Mastodon (check external instance)
5. Verify: post disappears from Bluesky (check bsky.social)
6. Temporarily revoke Mastodon token, create+crosspost, attempt delete
7. Verify: error shown in UI, local post remains visible
8. Log shows `tracing::error!` entry with platform name and error

## Boundaries

- Do NOT modify the cross-post creation flow (Sprint 36 handles that)
- Do NOT modify the follow button (Sprint 38)
- Do NOT change the feed dedup logic (Sprint 36)
- Remote delete failure must NOT silently swallow — always return the error to the user

## Post-sprint handoff

After completion, update ROADMAP.md: Sprint 37 done — federated delete working.