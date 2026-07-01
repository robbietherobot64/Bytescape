# Sprint 38: Follow Button (Real-time State)

## Target scope
Backend (feed.rs, posts.rs) + Frontend (PostCard.tsx)

## Background context

The follow button in PostCard renders a static `+ Follow` button with no state management. User confirmed: "it has been silently succeeding each time I click it, but the UI is not registering." The button needs to:
- Check real follow status from the external platform (per user spec: external is source of truth, not local DB)
- Show three states: Follow / Pending (locked accounts) / Following (with Unfollow toggle)
- Update optimistically on click, correct on API response

## Constraints from Memory

- Mastodon locked accounts require follow approval — API returns `requested: true` in follow response
- Bluesky follow uses `app.bsky.graph.follow` record creation via `com.atproto.repo.createRecord`
- Mastodon follow uses `POST /api/v1/accounts/{id}/follow`
- Lemmy follow uses `POST /api/v3/community/follow` with `{ community_id, follow: true }`
- Mastodon instance URLs in account metadata already include `https://` prefix
- Bluesky PDS URL may lack scheme prefix — normalize before HTTP calls
- Downvote mutual exclusivity preserved (unrelated to follow, but don't break existing swap logic)

## Required changes

### 1. Backend: Real-time follow status endpoint

File: `bytescape-server/src/api/feed.rs`
- `POST /api/feed/follow` — already exists, verify it hits external API in real-time:
  - **Mastodon:** `POST /api/v1/accounts/{id}/follow` → returns `{ id, following, requested }`
  - **Bluesky:** `com.atproto.repo.createRecord` with `{ repo: did, collection: "app.bsky.graph.follow", record: { subject: target_did, createdAt } }`
  - **Lemmy:** `POST /api/v3/community/follow` with `{ community_id, follow: true }`
- `POST /api/feed/unfollow` — new endpoint:
  - **Mastodon:** `POST /api/v1/accounts/{id}/unfollow`
  - **Bluesky:** `com.atproto.repo.deleteRecord` with the follow record's rkey
  - **Lemmy:** `POST /api/v3/community/follow` with `{ follow: false }`
- Return `{ status: "following" | "pending" | "none" }` from both endpoints

### 2. Backend: Follow status in feed response

File: `bytescape-server/src/api/feed.rs`
- Add `is_following: Option<bool>` and `follow_pending: Option<bool>` to `FeedPost` struct
- For external platform posts, query the relationship in real-time:
  - **Mastodon:** `GET /api/v1/accounts/relationships?id={id}` → check `following` and `requested`
  - **Bluesky:** `app.bsky.graph.getRelationships` → check `following` field
  - **Lemmy:** check if community is followed via site response
- Batch this to avoid N+1 queries (fetch all unique author IDs, query relationships in batch)

### 3. Frontend: Stateful follow button

File: `bytescape-frontend/src/components/PostCard.tsx`
- Initialize state from `post.is_following` / `post.follow_pending` (from feed response)
- Three states:
  - **Not following:** `+ Follow` button (green accent)
  - **Pending:** `Pending...` with `Cancel Request` link (on click → unfollow API call)
  - **Following:** `Following` button (muted) → on click → optimistic unfollow → calls `/api/feed/unfollow`
- Optimistic UI: button changes immediately on click, reverts on API error
- Loading state: disabled button with spinner during API call
- Hide follow button on own posts (`is_own == true`)

### 4. Frontend: API wrappers

File: `bytescape-frontend/src/utils/api.ts`
- `followAccount(handle, source)` → POST /api/feed/follow
- `unfollowAccount(handle, source)` → POST /api/feed/unfollow
- `getFollowStatus(handle, source)` → GET /api/feed/follow-status (if needed for refetch)

## Files to modify

| File | Changes |
|------|---------|
| `src/api/feed.rs` | Add unfollow endpoint, enrich feed with follow status, batch relationship queries |
| `src/oauth/mastodon.rs` | Add unfollow method (verify it exists), follow returns pending status |
| `src/oauth/bluesky.rs` | Add follow/unfollow methods using createRecord/deleteRecord |
| `src/oauth/lemmy.rs` | Add community follow/unfollow |
| `frontend/src/components/PostCard.tsx` | Stateful follow button with 3 states, optimistic UI |
| `frontend/src/utils/api.ts` | Add follow/unfollow API wrappers |

## Verification

1. `cargo build` passes
2. `cargo test` — all existing tests + new test for follow status parsing
3. `cargo clippy` clean
4. `npm run build` passes
5. Manual test: follow a Mastodon account → button changes to "Following"
6. Manual test: follow a Mastodon locked account → button shows "Pending" with "Cancel Request"
7. Manual test: unfollow → button changes back to "+ Follow"
8. Manual test: follow a Bluesky account → button changes to "Following"
9. Manual test: follow button NOT shown on own posts
10. Manual test: feed loads with correct follow state for all posts (no lag)

## Testing procedures (kanban Review card)

1. Open the All Sources feed with linked Mastodon + Bluesky accounts
2. Verify each post shows correct follow state (Following for already-followed, +Follow for not)
3. Click +Follow on a Mastodon post → verify button immediately changes to "Following"
4. Refresh feed → verify follow state persists
5. Click "Following" → verify changes to "+ Follow" (unfollow)
6. Find a locked Mastodon account → click Follow → verify "Pending" state
7. Click "Cancel Request" → verify returns to "+ Follow"
8. Verify own posts do NOT show a follow button

## Boundaries

- Do NOT modify the cross-post or delete logic (Sprint 36/37)
- Do NOT change the feed dedup logic
- Do NOT implement local caching of follow state — real-time API calls per user spec
- Do NOT batch more than 50 relationship queries per feed request

## Post-sprint handoff

After completion, update ROADMAP.md: Sprint 38 done — follow button with real-time state.