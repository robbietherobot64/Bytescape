# Sprint 16a — Backend: AP Events (Inbox + Table + Follow)

**Target:** `bytescape-server/` (backend-executor)

---

## Target Scope

Implement real AP Event support. Handle `Create(Event)` activities in the AP inbox with proper field extraction. Create a new `events` database table. Auto-follow known event-federating instances so events flow into the system naturally. Provide an events API for the frontend firehose.

---

## Background Context

The AP inbox (`src/activitypub/inbox.rs:67-79`) handles `Create` activities but maps all unknown object types to `"microblog"`. It needs to recognize `"Event"` objects and extract `startTime`, `endTime`, `name`, `content`, `location` (Place object), `attributedTo`, and any `image`/`attachment`.

The `posts` table is NOT suitable for events — events have a different lifecycle (upcoming→past, RSVP tracking). A new `events` table is needed.

The AP follow system already works (`src/api/profile.rs:430-450` handles local follows, `src/api/profile.rs:452-480` handles remote). We can auto-follow event instances on startup or via an admin endpoint.

**Current files of interest:**
- `src/activitypub/inbox.rs:169-244` — `handle_create` processes incoming Create activities
- `src/activitypub/activities.rs` — has `follow()`, `undo()` functions
- `src/db/follows.rs` — `FollowRow` stores outgoing follows
- `src/api/profile.rs:430-480` — follow endpoint, local + remote delivery
- `src/db/actors.rs` — `ActorRow` has `increment_following`
- `src/db/delivery.rs` — `DeliveryRow::enqueue` for queuing AP deliveries

---

## Required Changes

### 1. Create `events` table (migration)

**File:** `migrations/004_events.sql` (new)

```sql
CREATE TABLE IF NOT EXISTS events (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ap_object_id    TEXT UNIQUE NOT NULL,
    attributed_to   TEXT NOT NULL,              -- AP actor URL of event creator
    name            TEXT NOT NULL,
    content         TEXT,                       -- plain text description
    content_html    TEXT,                       -- raw HTML from AP object
    start_time      TIMESTAMPTZ NOT NULL,
    end_time        TIMESTAMPTZ,
    location        JSONB,                      -- Place object: { name, latitude, longitude, address }
    source_url      TEXT,                       -- original event URL
    picture_url     TEXT,                       -- event banner/image
    source          TEXT NOT NULL,              -- 'activitypub' or instance identifier
    received_by     UUID NOT NULL REFERENCES users(id),  -- which user's inbox received this
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_events_start_time ON events(start_time);
CREATE INDEX IF NOT EXISTS idx_events_ap_object_id ON events(ap_object_id);
```

Register as `MIGRATIONS_004` in `src/db/mod.rs`.

### 2. Create `db/events.rs` module

**File:** `src/db/events.rs` (new)

```rust
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct EventRow {
    pub id: Uuid,
    pub ap_object_id: String,
    pub attributed_to: String,
    pub name: String,
    pub content: Option<String>,
    pub content_html: Option<String>,
    pub start_time: chrono::DateTime<chrono::Utc>,
    pub end_time: Option<chrono::DateTime<chrono::Utc>>,
    pub location: Option<Value>,              // JSONB Place
    pub source_url: Option<String>,
    pub picture_url: Option<String>,
    pub source: String,
    pub received_by: Uuid,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl EventRow {
    /// Upsert an event from an AP object (INSERT ON CONFLICT DO UPDATE)
    pub async fn upsert(pool: &PgPool, ...) -> Result<Self, sqlx::Error>;

    /// Paginated firehose of all events, ordered by start_time
    pub async fn feed(pool: &PgPool, status: &str, limit: i64, offset: i64) -> Result<Vec<Self>, sqlx::Error>;
    /// Count for pagination
    pub async fn feed_count(pool: &PgPool, status: &str) -> Result<i64, sqlx::Error>;
}
```

`upsert` — INSERT with ON CONFLICT (ap_object_id) DO UPDATE on start_time, end_time, location, name, content, picture_url.

`feed` — status="upcoming" → WHERE start_time > NOW() ORDER BY start_time ASC. status="past" → WHERE start_time <= NOW() ORDER BY start_time DESC. status="all" → ORDER BY COALESCE(start_time, created_at) DESC.

Register in `src/db/mod.rs`: add `pub mod events;`.

### 3. Handle `Event` objects in the AP inbox

**File:** `src/activitypub/inbox.rs` — `handle_create` function (line 169)

Extend the object type mapping:
```rust
let content_type = match object_type {
    "Page" | "Article" => "article",
    "Video" => "video",
    "Image" => "image",
    "Event" => "event",
    _ => "microblog",
};
```

When `object_type == "Event"`, extract event fields and store via `EventRow::upsert` instead of `PostRow::create`:

```rust
if object_type == "Event" {
    let name = obj.get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Untitled Event");
    let event_content = obj.get("content")
        .and_then(|v| v.as_str());
    let start_time = obj.get("startTime")
        .and_then(|v| v.as_str())
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc));
    let end_time = obj.get("endTime")
        .and_then(|v| v.as_str())
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc));
    let location = obj.get("location").cloned();  // keep as JSONB
    let attributed_to = obj.get("attributedTo")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");
    let picture_url = obj.get("image")
        .and_then(|v| v.get("url").or(Some(v)))
        .and_then(|v| v.as_str());
    let source_url = obj.get("id")
        .or(obj.get("url"))
        .and_then(|v| v.as_str());

    // format check: parse location if it's a Place object with name
    // Normalize: if location is a string, wrap as { name: string }

    if let Some(st) = start_time {
        db::events::EventRow::upsert(
            &state.db,
            &object_id,
            attributed_to,
            name,
            event_content,
            None, // content_html (we could strip HTML from content)
            st,
            end_time,
            location,
            source_url,
            picture_url,
            "activitypub",
            user.id,  // received_by = the recipient user
        ).await?;
    }
    // Return early — don't also store as post
    return Ok(());
}
// ... existing post storage for non-Event objects
```

### 4. Auto-follow event instances on startup

**File:** `src/api/event_sources.rs` (new)

List of known event-federating ActivityPub accounts/instances:

```rust
pub const EVENT_ACTORS: &[(&str, &str)] = &[
    // (domain, actor_handle) — instances known to federate events
    // Mobilizon instances have event actors
    ("mobilizon.fr", "@events"),
    ("mobilizon.pics", "@events"),
    // Add more as discovered
];
```

**File:** `src/main.rs` or new `src/event_bootstrap.rs`

On server startup, after DB connection, attempt to follow each event actor:

```rust
async fn bootstrap_event_follows(pool: &PgPool, config: &AppConfig) {
    // Get or create a "system" user for event ingestion
    let system_user = get_or_create_system_user(pool).await;
    
    for (domain, handle) in EVENT_ACTORS {
        let actor_url = format!("https://{}/{}", domain, handle);
        // Check if already following
        if !already_following(pool, system_user.id, &actor_url).await {
            // Build a Follow activity and deliver it
            follow_remote_actor(pool, system_user.id, &actor_url, domain).await;
        }
    }
}
```

For simplicity, use the FIRST user in the DB as the event receiver (no dedicated system user required). Skip if no users exist yet.

The follow delivery already exists in `src/api/profile.rs:452-480` — we can factor out and reuse the logic.

### 5. Add events API endpoint

**File:** `src/api/events.rs` (new)

```
GET /api/events?status=upcoming|past|all&limit=20&offset=0
```

Returns a paginated feed of events:

```rust
#[derive(Serialize)]
pub struct EventResponse {
    pub id: String,
    pub name: String,
    pub content: Option<String>,
    pub start_time: String,    // RFC3339
    pub end_time: Option<String>,
    pub location: Option<LocationView>,
    pub attributed_to: String,
    pub source_url: Option<String>,
    pub picture_url: Option<String>,
    pub source: String,
    pub is_upcoming: bool,
}

#[derive(Serialize)]
pub struct LocationView {
    pub name: Option<String>,
    pub address: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}
```

EventResponse extracts from EventRow and flattens the location JSONB into LocationView.

Queue response format:
```rust
pub struct EventsFeedResponse {
    pub items: Vec<EventResponse>,
    pub has_more: bool,
}
```

### 6. Register routes and modules

**File:** `src/api/mod.rs` — add `pub mod events;` and `.merge(events::routes())`

**File:** `src/db/mod.rs` — add `pub mod events;` and `MIGRATIONS_004`

---

## Files to Modify

| File | Changes |
|------|---------|
| `migrations/004_events.sql` | New — events table with start/end time, location JSONB, indexes |
| `src/db/events.rs` | New — EventRow struct, upsert(), feed(), feed_count() |
| `src/db/mod.rs` | Add pub mod events, MIGRATIONS_004 |
| `src/activitypub/inbox.rs` | Handle "Event" type in handle_create — extract fields, store to events table |
| `src/api/events.rs` | New — GET /api/events with status filter, EventResponse |
| `src/api/event_sources.rs` | New — known event actors list |
| `src/api/mod.rs` | Add pub mod events, merge routes |
| `src/main.rs` | Add bootstrap_event_follows() call on startup |

---

## Verification

```bash
cd bytescape-server
cargo check
cargo test
```

### Expected behavior:
1. Events received via AP inbox are stored in the `events` table
2. `GET /api/events?status=upcoming` returns future events
3. `GET /api/events?status=past` returns past events
4. Event fields (name, content, start_time, end_time, location, picture_url) are preserved
5. Bootstrap follows event actors on startup (no crash if unreachable)

---

## Boundaries

- Do NOT modify frontend code
- Do NOT implement RSVP (Join/Leave) — that's sprint 17
- Do NOT implement event creation UI
- Do NOT implement subscription-based filtering
- Do NOT poll REST APIs — events come only via AP inbox
- Keep event source list small (2-3 Mobilizon instances)
- Do NOT modify the `posts` table
- Events table is separate from posts
