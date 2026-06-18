# Sprint 42 — Feed Lazy Loading & Instant Feed

## Context

Feed currently takes 15+ seconds to load because it fetches all linked accounts' timelines synchronously on every request. Even with parallel fetching, every page load triggers fresh external API calls. We need: (1) a cache of recently-seen posts so the first page renders instantly from local storage, and (2) pagination/lazy loading so we don't fetch 50 posts at once.

## Local Testing Mode

All changes are backend + frontend; OAuth is not involved. Test with existing logged-in account.

## Goals

1. Create `cached_posts` table to store normalized posts from external services
2. Populate cache when linking accounts and on background refresh
3. Rewrite `aggregated_feed` to serve from cache with pagination (first 15 posts instantly)
4. Implement lazy loading on the frontend (IntersectionObserver → load more)
5. Ensure build passes and tests pass

## Backend Tasks

### Task A: Create `cached_posts` migration

File: `migrations/024_cached_posts.sql`

```sql
CREATE TABLE IF NOT EXISTS cached_posts (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id         UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    source          TEXT NOT NULL,        -- 'bluesky', 'mastodon', 'lemmy', 'rss'
    external_id     TEXT NOT NULL,        -- post id from external service
    author          TEXT NOT NULL,        -- display name or handle
    avatar          TEXT,
    content         TEXT NOT NULL,
    html_content    TEXT,                 -- rendered HTML if available
    media_urls      TEXT[] DEFAULT '{}',  -- array of media urls
    source_url      TEXT,
    created_at      TIMESTAMPTZ NOT NULL,
    fetched_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(user_id, source, external_id)
);

CREATE INDEX IF NOT EXISTS idx_cached_posts_user_source_time 
    ON cached_posts(user_id, source, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_cached_posts_fetched_at 
    ON cached_posts(fetched_at);
```

### Task B: Populate cache on account link

Modify `mastodon_callback` (and bluesky callback) to save fetched timeline posts to `cached_posts` after successful follow import.

Add a helper in `src/db/cached_posts.rs`:

```rust
pub async fn bulk_insert(
    pool: &DbPool,
    user_id: Uuid,
    source: &str,
    posts: &[CachedPostInsert],
) -> Result<(), sqlx::Error>
```

Inserts with `ON CONFLICT (user_id, source, external_id) DO UPDATE SET ...`

### Task C: Rewrite `aggregated_feed` with pagination

Current `aggregated_feed` fetches live from all APIs every time.

**New flow:**
1. Accept `?limit=15&cursor=<fetched_at>` query params
2. Read from `cached_posts` WHERE `user_id = ?` ORDER BY `created_at DESC` LIMIT ?
3. If cursor provided, WHERE `created_at < cursor`
4. Return `{ items, cursor: last_created_at, has_more: bool }`
5. Trigger a **background task** to refresh stale cache (posts older than 5 min) — do NOT block response

**Fallback:** If cache is empty and no linked accounts, return discover feed.

### Task D: Add DB module for cached_posts

File: `src/db/cached_posts.rs`

```rust
use sqlx::{PgPool, Row};
use uuid::Uuid;
use chrono::{DateTime, Utc};

pub struct CachedPost {
    pub id: Uuid,
    pub source: String,
    pub author: String,
    pub avatar: Option<String>,
    pub content: String,
    pub html_content: Option<String>,
    pub media_urls: Vec<String>,
    pub source_url: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub async fn list_for_user(
    pool: &PgPool,
    user_id: Uuid,
    limit: i64,
    before: Option<DateTime<Utc>>,
) -> Result<Vec<CachedPost>, sqlx::Error> { ... }

pub struct CachedPostInsert {
    pub external_id: String,
    pub author: String,
    pub avatar: Option<String>,
    pub content: String,
    pub html_content: Option<String>,
    pub media_urls: Vec<String>,
    pub source_url: Option<String>,
    pub created_at: DateTime<Utc>,
}

pub async fn bulk_insert(
    pool: &PgPool,
    user_id: Uuid,
    source: &str,
    posts: &[CachedPostInsert],
) -> Result<(), sqlx::Error> { ... }
```

## Frontend Tasks

### Task E: Add cursor-based pagination to feed API

File: `src/utils/api.ts`

Change `feedApi.combined()` signature:

```typescript
combined: (interestIds: string[], cursor?: string) =>
  api<FeedResponse>(
    interestIds.length > 0
      ? `/api/feed/combined?ids=${interestIds.map(encodeURIComponent).join(',')}${cursor ? `&cursor=${encodeURIComponent(cursor)}` : ''}`
      : `/api/feed/combined${cursor ? `?cursor=${encodeURIComponent(cursor)}` : ''}`
  ),
```

### Task F: Implement infinite scroll in FeedLayout

File: `src/components/FeedLayout.tsx`

Changes:
1. Add state: `cursor`, `hasMore`, `loadingMore`
2. Initial `loadFeed()` loads first 15 posts with no cursor
3. Add invisible sentinel div at bottom of feed
4. Use `IntersectionObserver` on sentinel to trigger `loadMore()` when visible
5. `loadMore()` calls `feedApi.combined(ids, cursor)` and appends results
6. `onRetry` should clear cursor and reload from start

**No sentinel → fallback:** Use `window.scroll` event, but IntersectionObserver is preferred.

### Task G: Map cached posts to FeedPost format

The `cached_posts` table stores normalized data. The `aggregated_feed` must map `CachedPost` rows into the existing `FeedPost` struct format so the frontend doesn't need changes.

## Verification

1. `cargo build` — clean
2. `cargo clippy -- -D warnings` — clean
3. `cargo test` — all pass
4. Frontend build — no errors
5. Manual test: Load feed → posts appear in <500ms → scroll down → more posts load seamlessly

## Boundaries / Do NOT do

- Do NOT change the FeedPost frontend interface (same fields)
- Do NOT remove existing `fetch_bluesky_timeline()` and `fetch_mastodon_timeline()` — keep them for background refresh
- Do NOT implement WebSocket live updates (out of scope)
- Do NOT add cache eviction/cleanup yet (can add later with a cron job)

## Post-Sprint

Update `user-feedback.md` with sprint results.
Write `sprints/42-sprint-feed-lazy-loading.md` post-mortem.
