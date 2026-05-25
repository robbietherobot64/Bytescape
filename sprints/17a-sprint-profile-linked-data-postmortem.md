# Sprint 17a — Profile Linked-Data Aggregation Post-Mortem

## What was built

1. **`/api/profile/{username}/following`** — Rewritten to merge:
   - Local ActivityPub follows (from `follows` table)
   - Bluesky follows via `oauth::bluesky::get_follows()` (fetched from linked accounts)
   - Mastodon follows via `MastodonApiClient::get_follows()` (fetched from linked accounts)
   - Deduped by username before returning

2. **`/api/profile/{username}/friends`** — Rewritten to merge:
   - Local mutual follows (bidirectional AP follow check)
   - Bluesky mutual follows (intersection of `get_follows` and `get_followers` DIDs)
   - Deduped by username

3. **`/api/profile/{username}/feed`** — Rewritten to merge:
   - Local posts from `PostRow::public_feed()` (ActivityPub inbox posts)
   - Bluesky author feed via `BlueskyApiClient::get_author_feed()` (tries DPoP first, falls back to Bearer)
   - Mastodon account statuses via new `get_account_statuses()` method
   - Deduplicated by post ID, sorted by `created_at` descending, paginated in-memory

4. **`MastodonApiClient::get_account_statuses()`** — New method at `src/oauth/mastodon.rs:349` that calls `GET /api/v1/accounts/{id}/statuses?limit=N`.

## What decisions were made

- **Reuse over duplication**: The Bluesky/Mastodon normalization functions (`normalize_bluesky_post`, `normalize_mastodon_post`) were changed from `fn` to `pub(crate) fn` so `profile.rs` can use them directly without re-implementing parsing logic.
- **Auth token reuse**: External API calls use the linked account's stored tokens (`linked_accounts.access_token`). No new OAuth flows were needed.
- **No schema changes**: Only code changes — no migrations needed.
- **Mutual detection**: Only Bluesky mutuals are detected (intersection of follows/followers). Mastodon mutuals are skipped because no `/api/v1/accounts/{id}/followers` wrapper exists yet (can be added later).

## What is NOT working yet

- **Mastodon account statuses** requires a valid `account_id` (the Mastodon numeric ID stored in `linked_accounts.external_id`). This should be correct for accounts linked via the existing OAuth flow, but no runtime test was performed since no Mastodon test account is linked in dev.
- **Lemmy profile posts/following**: Lemmy is community-based, not author-based — skipped per sprint spec.
- **Pagination**: Uses in-memory skip/take. Fine for now, but cursor-based pagination would be needed for users with 1000+ posts.

## What was learned

- The architectural gap between "local AP tables" and "linked external accounts" was the root cause of all three bugs — not a missing DB query, not a frontend rendering issue, just different data sources.
- The `normalize_*_post` functions in `feed.rs` were not `pub`, so profile.rs couldn't call them. Small visibility change, big architectural win.
- Rust compilation errors around `HashSet` type ambiguity were fixed by using `std::collections::HashSet<String>` explicitly in `profile.rs`.

## Files changed

- `src/api/profile.rs` — rewrote `public_feed`, `list_following`, `list_friends`
- `src/api/feed.rs` — changed `normalize_bluesky_post` and `normalize_mastodon_post` to `pub(crate)`
- `src/oauth/mastodon.rs` — added `get_account_statuses()`

## Verification

- `cargo build`: PASS (61 existing warnings, 0 new)
- `cargo test`: 14/14 pass
- No regressions against existing endpoints
