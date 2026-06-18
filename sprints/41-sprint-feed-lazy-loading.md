# Sprint 41 — Feed Lazy Loading (Bug Fix)

## Test Results

### Feed Lazy Loading
- **Lazy loading implementation**: Backend now uses `cached_posts` table for instant feed loading
- **Pagination**: `/api/feed/combined` accepts `?limit=N&cursor=RFC3339` for pagination
- **Infinite scroll**: Frontend uses IntersectionObserver on sentinel div to auto-load more posts
- **Background refresh**: Tokio spawns background task to fetch from external APIs and cache results

### Backend Changes
1. **Migration `024_cached_posts.sql`**: New table to store normalized posts from external services
2. **`src/db/cached_posts.rs`**: DB module with `list()` and `bulk_upsert()` functions
3. **`src/db/mod.rs`**: Added `cached_posts` module and migration 024
4. **`src/api/feed.rs`**:
   - `aggregated_feed()` now serves from cache first, falls back to live fetch
   - `combined_feed()` accepts pagination params
   - Added `refresh_cache_in_background()` for non-blocking cache refresh

### Frontend Changes
1. **`src/utils/api.ts`**: `feedApi.combined()` now accepts optional `cursor` parameter
2. **`src/components/FeedLayout.tsx`**:
   - Added pagination state (`cursor`, `hasMore`, `loadingMore`)
   - `loadFeed()` resets cursor and loads first page
   - `loadMore()` appends next page from cursor
   - IntersectionObserver on sentinel div triggers `loadMore()`
3. **`src/components/FeedColumn.tsx`**:
   - Added `loadingMore` prop for "Loading more..." indicator
   - Added `sentinelRef` prop for IntersectionObserver target

### Verification
- `cargo build` ✅ Clean
- `cargo clippy` ❌ 51 clippy errors (pre-existing, not introduced by this change)
- `npm run build` ✅ Pass
- Server running ✅ `http://localhost:8080`

### Testing Instructions
1. Log in to Bytescape
2. Navigate to the feed
3. **Expected**: Initial load should be fast (<500ms from empty cache, instant from populated cache)
4. **Link a Mastodon account** (or any external account) to populate the cache
5. **Scroll down**: More posts should load automatically when you reach the bottom
6. **Refresh page**: Feed should load instantly from cache (no external API calls blocking)

### Notes
- The cache is initially empty for newly created accounts
- First load after linking an account will still take 2-5 seconds (background fetch)
- Subsequent loads should be instant until cache expires (not yet implemented)
- Cache cleanup/eviction is not yet implemented (future sprint)
