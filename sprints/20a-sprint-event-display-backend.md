# Sprint 20a — Backend: Event Display Fixes + Interactions

**Target:** `bytescape-server/` (backend-executor)

---

## Target Scope

Fix three backend problems with the event feed: wrong sort order (reverse chronological), missing event description (`content_html`), and missing event pictures. Add event-specific social interactions (Like/Reaction/Favorite, Sharing, Commenting) on par with posts, reusing the existing `reactions` table and a new `event_comments` table.

---

## Background Context

The user reports four issues with the current Events tab:

1. **Sort order is backwards** — the feed shows the newest events first (reverse chronological). The user expects ascending chronological (oldest first). The "Upcoming" tab currently shows correct ascending order but the "Past" tab and "All" tab are descending.
2. **Event descriptions/content are missing** — the frontend shows no event description. The `content_html` column exists in the DB but is always `NULL` because the inbox handler only stores `content` and passes `None` for `content_html`.
3. **Event pictures are not showing** — the `picture_url` extraction in the inbox handler is too narrow (only checks `image` key). Needs to also check `attachment` array for ActivityPub `Image` or `Document` attachments.
4. **Events need Like/Share/Comment** — ActivityPub Event objects are first-class objects and should support social interactions. We already have `reactions` (emoji), `likes_count` for posts, and a comments endpoint for Lemmy posts. We'll add the same for events.

**Current state:**
- `src/db/events.rs:37-41` — `build_feed_query` orders "past" DESC and "all" DESC.
- `src/activitypub/inbox.rs:188-244` — Event handler stores `content` but passes `None` for `content_html`. `picture_url` only checks `obj.get("image")`.
- `src/api/events.rs:38-53` — `EventResponse` does not include `likes_count`, `shares_count`, `replies_count`, `reaction_counts`, `user_reaction`, or `content_html`.
- `src/db/reactions.rs` — The `reactions` table uses `post_id` as a loose string key. We can safely store event UUIDs in the same table (the `post_id` column is `TEXT`, not a foreign key constraint).
- No `event_comments` table exists, and no API endpoints for event comments.

---

## Required Changes

### 1. Fix event sorting to ascending chronological

**File:** `src/db/events.rs`

Lines 37-41 currently:
```rust
let order = match status {
    "upcoming" => "ORDER BY start_time ASC",
    "past" => "ORDER BY start_time DESC",
    _ => "ORDER BY COALESCE(start_time, created_at) DESC",
};
```

Change to:
```rust
let order = match status {
    "upcoming" => "ORDER BY start_time ASC",
    "past" => "ORDER BY start_time ASC",
    _ => "ORDER BY COALESCE(start_time, created_at) ASC",
};
```

This makes every tab sort oldest → newest for a true chronological timeline.

### 2. Capture `content_html` from AP inbox

**File:** `src/activitypub/inbox.rs`, inside the `object_type == "Event"` branch (lines 188-244).

Currently:
```rust
let event_content = obj.get("content").and_then(|v| v.as_str());
// ...
db::events::EventRow::upsert(
    ..., event_content, None, ...
)
```

Change to store the same `content` string in both `content` and `content_html` fields (AP Event `content` is typically HTML):
```rust
let event_content = obj.get("content").and_then(|v| v.as_str());
let content_html = event_content;  // same HTML content
// ...
db::events::EventRow::upsert(
    ..., event_content, content_html, ...
)
```

### 3. Improve `picture_url` extraction from AP inbox

**File:** `src/activitypub/inbox.rs`, inside the `object_type == "Event"` branch.

Current extraction (lines 205-207):
```rust
let picture_url = obj.get("image")
    .and_then(|v| v.get("url").or(Some(v)))
    .and_then(|v| v.as_str());
```

Replace with a more robust extraction that also searches `attachment`:
```rust
let picture_url = obj.get("image")
    .and_then(|v| v.get("url").or(Some(v)))
    .and_then(|v| v.as_str())
    .or_else(|| {
        obj.get("attachment")
            .and_then(|a| a.as_array())
            .and_then(|arr| {
                arr.iter().find(|a| {
                    let t = a.get("type").and_then(|t| t.as_str());
                    let mt = a.get("mediaType").and_then(|m| m.as_str());
                    t == Some("Image") || t == Some("Document")
                        || mt.map(|x| x.starts_with("image/")).unwrap_or(false)
                })
            })
            .and_then(|img| img.get("url").and_then(|u| u.as_str()))
    });
```

### 4. Enrich `EventResponse` with interaction counts

**File:** `src/api/events.rs`

Add new fields to `EventResponse` (around line 52, before the closing brace):
```rust
    pub content_html: Option<String>,
    pub likes_count: u32,
    pub shares_count: u32,
    pub replies_count: u32,
    pub reaction_counts: Option<std::collections::HashMap<String, u32>>,
    pub user_reaction: Option<String>,
```

Update `event_to_response` (around line 116) to:
1. Set `content_html` from `e.content_html.clone()`.
2. Query `db::reactions::ReactionRow::counts_for_posts` using the event's UUID string as the "post_id" key.
3. For API responses, look up the requesting user (if authenticated) and set `user_reaction`.

Since `event_to_response` currently takes `&db::events::EventRow` and `now`, it needs the `AppState` (or at least the db pool and jwt_secret) and optionally the user_id to do this lookup. Change the signature:

```rust
fn event_to_response(
    e: &db::events::EventRow,
    now: chrono::DateTime<chrono::Utc>,
    reaction_counts: &Option<std::collections::HashMap<String, u32>>,
    user_reaction: Option<String>,
) -> EventResponse
```

Then, in `list_events` and `discover_events`, after fetching the events list, batch-query reactions:

```rust
let event_ids: Vec<String> = events.iter().map(|e| e.id.to_string()).collect();
let reaction_counts_map = db::reactions::ReactionRow::counts_for_posts(&state.db, &event_ids).await.unwrap_or_default();
let user_reaction_map = if let Some(user_id) = maybe_user_id {
    db::reactions::ReactionRow::user_reactions_for_posts(&state.db, &event_ids, user_id).await.unwrap_or_default()
} else {
    std::collections::HashMap::new()
};
```

In `list_events` and `discover_events`, extract the requesting user from the `Authorization` header (if present). If absent, treat as anonymous (no user_reaction). Use `auth::validate_token` — same pattern as `rsvp_event`. Only the `eventsApi.list` path currently has no auth requirement, so adding this is a backward-compatible improvement.

Pass the counts into `event_to_response` per event:
```rust
let counts = reaction_counts_map.get(&e.id.to_string()).cloned();
let user_reaction = user_reaction_map.get(&e.id.to_string()).cloned();
event_to_response(e, now, &counts, user_reaction)
```

### 5. Add event reaction endpoints

**File:** `src/api/events.rs`

Add two new async handlers and wire them into `routes()`:

```rust
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/events", get(list_events))
        .route("/api/events/discover", get(discover_events))
        .route("/api/events/my-rsvps", get(my_rsvps))
        .route("/api/events/{event_id}/rsvp", post(rsvp_event).delete(remove_rsvp))
        .route("/api/events/{event_id}/reaction", post(add_reaction).delete(remove_reaction))
}
```

Implement `add_reaction`:
```rust
async fn add_reaction(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(event_id): Path<String>,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let emoji = body.get("emoji").and_then(|v| v.as_str()).unwrap_or("❤️");

    let event_uuid = Uuid::parse_str(&event_id)
        .map_err(|_| AppError::BadRequest("Invalid event ID".into()))?;

    // Verify event exists
    sqlx::query("SELECT 1 FROM events WHERE id = $1")
        .bind(event_uuid)
        .fetch_optional(&state.db)
        .await
        .map_err(AppError::from)?
        .ok_or_else(|| AppError::NotFound("Event not found".into()))?;

    db::reactions::ReactionRow::upsert(&state.db, &event_id, user_id, emoji).await?;

    let counts = db::reactions::ReactionRow::counts_for_posts(&state.db, &[event_id.clone()]).await.unwrap_or_default();
    let user_reaction = db::reactions::ReactionRow::user_reactions_for_posts(&state.db, &[event_id.clone()], user_id).await.unwrap_or_default();

    Ok(Json(serde_json::json!({
        "reaction_counts": counts.get(&event_id).cloned(),
        "user_reaction": user_reaction.get(&event_id).cloned(),
    })))
}
```

Implement `remove_reaction`:
```rust
async fn remove_reaction(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(event_id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let _event_uuid = Uuid::parse_str(&event_id)
        .map_err(|_| AppError::BadRequest("Invalid event ID".into()))?;

    db::reactions::ReactionRow::delete(&state.db, &event_id, user_id).await?;

    let counts = db::reactions::ReactionRow::counts_for_posts(&state.db, &[event_id.clone()]).await.unwrap_or_default();
    let user_reaction = db::reactions::ReactionRow::user_reactions_for_posts(&state.db, &[event_id.clone()], user_id).await.unwrap_or_default();

    Ok(Json(serde_json::json!({
        "reaction_counts": counts.get(&event_id).cloned(),
        "user_reaction": user_reaction.get(&event_id).cloned(),
    })))
}
```

Reuse the existing `db::reactions` module — no new table needed. The `post_id` TEXT column accepts any string ID, including event UUIDs.

### 6. Add event comments table + endpoint

**File:** `migrations/010_event_comments.sql` (new)

```sql
CREATE TABLE IF NOT EXISTS event_comments (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    event_id    UUID NOT NULL REFERENCES events(id) ON DELETE CASCADE,
    user_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    content     TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_event_comments_event_id ON event_comments(event_id);
CREATE INDEX IF NOT EXISTS idx_event_comments_user_id ON event_comments(user_id);
```

**File:** `src/db/event_comments.rs` (new)

```rust
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct EventCommentRow {
    pub id: Uuid,
    pub event_id: Uuid,
    pub user_id: Uuid,
    pub content: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl EventCommentRow {
    pub async fn create(
        pool: &PgPool,
        event_id: Uuid,
        user_id: Uuid,
        content: &str,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            INSERT INTO event_comments (event_id, user_id, content)
            VALUES ($1, $2, $3)
            RETURNING *
            "#,
        )
        .bind(event_id)
        .bind(user_id)
        .bind(content)
        .fetch_one(pool)
        .await
    }

    pub async fn list_for_event(
        pool: &PgPool,
        event_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            r#"
            SELECT * FROM event_comments
            WHERE event_id = $1
            ORDER BY created_at ASC
            LIMIT $2 OFFSET $3
            "#,
        )
        .bind(event_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
    }

    pub async fn delete(
        pool: &PgPool,
        comment_id: Uuid,
        user_id: Uuid,
    ) -> Result<u64, sqlx::Error> {
        sqlx::query(
            "DELETE FROM event_comments WHERE id = $1 AND user_id = $2"
        )
        .bind(comment_id)
        .bind(user_id)
        .execute(pool)
        .await
        .map(|r| r.rows_affected())
    }

    pub async fn count_for_event(pool: &PgPool, event_id: Uuid) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar("SELECT COUNT(*) FROM event_comments WHERE event_id = $1")
            .bind(event_id)
            .fetch_one(pool)
            .await
    }
}
```

**File:** `src/db/mod.rs`

Add:
```rust
pub mod event_comments;
const MIGRATIONS_010: &str = include_str!("../../migrations/010_event_comments.sql");
```

Wire `MIGRATIONS_010` into the migrations runner alongside the existing ones.

### 7. Add comments API endpoint

**File:** `src/api/events.rs`

Add to `routes()`:
```rust
.route("/api/events/{event_id}/comments", get(list_comments).post(post_comment))
.route("/api/events/{event_id}/comments/{comment_id}", delete(delete_comment))
```

Add response type:
```rust
#[derive(Debug, Serialize)]
pub struct EventCommentView {
    pub id: String,
    pub content: String,
    pub created_at: String,
    pub author: AuthorView,
}
```

Implement `list_comments`:
```rust
async fn list_comments(
    State(state): State<AppState>,
    Path(event_id): Path<String>,
    Query(query): Query<CommentsQuery>,
) -> Result<Json<Vec<EventCommentView>>, AppError> {
    let event_uuid = Uuid::parse_str(&event_id)
        .map_err(|_| AppError::BadRequest("Invalid event ID".into()))?;

    let limit = query.limit.unwrap_or(20).min(100);
    let offset = query.offset.unwrap_or(0);

    let rows = db::event_comments::EventCommentRow::list_for_event(&state.db, event_uuid, limit, offset).await?;

    let mut comments = Vec::new();
    for row in rows {
        let author = sqlx::query_as::<_, (String, Option<String>)>(
            "SELECT username, display_name FROM users WHERE id = $1"
        )
        .bind(row.user_id)
        .fetch_one(&state.db)
        .await
        .map(|(username, display_name)| AuthorView {
            handle: username.clone(),
            display_name: display_name.unwrap_or(username),
            avatar: None,
        })
        .unwrap_or(AuthorView { handle: "unknown".into(), display_name: "Unknown".into(), avatar: None });

        comments.push(EventCommentView {
            id: row.id.to_string(),
            content: row.content,
            created_at: row.created_at.to_rfc3339(),
            author,
        });
    }

    Ok(Json(comments))
}
```

Implement `post_comment`:
```rust
async fn post_comment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(event_id): Path<String>,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<EventCommentView>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let event_uuid = Uuid::parse_str(&event_id)
        .map_err(|_| AppError::BadRequest("Invalid event ID".into()))?;

    let content = body.get("content").and_then(|v| v.as_str())
        .ok_or_else(|| AppError::BadRequest("Missing content".into()))?;

    let row = db::event_comments::EventCommentRow::create(&state.db, event_uuid, user_id, content).await?;

    let author = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT username, display_name FROM users WHERE id = $1"
    )
    .bind(user_id)
    .fetch_one(&state.db)
    .await
    .map(|(username, display_name)| AuthorView {
        handle: username.clone(),
        display_name: display_name.unwrap_or(username),
        avatar: None,
    })
    .unwrap_or(AuthorView { handle: "unknown".into(), display_name: "Unknown".into(), avatar: None });

    Ok(Json(EventCommentView {
        id: row.id.to_string(),
        content: row.content,
        created_at: row.created_at.to_rfc3339(),
        author,
    }))
}
```

Implement `delete_comment`:
```rust
async fn delete_comment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((event_id, comment_id)): Path<(String, String)>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let comment_uuid = Uuid::parse_str(&comment_id)
        .map_err(|_| AppError::BadRequest("Invalid comment ID".into()))?;

    db::event_comments::EventCommentRow::delete(&state.db, comment_uuid, user_id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}
```

Add query structs:
```rust
#[derive(Debug, Deserialize)]
pub struct CommentsQuery {
    limit: Option<i64>,
    offset: Option<i64>,
}
```

And `AuthorView` if not already present in this file:
```rust
#[derive(Debug, Serialize)]
pub struct AuthorView {
    pub handle: String,
    pub display_name: String,
    pub avatar: Option<String>,
}
```

### 8. Update `EventResponse` to include `replies_count`

In `list_events` / `discover_events`, for each event also query comment count via `db::event_comments::EventCommentRow::count_for_event` and include it in the response. Batch this with a single query per request, or query per event (since count is a scalar, a `SELECT event_id, COUNT(*) ... WHERE event_id = ANY($1)` is better):

Add a helper in `src/db/event_comments.rs`:
```rust
pub async fn counts_for_events(pool: &PgPool, event_ids: &[Uuid]) -> Result<HashMap<Uuid, i64>, sqlx::Error> {
    let rows: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT event_id, COUNT(*) FROM event_comments WHERE event_id = ANY($1) GROUP BY event_id",
    )
    .bind(event_ids)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().collect())
}
```

Then in `list_events` / `discover_events`, after fetching events:
```rust
let event_uuids: Vec<Uuid> = events.iter().map(|e| e.id).collect();
let comment_counts = db::event_comments::EventCommentRow::counts_for_events(&state.db, &event_uuids).await.unwrap_or_default();
```

And in `event_to_response` set:
```rust
replies_count: *comment_counts.get(&e.id).unwrap_or(&0) as u32,
```

---

## Files to Modify

| File | Changes |
|------|---------|
| `migrations/010_event_comments.sql` | New — event_comments table |
| `src/db/event_comments.rs` | New — EventCommentRow CRUD |
| `src/db/mod.rs` | Add event_comments module + MIGRATIONS_010 |
| `src/db/events.rs` | Fix sort order: past → ASC, all → ASC |
| `src/activitypub/inbox.rs` | Store content_html; broaden picture_url extraction |
| `src/api/events.rs` | Add reaction_counts, user_reaction, likes_count, shares_count, replies_count, content_html to EventResponse; add reaction + comment endpoints; batch reaction/comment lookups |

---

## Verification

```bash
cd bytescape-server
cargo check
cargo test
```

### Expected behavior:
1. `cargo check` and `cargo test` pass.
2. `GET /api/events?status=past` returns events ordered oldest → newest.
3. `GET /api/events?status=all` returns events ordered oldest → newest.
4. Events received via AP inbox store `content_html` (same as `content`).
5. Events with `attachment` array containing `Image` or `Document` properly extract `picture_url`.
6. `GET /api/events` response now includes `content_html`, `likes_count`, `shares_count`, `replies_count`, `reaction_counts`, `user_reaction`.
7. `POST /api/events/{id}/reaction` with body `{ "emoji": "❤️" }` returns updated counts.
8. `GET /api/events/{id}/comments` returns empty array for events with no comments.
9. `POST /api/events/{id}/comments` with body `{ "content": "Looks fun!" }` creates a comment and returns it.

---

## Boundaries

- Do NOT modify the frontend.
- Do NOT create a new reactions table — reuse `reactions` (post_id TEXT is a loose key).
- Do NOT add AP outbound activities for event reactions/comments — local-only for now.
- Do NOT modify the existing `posts` table or feed API.
- Keep `shares_count` at `0` for now (no counting mechanism yet); include field for frontend compatibility.
- `likes_count` is derived from `reaction_counts` total (sum all emoji counts) or keep `0` — simpler to drive from frontend reaction counts.

---

## Post-Sprint Handoff

After this sprint completes, update `ROADMAP.md`:
- Mark "Event Display Fixes" as done.
- Mark "Event Interactions (local)" as done.
- Next: Wire event interactions into the frontend (Sprint 20b).
