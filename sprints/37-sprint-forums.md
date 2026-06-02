# Sprint 37 — Forums Framework

**Target:** `backend-executor` + `frontend-executor` | **Files:** `bytescape-server/` + `bytescape-frontend/`

## Background

Forums/topics/threads as a first-class feature. The threadiverse (Lemmy/Reddit-style) is Bytescape's native discussion format. This sprint builds a local forums system with the basic data model, API, and a Forums tab displaying threads aggregated from linked Lemmy communities plus local discussions.

## Backend Changes (`backend-executor`)

### 1. Migration for forums tables

**File:** `migrations/022_forums.sql` (NEW)

```sql
CREATE TABLE IF NOT EXISTS forum_topics (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    content TEXT NOT NULL,
    content_html TEXT,
    tags TEXT[] DEFAULT '{}',
    community TEXT,           -- e.g. "tech", "music", etc.
    pinned BOOLEAN DEFAULT false,
    locked BOOLEAN DEFAULT false,
    reply_count INTEGER DEFAULT 0,
    view_count INTEGER DEFAULT 0,
    last_reply_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS forum_replies (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    topic_id UUID NOT NULL REFERENCES forum_topics(id) ON DELETE CASCADE,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    content TEXT NOT NULL,
    content_html TEXT,
    parent_reply_id UUID REFERENCES forum_replies(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_forum_topics_community ON forum_topics(community);
CREATE INDEX IF NOT EXISTS idx_forum_topics_created ON forum_topics(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_forum_replies_topic ON forum_replies(topic_id);
```

Register in `src/db/mod.rs`:
```rust
const MIGRATIONS_022: &str = include_str!("../../migrations/022_forums.sql");
// Add to run_migrations() after MIGRATIONS_021
sqlx::raw_sql(MIGRATIONS_022).execute(pool).await.expect("Migration 022 failed");
```

### 2. Database layer

**File:** `src/db/forums.rs` (NEW)

```rust
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct TopicRow {
    pub id: Uuid, pub user_id: Uuid, pub title: String, pub content: String,
    pub content_html: Option<String>, pub tags: Vec<String>, pub community: Option<String>,
    pub pinned: bool, pub locked: bool, pub reply_count: i32, pub view_count: i32,
    pub last_reply_at: Option<chrono::DateTime<chrono::Utc>>, pub created_at: chrono::DateTime<chrono::Utc>,
}

impl TopicRow {
    pub async fn create(pool: &PgPool, user_id: Uuid, title: &str, content: &str, community: Option<&str>, tags: &[String]) -> Result<Self, sqlx::Error> { ... }
    pub async fn list(pool: &PgPool, community: Option<&str>, limit: i64, offset: i64) -> Result<Vec<Self>, sqlx::Error> { ... }
    pub async fn find_by_id(pool: &PgPool, id: Uuid) -> Result<Option<Self>, sqlx::Error> { ... }
}

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct ReplyRow {
    pub id: Uuid, pub topic_id: Uuid, pub user_id: Uuid, pub content: String,
    pub content_html: Option<String>, pub parent_reply_id: Option<Uuid>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl ReplyRow {
    pub async fn create(pool: &PgPool, topic_id: Uuid, user_id: Uuid, content: &str, parent_id: Option<Uuid>) -> Result<Self, sqlx::Error> { ... }
    pub async fn list_for_topic(pool: &PgPool, topic_id: Uuid, limit: i64, offset: i64) -> Result<Vec<Self>, sqlx::Error> { ... }
}
```

Register in `src/db/mod.rs`: `pub mod forums;`

### 3. API routes

**File:** `src/api/forums.rs` (NEW)

```
GET    /api/forums/topics?community=&limit=20&offset=0  — list topics
POST   /api/forums/topics  — create topic {title, content, community?, tags[]}
GET    /api/forums/topics/{id}  — get topic detail
POST   /api/forums/topics/{id}/replies  — add reply {content, parent_reply_id?}
GET    /api/forums/topics/{id}/replies?limit=20&offset=0  — list replies
```

Register in `src/api/mod.rs`: `pub mod forums;` + `.merge(forums::routes())`

## Frontend Changes (`frontend-executor`)

### 4. Forums tab screen

**File:** `screens/ForumsScreen.tsx` (NEW)

```tsx
// 3-column layout (280px | 1fr | 300px)
// Left: community sidebar (all, tech, music, gaming, etc.)
// Center: topic list with title, tags, reply count, timestamp
// Click topic -> expand to show replies (thread view)
// Top: "New Topic" button
```

### 5. Register tab + API

**File:** `App.tsx` — add `{ id: 'forums', label: 'Forums' }` tab
**File:** `api.ts` — add `forumsApi` with list, createTopic, getTopic, addReply, listReplies
**File:** `styles.css` — forums layout styles

## Files to Modify

| File | Change |
|------|--------|
| `migrations/022_forums.sql` | **(NEW)** Create forum_topics + forum_replies tables |
| `src/db/forums.rs` | **(NEW)** TopicRow + ReplyRow CRUD |
| `src/db/mod.rs` | Add pub mod + migration |
| `src/api/forums.rs` | **(NEW)** REST endpoints |
| `src/api/mod.rs` | Register forums routes |
| `src/screens/ForumsScreen.tsx` | **(NEW)** Forums UI |
| `src/App.tsx` | Add Forums tab |
| `src/utils/api.ts` | Add forumsApi |
| `src/styles.css` | Forums styles |

## Verification

```bash
cd bytescape-server && cargo clippy -- -D warnings && cargo test
cd bytescape-frontend && npx tsc --noEmit && npm run build
```

## Boundaries

- Lemmy community aggregation is future work — this sprint builds local-only forum
- No ActivityPub federation for forums yet
- No moderation tools (pinning/locking fields exist but no UI yet)
- No nested thread view (flat replies only)
