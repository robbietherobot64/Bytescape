# Sprint 17a — Profile Linked-Data Aggregation (Backend)

**Target:** `bytescape-server/` (backend-executor)

---

## Background

The profile screen has three data sections that are currently broken because they only read from the **local ActivityPub tables** (`follows`, `posts`). The user's actual social graph and content lives on their **linked external accounts** (Bluesky, Mastodon, Lemmy).

### Why it fails today

- **`/api/profile/{username}/following`** — queries `follows` table, which only contains AP actors this Bytescape user has followed via ActivityPub. It does **not** include Bluesky/Mastodon follows from linked accounts.
- **`/api/profile/{username}/friends`** — same issue, mutual follows (bidirectional AP follows) only.
- **`/api/profile/{username}/feed`** — queries `PostRow::public_feed()` which only returns posts stored in the local `posts` table. It does **not** fetch posts from linked Bluesky/Mastodon accounts.

### How the main feed works (what we should match)

`/api/feed` (in `api/feed.rs::aggregated_feed`) finds the **authenticated viewer's** linked accounts and fetches:
- Bluesky timeline via `oauth::bluesky::BlueskyApiClient::get_timeline()` or Bearer-auth `app.bsky.feed.getTimeline`
- Mastodon timeline via `oauth::mastodon::MastodonApiClient::get_home_timeline()`
- Lemmy subscribed posts via `oauth::lemmy::get_subscribed_posts()`

All are normalized to `FeedPost`, deduplicated by ID, sorted by `created_at` descending, truncated to 50, then enriched with reaction counts.

### What the profile endpoints need to do differently

The profile endpoints are **public/unauthenticated** — they show data for a `username`, not the current viewer. Key differences:
- Look up **the profile user's** linked accounts (not the viewer's)
- Auth to external APIs uses the profile user's stored tokens (already in `linked_accounts` table)
- For **Following**: fetch follows lists (not timelines) from each linked account
- For **Posts**: fetch the profile user's **own posts** (not home timelines) from each linked account

---

## Required Changes

### 1. `/api/profile/{username}/following` — return merged follows list

**Current:** loops `FollowRow::list_by_user()` (local AP follows only), resolves local user info from DB.

**New behavior:**
1. Find user by username → get `user_id`
2. Get linked accounts: `LinkedAccountRow::find_by_user(pool, user_id)`
3. Initialize `result: Vec<FollowingView>`
4. **Local follows**: same as today — `FollowRow::list_by_user()`, resolve local users via `parse_local_username_from_actor_url()`, push to result
5. **Bluesky follows**: use `oauth::bluesky::get_follows()` (already exists, used by `/api/friends` in `accounts.rs:545`). Parse result into `FollowingView { username: handle, handle: did_or_handle, display_name, avatar, is_local: false }`
6. **Mastodon follows**: add a new `MastodonApiClient::get_follows(account_id, limit)` method (already exists at `mastodon.rs:332`, but only takes `account_id`, not `limit`). Returns `Vec<(id, acct, display_name, avatar)>`. Parse into `FollowingView { username: acct, handle: full_url?, display_name, avatar, is_local: false }`. Actually `get_follows` already exists — just make sure it works.
7. Dedup by `username` (use a HashSet to track seen)
8. Return merged list

**File:** `src/api/profile.rs` — replace `list_following` implementation, keep route registration.

### 2. `/api/profile/{username}/friends` — return merged mutual follows

**Current:** checks bidirectional AP follows only in local `follows` table.

**New behavior:**
1. Same as following but filter to mutuals. For Bluesky: intersect `get_follows()` and `get_followers()`. For Mastodon: we don't have get_followers yet — add a minimal `get_followers()` or skip Mastodon mutuals for now.
2. Return `FriendView` (same shape as `FollowingView` but mutual=guaranteed).

**Note:** The feed sidebar `/api/friends` (in `accounts.rs:531`) already does Bluesky mutual detection via `get_follows()` + `get_followers()`. Reuse that approach.

### 3. `/api/profile/{username}/feed` — return merged self-posts from linked accounts

**Current:** queries `PostRow::public_feed()` (local table only).

**New behavior:**
1. Same setup: find user, get linked accounts
2. **Local posts**: keep existing `PostRow::public_feed()` query → normalize to `FeedPost`
3. **Bluesky posts**: use `oauth::bluesky::BlueskyApiClient::get_author_feed(actor, limit)` (already exists at `bluesky.rs:268`). The `actor` parameter is the user's DID (stored in `linked_accounts.external_id` for Bluesky). Normalize results using existing `normalize_bluesky_post()` in `feed.rs`.
4. **Mastodon posts**: add `MastodonApiClient::get_account_statuses(account_id, limit)` method (missing — needs implementing). Fetch from `GET /api/v1/accounts/{id}/statuses?limit=N`. Normalize using existing `normalize_mastodon_post()` in `feed.rs`.
5. **Lemmy posts**: skip for now (no author-focused endpoint, lemmy is community-based)
6. Merge all posts into one `Vec<FeedPost>`, deduplicate by `id` into a `HashSet`
7. Sort by `created_at` descending
8. Paginate (limit + offset on the merged list)
9. Return `FeedResponse { items, cursor: None, has_more }`

**Files:**
- `src/api/profile.rs` — rewrite `public_feed`
- `src/oauth/mastodon.rs` — add `get_account_statuses(account_id, limit)` method
- `src/oauth/bluesky.rs` — verify `get_author_feed()` works with DID as actor parameter

### 4. Add `get_account_statuses` to `MastodonApiClient`

**File:** `src/oauth/mastodon.rs`

```rust
pub async fn get_account_statuses(
    &self,
    account_id: &str,
    limit: u32,
) -> Result<serde_json::Value, String> {
    let url = format!("{}/api/v1/accounts/{}/statuses", self.base_url, account_id);
    self.api_call(&url, vec![("limit", &limit.to_string())]).await
}
```

Add right after `get_home_timeline` implementation.

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/api/profile.rs` | Rewrite `list_following`, `list_friends`, `public_feed` to aggregate from linked accounts |
| `src/oauth/mastodon.rs` | Add `get_account_statuses()` method |
| `src/oauth/bluesky.rs` | Verify `get_author_feed(actor, limit)` accepts DID as actor (no changes expected) |

## Verification

Build: `cargo check` must pass with zero errors.

No new tests needed beyond build verification — the frontend integration tests correctness.

## Boundaries

- Do NOT add pagination cursors for now — use in-memory offset on merged list
- Do NOT implement Mastodon mutual detection in friends — only Bluesky mutuals if get_followers exists
- Do NOT change `/api/feed` or `/api/friends` (feed screen endpoints) — only profile endpoints
- Do NOT modify DB schema — use existing `linked_accounts` table and its `external_id` / `metadata` fields

## Post-Sprint Handoff

Update `ROADMAP.md` to mark:
- Profile friends/following aggregation: DONE
- Profile posts aggregation: DONE

Then run `cargo check` and pass to frontend executor for Sprint 17b.
