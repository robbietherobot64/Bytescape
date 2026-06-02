# Sprint 30a — RSS Feed System & Archive Import Backend

**Target scope:** `bytescape-server/` (backend-executor)

**Background context:**

Currently Bytescape supports pulling live content from Bluesky, Mastodon and Lemmy via linked accounts and interest-based subscriptions. The user wants to add:
1. **RSS feed ingestion** — subscribe to arbitrary RSS/Atom URLs, poll them periodically, and serve items via the feed API
2. **Google Takeout archive import** — upload a ZIP/JSON export and import posts into the local `posts` table with `source = 'google'`
3. **Profile feed filtering** — so imported archive posts can be browsed separately from native posts

The `posts` table already has a `source` column and `is_imported` boolean. Existing DB methods (`db::posts::PostRow::public_feed`, `db::posts::PostRow::feed`) stub their `_source` parameter with `Option<&str>` but never use it. We need to wire that up.

The `subscriptions` table tracks sidebar categories but doesn't have an `url` column or an RSS-specific category. We need to extend it.

The frontend `FeedLayout` sidebar renders four fixed categories (`follows`, `feeds`, `hashtags`, `subscriptions`). We must make the backend return RSS subscriptions under a new category.

---

## Required changes

### 1. Migration: Extend `subscriptions` and create `rss_feed_items` table

**File:** `bytescape-server/migrations/020_rss_subscriptions.sql`

```sql
-- Extend subscriptions table for RSS feeds
ALTER TABLE subscriptions
  ADD COLUMN IF NOT EXISTS url TEXT,
  ADD COLUMN IF NOT EXISTS last_fetched_at TIMESTAMPTZ,
  ADD COLUMN IF NOT EXISTS fetch_error TEXT;

-- Index for fast RSS subscription lookup
CREATE INDEX IF NOT EXISTS idx_subscriptions_url ON subscriptions(url);

-- Table for cached RSS feed items (acts as a normalized post cache)
CREATE TABLE IF NOT EXISTS rss_feed_items (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    subscription_id UUID NOT NULL REFERENCES subscriptions(id) ON DELETE CASCADE,
    user_id         UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    guid            TEXT NOT NULL,
    title           TEXT,
    link            TEXT,
    description     TEXT,
    author          TEXT,
    pub_date        TIMESTAMPTZ NOT NULL,
    content         TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(subscription_id, guid)
);

CREATE INDEX IF NOT EXISTS idx_rss_items_subscription ON rss_feed_items(subscription_id);
CREATE INDEX IF NOT EXISTS idx_rss_items_user_date ON rss_feed_items(user_id, pub_date DESC);
```

### 2. Migration: Extend `posts` table for archive imports

**File:** `bytescape-server/migrations/021_post_archive_fields.sql`

```sql
-- Add original_platform enum column + import_batch_id for archive grouping
CREATE TYPE IF NOT EXISTS post_platform AS ENUM (
  'bytescape', 'bluesky', 'mastodon', 'lemmy', 'google', 'facebook', 'instagram', 'x', 'rss', 'unknown'
);

ALTER TABLE posts
  ADD COLUMN IF NOT EXISTS original_platform post_platform DEFAULT 'bytescape',
  ADD COLUMN IF NOT EXISTS import_batch_id UUID;

-- Index for fast profile feed filtering by platform + date
CREATE INDEX IF NOT EXISTS idx_posts_user_platform_ts ON posts(user_id, original_platform, original_ts DESC);
```

### 3. Register new migrations in `db/mod.rs`

**File:** `bytescape-server/src/db/mod.rs`

Add two new `const` strings for migrations `020` and `021`, and call `sqlx::query(MIGRATIONS_020).execute(...)` and `MIGRATIONS_021` inside `run_migrations`.

### 4. DB layer: `db::subscriptions` — add `find_by_category` for `rss` category

**File:** `bytescape-server/src/db/subscriptions.rs`

The existing `find_by_category` already works generically, but verify it returns RSS subscriptions when `category = 'rss'`.

Add methods:
```rust
pub async fn find_by_source(pool: &PgPool, user_id: Uuid, source: &str) -> Result<Vec<Self>, sqlx::Error> { ... }
```

### 5. DB layer: New `db::rss` module

**File:** `bytescape-server/src/db/rss.rs`

```rust
use sqlx::PgPool;
use uuid::Uuid;
use chrono::{DateTime, Utc};
use serde_json::Value;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct RssFeedItemRow {
    pub id: Uuid,
    pub subscription_id: Uuid,
    pub user_id: Uuid,
    pub guid: String,
    pub title: Option<String>,
    pub link: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
    pub pub_date: DateTime<Utc>,
    pub content: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl RssFeedItemRow {
    pub async fn create(
        pool: &PgPool,
        subscription_id: Uuid,
        user_id: Uuid,
        guid: &str,
        title: Option<&str>,
        link: Option<&str>,
        description: Option<&str>,
        author: Option<&str>,
        pub_date: DateTime<Utc>,
        content: Option<&str>,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            INSERT INTO rss_feed_items (subscription_id, user_id, guid, title, link, description, author, pub_date, content)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            ON CONFLICT (subscription_id, guid) DO UPDATE SET
                title = EXCLUDED.title,
                description = EXCLUDED.description,
                content = EXCLUDED.content,
                pub_date = EXCLUDED.pub_date
            RETURNING *
            "#
        )
        .bind(subscription_id).bind(user_id).bind(guid).bind(title).bind(link).bind(description).bind(author).bind(pub_date).bind(content)
        .fetch_one(pool)
        .await
    }

    pub async fn feed_for_user(pool: &PgPool, user_id: Uuid, limit: i64, offset: i64) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM rss_feed_items WHERE user_id = $1 ORDER BY pub_date DESC LIMIT $2 OFFSET $3"
        )
        .bind(user_id).bind(limit).bind(offset)
        .fetch_all(pool)
        .await
    }

    pub async fn delete_by_subscription(pool: &PgPool, subscription_id: Uuid) -> Result<u64, sqlx::Error> {
        let result = sqlx::query("DELETE FROM rss_feed_items WHERE subscription_id = $1")
            .bind(subscription_id)
            .execute(pool)
            .await?;
        Ok(result.rows_affected())
    }
}
```

Register `pub mod rss;` in `db/mod.rs`.

### 6. Update `PostRow` to use newly added `source`/`content_type` parameters

**File:** `bytescape-server/src/db/posts.rs`

Existing `feed()` and `public_feed()` methods have unused `_source` and `_content_type` params.

Update `feed`:
```rust
pub async fn feed(
    pool: &PgPool, user_id: Uuid, limit: i64, offset: i64,
    content_type: Option<&str>, source: Option<&str>,
) -> Result<Vec<Self>, sqlx::Error> {
    let mut sql = String::from(
        "SELECT p.* FROM posts p WHERE p.user_id = $1 AND p.visibility = 'public' "
    );
    let mut params: Vec<&(dyn sqlx::Encode<'_, sqlx::Postgres> + sqlx::Type<sqlx::Postgres>)> = vec![user_id];
    if let Some(ct) = content_type { sql.push_str(" AND p.content_type = $2 "); params.push(ct); }
    if let Some(s) = source { sql.push_str(&format!(" AND p.source = ${} ", params.len() + 1)); params.push(s); }
    sql.push_str("ORDER BY p.original_ts DESC LIMIT $"); sql.push_str(&(params.len() + 1).to_string()); sql.push(' ');
    sql.push_str("OFFSET $"); sql.push_str(&(params.len() + 2).to_string());
    // ...bind dynamically...
}
```

Similarly update `public_feed`, `public_feed_count` to accept `source_filter: Option<&str>` and apply it.

### 7. API: RSS Subscription Management

**File:** `bytescape-server/src/api/rss.rs` (new)

Endpoints:
- `GET /api/rss/subscriptions` — list all RSS/Atom subscriptions for authenticated user (category = 'rss')
- `POST /api/rss/subscriptions` — add a new RSS feed URL, validate it by fetching and parsing the feed, create subscription row with `source='rss'`, `category='rss'`, `url=...`, `label=feed title or domain`
- `DELETE /api/rss/subscriptions/{id}` — delete subscription + cascade delete `rss_feed_items`
- `GET /api/rss/feed` — return aggregated RSS items for user as `FeedResponse` (normalized to `FeedPost`)

Parsing: Add `rss = "2"` to `Cargo.toml`. Use the `rss` crate to parse XML into `rss::Channel`. Extract `<item>` elements.

Normalization (`rss_item_to_feed_post`):
```rust
FeedPost {
    id: rss_item.guid.clone().unwrap_or_else(|| rss_item.link.clone().unwrap_or_default()),
    source: "rss".to_string(),
    author: AuthorInfo { handle: rss_item.author.clone().unwrap_or_else(|| "RSS".to_string()), display_name: None, avatar: None },
    content: rss_item.description.clone().unwrap_or_default(),
    content_type: "short".to_string(),
    media: vec![],
    embeds: vec![],
    likes_count: 0,
    shares_count: 0,
    replies_count: 0,
    created_at: rss_item.pub_date.map(|d| d.to_rfc3339()).unwrap_or_else(|| chrono::Utc::now().to_rfc3339()),
    url: rss_item.link.clone(),
    thread_id: None,
    start_time: None,
    end_time: None,
    location: None,
    reaction_counts: None,
    user_reaction: None,
    cid: None,
    author_url: None,
}
```

### 8. API: RSS Background Polling Service

**File:** `bytescape-server/src/api/rss_sync.rs` (new)

`pub fn start_rss_sync(state: AppState)` — spawn a Tokio interval task (every 5 minutes = 300s):
1. Query `subscriptions` where `source = 'rss' AND enabled = true`
2. For each subscription:
   a. Fetch URL via `reqwest`
   b. Parse XML with `rss::Channel::read_from(xml_bytes.as_slice())`
   c. For each `<item>` with a `<guid>` (fall back to `<link>`):
      - Insert/update into `rss_feed_items`
   d. Update `subscriptions.last_fetched_at = NOW()` and clear `fetch_error`
   e. On fetch/parse error, store error text in `subscriptions.fetch_error`

Call `start_rss_sync(state.clone());` in `main.rs` right after `api::bluesky_chat::start_background_sync`.

### 9. API: Google Takeout Archive Import

**File:** `bytescape-server/src/api/import.rs` (new)

Endpoints:
- `POST /api/import/google` — multipart upload of a ZIP file.
  1. Save uploaded ZIP to a temporary file.
  2. Use `zip::ZipArchive` to find `Takeout/Google+ Stream/Posts/*.json` (or similar depending on format).
  3. Parse each JSON file, extracting posts with `content`, `creationTime`, `link`, etc.
  4. For each valid post, create a `PostRow` with:
     - `source = "google"`
     - `content = json!([{"type": "text", "text": post_content}])`
     - `original_ts = creationTime as DateTime<Utc>`
     - `is_imported = true`
     - `visibility = 'public'`
     - `import_session_id = new_import_session.id`
  5. Create an `import_sessions` row with `source = "google"`, track `total_posts` / `imported_posts`.
  6. Return JSON: `{ imported: N, session_id: "...", errors: [...] }`

Dependency: Add `zip = "2"` to `Cargo.toml`.

### 10. API: Update `/api/profile/{username}/feed` to support `source` and `date_from`/`date_to` query params

**File:** `bytescape-server/src/api/profile.rs`

Update `FeedQuery` struct:
```rust
#[derive(Debug, Deserialize)]
struct FeedQuery {
    limit: Option<i64>,
    offset: Option<i64>,
    source: Option<String>,
    date_from: Option<String>, // "YYYY-MM-DD"
    date_to: Option<String>,   // "YYYY-MM-DD"
}
```

In `public_feed`:
1. Pass `query.source.as_deref()` into `PostRow::public_feed`
2. Implement date filtering at the SQL level in `PostRow::public_feed`:
   ```sql
   AND ($4::timestamptz IS NULL OR p.original_ts >= $4)
   AND ($5::timestamptz IS NULL OR p.original_ts <= $5)
   ```

### 11. API: Update `/api/posts` (optional, for delete/archive management)

**File:** `bytescape-server/src/api/posts.rs`

Ensure existing `POST /api/posts` (composer) creates posts with `original_platform = 'bytescape'`.
Ensure `delete` endpoint still works and doesn't accidentally delete import sessions.

### 12. Wire new routes into `api/mod.rs`

**File:** `bytescape-server/src/api/mod.rs`

```rust
pub mod rss;
pub mod import;
```

Add `.merge(rss::routes())` and `.merge(import::routes())` in `routes()`.

### 13. Update `Cargo.toml`

**File:** `bytescape-server/Cargo.toml`

Add under `[dependencies]`:
```toml
rss = "2"
zip = { version = "2", default-features = false, features = ["deflate"] }
```

---

## Files to modify

| File | Description |
|------|-------------|
| `migrations/020_rss_subscriptions.sql` | New migration |
| `migrations/021_post_archive_fields.sql` | New migration |
| `src/db/mod.rs` | Register migrations + rss module |
| `src/db/rss.rs` | New DB module for RSS items |
| `src/db/posts.rs` | Wire up `source` and date params |
| `src/api/rss.rs` | New API: RSS CRUD + feed aggregation |
| `src/api/rss_sync.rs` | New background polling service |
| `src/api/import.rs` | New API: Google Takeout ZIP import |
| `src/api/profile.rs` | Add `source`/`date_from`/`date_to` to `FeedQuery` and SQL |
| `src/api/mod.rs` | Register rss + import routes |
| `src/main.rs` | Start RSS background sync |
| `Cargo.toml` | Add `rss` and `zip` crates |

## Verification

1. Run migrations: `cargo run` → DB should migrate successfully
2. Add RSS subscription via POST `/api/rss/subscriptions` with body `{"url":"https://feeds.bbci.co.uk/news/rss.xml"}` → should return subscription with label and category `rss`
3. Wait up to 5 minutes or manually hit GET `/api/rss/feed` → should see RSS items as `FeedPost` with `source: "rss"`
4. Upload Google Takeout ZIP to `/api/import/google` → should return `{ imported: N }` and create `posts` rows with `source = "google"`, `is_imported = true`
5. GET `/api/profile/{username}/feed?source=google` → only shows imported archive posts
6. GET `/api/profile/{username}/feed?date_from=2024-01-01&date_to=2024-12-31` → only shows posts in that date range
7. Build passes: `cargo build --release`

## Boundaries

- Do NOT touch the frontend yet (that's Sprint 30b).
- Do NOT implement OAuth for X/Instagram/Facebook (out of scope per user).
- Do NOT attempt to fetch media from Google Takeout (photos not yet supported in this sprint).
- RSS polling should be fire-and-forget; do NOT implement persistent job queues or dead-letter handling.
- Only Google Takeout JSON format is supported for imports; not ActivityPub export or Twitter archive.
- Do NOT modify existing Bluesky/Mastodon/Lemmy feed normalization logic.

## Post-sprint handoff

After Sprint 30a completes successfully, ROADMAP.md should be updated to mark:
- RSS feed backend as Done
- Google Takeout archive import backend as Done
- Profile feed filtering backend as Done

And then proceed to Sprint 30b (frontend integration).
