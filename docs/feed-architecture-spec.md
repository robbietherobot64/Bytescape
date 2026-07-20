# Feed Architecture Spec — Clean Rewrite

## Problem Analysis

The current `combined_feed` function in `feed.rs` (~4000 lines) has grown organically into a tangled mess with:

### Current Bugs (compounding)
1. **@unknown handles in chronological** — the followed-accounts query doesn't filter NULL `author_handle`, but the fallback query does. Different code paths, different filters.
2. **Missing embeds in popular** — `normalize_bluesky_post()` handles embeds correctly, but the seed phase's manual `FeedPost` construction (for AppView DB rows) has a separate, incomplete embed parser.
3. **Suspended accounts appearing** — `did:web` accounts that are suspended still have posts in `appview_posts`. No filter for suspended/deleted accounts.
4. **Mastodon trending returns nothing** — the instance URL extraction from `external_username` is fragile, and the auth token might be expired.
5. **Only 6 posts in popular** — the hashtag filter is too aggressive (exact `#tag` match only, no word-boundary matching).
6. **Multiple normalization paths** — Bluesky posts from AppView DB, Bluesky posts from API, and Mastodon posts from API each have different FeedPost construction code with different bugs.

### Root Cause
Each fixer task patched a subset of the code without understanding the full picture. The function has 3+ code paths for each sort mode, 2+ normalization paths per source, and filters applied inconsistently across paths.

## Clean Architecture

### Data Flow
```
Request → Parse params (sort, cursor, phase)
        → Fetch sources (parallel)
            ├─ AppView DB (followed accounts, by sort mode)
            ├─ Bluesky API (hot-classic feed, if sort=popular)
            ├─ Mastodon API (timeline or trending, if linked)
            └─ Fallback (recent AppView posts, if not enough)
        → Normalize (ONE function per source type)
        → Filter pipeline (uniform, applied to ALL posts)
            ├─ NSFW (labels + hashtags)
            ├─ Muted accounts
            ├─ Suspended/deleted accounts
            ├─ NULL handles (skip, don't show @unknown)
            ├─ Future-dated posts
            └─ Replies (filter from main feed)
        → Deduplicate (by URI, then by author+content)
        → Sort (by sort mode)
        → Paginate (cursor-based, 30 per page)
        → Response
```

### File Structure
```
bytescape-server/src/api/feed/
├── mod.rs              — Route handlers, CombinedQuery, FeedResponse
├── sources.rs          — Source fetchers (AppView, Bluesky API, Mastodon API)
├── normalize.rs        — ONE normalization function per source type
├── filter.rs           — Uniform filtering pipeline
├── sort.rs             — Sort mode logic
└── paginate.rs         — Cursor encoding/decoding
```

### Normalization (ONE path per source)

```rust
// normalize.rs

/// Normalize a Bluesky post from the AppView DB into a FeedPost.
/// Handles embeds, media, handles, engagement counts.
pub fn normalize_appview_post(
    uri: String,
    cid: String,
    author_did: String,
    author_handle: Option<String>,
    text: Option<String>,
    created_at: Option<DateTime<Utc>>,
    embeds: Option<serde_json::Value>,
    labels: Option<serde_json::Value>,
    like_count: i32,
    repost_count: i32,
    reply_count: i32,
) -> Option<FeedPost> {
    // Require author_handle — skip posts with NULL handles
    let handle = author_handle.filter(|s| !s.is_empty())?;
    // ... build FeedPost with full embed/media parsing ...
}

/// Normalize a Bluesky post from the API (hot-classic feed, getFeed).
/// Uses the SAME embed/media parsing as normalize_appview_post.
pub fn normalize_bluesky_api_post(item: &serde_json::Value) -> Option<FeedPost> {
    // Extract fields from JSON, then call shared embed parser
}

/// Normalize a Mastodon post from the API (timeline, trending).
pub fn normalize_mastodon_api_post(status: &serde_json::Value) -> Option<FeedPost> {
    // Extract fields from JSON, build FeedPost
}

/// Shared embed parser — used by both AppView and API normalization.
fn parse_bluesky_embeds(embeds: &serde_json::Value, author_did: &str) -> (Vec<MediaAttachment>, Vec<EmbedInfo>) {
    // ONE implementation, used everywhere
}
```

### Filtering Pipeline (uniform)

```rust
// filter.rs

pub struct FeedFilters {
    pub muted_dids: HashSet<String>,
    pub muted_handles: HashSet<String>,
    pub nsfw_labels: &'static [&'static str],
    pub nsfw_tags: &'static [&'static str],
}

impl FeedFilters {
    /// Apply ALL filters uniformly to a post.
    /// Returns false if the post should be filtered out.
    pub fn should_keep(&self, post: &FeedPost) -> bool {
        // 1. NSFW filter (labels + hashtags)
        if self.is_nsfw(post) { return false; }
        // 2. Muted accounts
        if self.is_muted(post) { return false; }
        // 3. Suspended/deleted accounts (did:web with no handle)
        if self.is_suspended(post) { return false; }
        // 4. NULL handles — skip, don't show @unknown
        if post.author.handle == "@unknown" || post.author.handle.is_empty() { return false; }
        // 5. Future-dated posts
        if self.is_future_dated(post) { return false; }
        // 6. Replies (filter from main feed — only main posts)
        // This is handled at the SQL level (reply_parent IS NULL)
        true
    }
}
```

### Sort Modes (different ORDER BY, not different code path)

```rust
// sort.rs

pub enum SortMode {
    Popular,      // Engagement score DESC, created_at DESC
    Chronological, // created_at DESC
    New,          // indexed_at DESC
}

impl SortMode {
    /// Returns the SQL ORDER BY clause for AppView DB queries.
    pub fn order_by(&self) -> &'static str {
        match self {
            SortMode::Popular => "(like_count * 3 + repost_count * 2 + reply_count) DESC, created_at DESC",
            SortMode::Chronological => "created_at DESC",
            SortMode::New => "indexed_at DESC",
        }
    }

    /// Returns the time filter for AppView DB queries.
    pub fn time_filter(&self) -> &'static str {
        match self {
            SortMode::Popular => "created_at > now() - interval '24 hours'",
            _ => "", // no time filter for chronological/new
        }
    }
}
```

### Source Fetchers

```rust
// sources.rs

/// Fetch posts from AppView DB by followed accounts.
/// Uses the author_did index for fast lookup.
pub async fn fetch_appview_follows(
    db: &PgPool,
    followed_dids: &[String],
    sort: SortMode,
    cursor: Option<Cursor>,
    limit: i64,
) -> Result<Vec<FeedPost>> {
    // Single query with sort.order_by() and sort.time_filter()
    // Filter: reply_parent IS NULL, author_handle IS NOT NULL, created_at <= now()
}

/// Fetch recent AppView posts (fallback when follows don't return enough).
pub async fn fetch_appview_recent(
    db: &PgPool,
    sort: SortMode,
    cursor: Option<Cursor>,
    limit: i64,
) -> Result<Vec<FeedPost>> {
    // Same query but without author_did filter
    // MUST include: author_handle IS NOT NULL (no @unknown)
}

/// Fetch Bluesky hot-classic feed (for sort=popular).
pub async fn fetch_bluesky_popular(http: &Client, limit: i64) -> Result<Vec<FeedPost>> {
    // GET https://public.api.bsky.app/xrpc/app.bsky.feed.getFeed?feed=<hot-classic>&limit=<limit>
    // Normalize via normalize_bluesky_api_post()
}

/// Fetch Mastodon timeline (for chronological/new).
pub async fn fetch_mastodon_timeline(http: &Client, acct: &LinkedAccountRow, limit: i64) -> Result<Vec<FeedPost>> {
    // GET https://<instance>/api/v1/timelines/home?limit=<limit>
    // Normalize via normalize_mastodon_api_post()
}

/// Fetch Mastodon trending statuses (for sort=popular).
pub async fn fetch_mastodon_trending(http: &Client, acct: &LinkedAccountRow, limit: i64) -> Result<Vec<FeedPost>> {
    // GET https://<instance>/api/v1/trends/statuses?limit=<limit>
    // Normalize via normalize_mastodon_api_post()
}
```

### Combined Feed Handler

```rust
// mod.rs

async fn combined_feed(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<CombinedQuery>,
) -> Result<impl IntoResponse, AppError> {
    let sort = SortMode::from_query(query.sort.as_deref());
    let cursor = Cursor::decode(query.cursor.as_deref())?;
    let filters = FeedFilters::from_user(&state.db, &headers, &state.config.jwt_secret).await?;
    let followed_dids = get_followed_dids(&state.db, &headers, &state.config.jwt_secret).await?;

    let mut posts: Vec<FeedPost> = Vec::new();
    let http = reqwest::Client::new();

    // Phase 1: Seed (fast, <3s)
    if query.phase.as_deref() != Some("full") {
        match sort {
            SortMode::Popular => {
                // Fetch from Bluesky hot-classic + Mastodon trending
                let (bluesky, mastodon) = tokio::join!(
                    fetch_bluesky_popular(&http, 100),
                    fetch_mastodon_trending_for_user(&state.db, &http, &headers, &state.config.jwt_secret, 40),
                );
                posts.extend(bluesky.unwrap_or_default());
                posts.extend(mastodon.unwrap_or_default());
                // Filter by interest hashtags
                posts = filter_by_interests(posts, &load_interests(&state.db, &headers, &state.config.jwt_secret).await?);
            }
            _ => {
                // Chronological/New: fetch from AppView DB (followed accounts)
                posts.extend(fetch_appview_follows(&state.db, &followed_dids, sort, cursor, 30).await?);
                // Also fetch Mastodon timeline
                posts.extend(fetch_mastodon_timeline_for_user(&state.db, &http, &headers, &state.config.jwt_secret, 30).await?);
            }
        }

        // Apply uniform filters
        posts.retain(|p| filters.should_keep(p));
        // Deduplicate
        posts = deduplicate(posts);
        // Sort
        sort.sort_posts(&mut posts);
        // Truncate to 30
        posts.truncate(30);

        let cursor = Cursor::from_oldest(&posts).encode();
        return Ok(Json(FeedResponse { items: posts, cursor, has_more: true, phase: Some("seed".to_string()) }));
    }

    // Phase 2: Full (background pre-fetch)
    let mut full_posts: Vec<FeedPost> = Vec::new();
    full_posts.extend(fetch_appview_follows(&state.db, &followed_dids, sort, cursor, 60).await?);
    full_posts.extend(fetch_appview_recent(&state.db, sort, cursor, 30).await?);
    // Apply filters, dedup, sort, paginate
    full_posts.retain(|p| filters.should_keep(p));
    full_posts = deduplicate(full_posts);
    sort.sort_posts(&mut full_posts);
    full_posts.truncate(60);

    let cursor = Cursor::from_oldest(&full_posts).encode();
    Ok(Json(FeedResponse { items: full_posts, cursor, has_more: true, phase: Some("full".to_string()) }))
}
```

### Cursor Pagination

```rust
// paginate.rs

#[derive(Debug, Clone)]
pub struct Cursor {
    pub created_at: String,
    pub uri: String,
}

impl Cursor {
    pub fn decode(raw: Option<&str>) -> Result<Option<Self>> {
        // Base64 decode JSON {"ca":"...","uri":"..."}
    }

    pub fn encode(&self) -> Option<String> {
        // Base64 encode JSON
    }

    pub fn from_oldest(posts: &[FeedPost]) -> Option<Self> {
        // Build cursor from oldest post in the list
    }

    pub fn sql_condition(&self) -> String {
        // "AND (created_at, uri) < ($1, $2)"
    }
}
```

## Implementation Plan

### Step 1: Create the feed module structure
- Create `bytescape-server/src/api/feed/` directory
- Create `mod.rs`, `sources.rs`, `normalize.rs`, `filter.rs`, `sort.rs`, `paginate.rs`
- Move the existing route handlers to `mod.rs`

### Step 2: Implement normalization (ONE path per source)
- `normalize_appview_post()` — for AppView DB rows (with embeds, media, handles, engagement)
- `normalize_bluesky_api_post()` — for Bluesky API responses (hot-classic feed)
- `normalize_mastodon_api_post()` — for Mastodon API responses (timeline, trending)
- Shared `parse_bluesky_embeds()` function used by both AppView and API normalization

### Step 3: Implement the filtering pipeline
- `FeedFilters` struct with `should_keep()` method
- Uniform application to ALL posts regardless of source or sort mode
- Filters: NSFW, muted, suspended, NULL handles, future-dated

### Step 4: Implement sort modes
- `SortMode` enum with `order_by()`, `time_filter()`, `sort_posts()` methods
- Each sort mode is a different ORDER BY, not a different code path

### Step 5: Implement source fetchers
- `fetch_appview_follows()` — AppView DB query by followed DIDs
- `fetch_appview_recent()` — AppView DB fallback query
- `fetch_bluesky_popular()` — Bluesky hot-classic feed API
- `fetch_mastodon_timeline()` — Mastodon home timeline API
- `fetch_mastodon_trending()` — Mastodon trending statuses API

### Step 6: Implement the combined_feed handler
- Clean data flow: fetch → normalize → filter → dedup → sort → paginate → response
- Seed phase (fast) + full phase (background pre-fetch)
- All sort modes use the same code path with different ORDER BY

### Step 7: Implement cursor pagination
- `Cursor` struct with encode/decode
- Works across all sort modes

### Step 8: Test
- Popular: Bluesky hot-classic + Mastodon trending, filtered by interests, with embeds
- Chronological: followed accounts from AppView DB, with proper handles (no @unknown)
- New: followed accounts sorted by indexed_at
- Load more: cursor pagination works across all sort modes
- Filters: NSFW, muted, suspended, NULL handles all filtered uniformly

## Key Principles

1. **ONE normalization path per source** — no duplicate FeedPost construction code
2. **Uniform filtering** — same filters applied to ALL posts regardless of source or sort mode
3. **Sort mode = ORDER BY** — not a different code path with different bugs
4. **No @unknown** — posts with NULL handles are skipped, not shown as @unknown
5. **No suspended accounts** — did:web accounts with no valid handle are filtered
6. **Embeds always parsed** — the shared `parse_bluesky_embeds()` function is used everywhere
7. **Cursor pagination** — works across all sort modes, no OFFSET
