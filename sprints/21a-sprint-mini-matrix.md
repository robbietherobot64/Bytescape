# Sprint 21a — Backend: Mini-Matrix Federation Engine

**Target:** `bytescape-server/` (backend-executor)

**Sprint number:** 21a

---

## Target Scope

Implement a minimal Matrix-compatible Client-Server (C-S) API surface directly inside our existing Axum backend. This "Mini-Matrix" engine will not be a full homeserver; it will be a lightweight, custom implementation of the Matrix protocol endpoints required for a chat client (specifically `matrix-js-sdk`) to authenticate, discover rooms, sync events, and send messages. It will be deeply integrated with Bytescape's existing JWT auth, user database, and Ed25519 identity, with a clear extensibility path toward full Matrix federation in future sprints.

**Why a custom "Mini-Matrix"?**

Research into full homeservers (Synapse, Conduit) showed that embedding one inside our existing Axum app is architecturally infeasible and would create massive operational complexity (separate DBs, reverse proxy rules, auth bridges). A custom C-S API surface gives us full control over data, deep integration with our existing user/friend graph, and avoids duplicating complex Matrix server logic we don't need for a V1 chat. We implement exactly the endpoints `matrix-js-sdk` needs to function.

---

## Background Context

**Current State:**
- `bytescape-server` is a single Axum app with JWT auth. No WebSocket or Matrix infrastructure exists.
- Database has `users`, `ap_actors`, `follows`, etc. No chat-specific tables.
- `config.rs` loads the JWT secret and domain from env vars.
- The frontend (`SocialPanel.tsx`) has a hardcoded chat placeholder.

**Matrix Integration Strategy:**
- `matrix-js-sdk` will talk to our Axum server as if it were a Matrix homeserver.
- Auth will use `org.matrix.login.jwt` — our existing JWT tokens will be validated in the Mini-Matrix middleware.
- User IDs will map directly to Bytescape usernames: `@{username}:{domain}` (e.g., `@alice:bytescape.social`).
- Rooms will be mapped to Bytescape "friend pairs" or future group chat concepts.
- We will serve `/.well-known/matrix/client` so clients auto-discover us.

---

## Required Changes

### 1. Serve `/.well-known/matrix/client`

**File:** `src/api/mod.rs`

Add a new route before the existing API merge:
```rust
.route("/.well-known/matrix/client", get(matrix_well_known));
```

**New Handler (in `src/api/matrix.rs` or a new `matrix/mod.rs`):**
```rust
async fn matrix_well_known() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "m.homeserver": {
            "base_url": format!("https://{}", APP_CONFIG.domain)
        },
        "m.identity_server": {
            "base_url": format!("https://{}", APP_CONFIG.domain)
        }
    }))
}
```

### 2. Add Matrix Database Schema

**New file:** `migrations/011_matrix.sql`

```sql
-- Matrix Events (messages, room state, membership changes)
CREATE TABLE IF NOT EXISTS matrix_events (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    room_id         TEXT NOT NULL,
    event_id        TEXT NOT NULL UNIQUE,
    sender          TEXT NOT NULL, -- e.g., @alice:bytescape.social
    event_type      TEXT NOT NULL, -- e.g., m.room.message, m.room.member
    state_key       TEXT,          -- only for state events
    content         JSONB NOT NULL,
    origin_server_ts BIGINT NOT NULL DEFAULT (EXTRACT(EPOCH FROM NOW()) * 1000)::bigint,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_matrix_events_room_ordered ON matrix_events(room_id, origin_server_ts DESC);
CREATE INDEX IF NOT EXISTS idx_matrix_events_type ON matrix_events(event_type);

-- Matrix Room Membership (lightweight state store)
CREATE TABLE IF NOT EXISTS matrix_room_members (
    room_id         TEXT NOT NULL,
    user_id         TEXT NOT NULL,
    membership      TEXT NOT NULL DEFAULT 'join', -- join, invite, leave, ban
    display_name    TEXT,
    avatar_url      TEXT,
    joined_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (room_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_matrix_room_members_user ON matrix_room_members(user_id);

-- Sync Tokens (opaque since tokens for /sync)
CREATE TABLE IF NOT EXISTS matrix_sync_tokens (
    id              BIGSERIAL PRIMARY KEY,
    token           TEXT NOT NULL UNIQUE,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
```

**File:** `src/db/mod.rs`

Add module and migration:
```rust
pub mod matrix;
const MIGRATIONS_011: &str = include_str!("../../migrations/011_matrix.sql");
```
Wire into `run_migrations`.

### 3. Create `src/db/matrix.rs` — DB Operations

```rust
//! Matrix-specific database operations.

use sqlx::{PgPool, Row};
use serde_json::Value;

pub async fn create_room(pool: &PgPool, room_id: &str, creator_id: &str) -> Result<(), sqlx::Error> {
    // Insert the room creation event
    let content = serde_json::json!({"creator": creator_id});
    create_event(pool, room_id, &format!("${}", uuid::Uuid::new_v4()), creator_id, "m.room.create", Some(""), &content).await?;
    // Auto-join creator
    join_room(pool, room_id, creator_id).await?;
    Ok(())
}

pub async fn join_room(pool: &PgPool, room_id: &str, user_id: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO matrix_room_members (room_id, user_id, membership) VALUES ($1, $2, 'join')
         ON CONFLICT (room_id, user_id) DO UPDATE SET membership = 'join'"
    )
    .bind(room_id)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn create_event(
    pool: &PgPool,
    room_id: &str,
    event_id: &str,
    sender: &str,
    event_type: &str,
    state_key: Option<&str>,
    content: &Value,
) -> Result<uuid::Uuid, sqlx::Error> {
    let row = sqlx::query(
        "INSERT INTO matrix_events (room_id, event_id, sender, event_type, state_key, content) 
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING id"
    )
    .bind(room_id)
    .bind(event_id)
    .bind(sender)
    .bind(event_type)
    .bind(state_key)
    .bind(content)
    .fetch_one(pool)
    .await?;
    Ok(row.get(0))
}

pub async fn get_room_events_since(
    pool: &PgPool,
    room_id: &str,
    since_ts: i64,
    limit: i64,
) -> Result<Vec<MatrixEventRow>, sqlx::Error> {
    sqlx::query_as::<_, MatrixEventRow>(
        "SELECT * FROM matrix_events 
         WHERE room_id = $1 AND origin_server_ts > $2 
         ORDER BY origin_server_ts ASC LIMIT $3"
    )
    .bind(room_id)
    .bind(since_ts)
    .bind(limit)
    .fetch_all(pool)
    .await
}

pub async fn get_room_messages(
    pool: &PgPool,
    room_id: &str,
    from_ts: i64,
    limit: i64,
    dir: &str, -- "b" for backwards
) -> Result<Vec<MatrixEventRow>, sqlx::Error> {
    let query = if dir == "b" {
        "SELECT * FROM matrix_events WHERE room_id = $1 AND origin_server_ts < $2 
         ORDER BY origin_server_ts DESC LIMIT $3"
    } else {
        "SELECT * FROM matrix_events WHERE room_id = $1 AND origin_server_ts > $2 
         ORDER BY origin_server_ts ASC LIMIT $3"
    };
    sqlx::query_as::<_, MatrixEventRow>(query)
        .bind(room_id)
        .bind(from_ts)
        .bind(limit)
        .fetch_all(pool)
        .await
}

pub async fn get_user_rooms(pool: &PgPool, user_id: &str) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT room_id FROM matrix_room_members WHERE user_id = $1 AND membership = 'join'")
        .bind(user_id)
        .fetch_all(pool)
        .await
}

#[derive(Debug, Clone, sqlx::FromRow, serde::Serialize)]
pub struct MatrixEventRow {
    pub id: uuid::Uuid,
    pub room_id: String,
    pub event_id: String,
    pub sender: String,
    pub event_type: String,
    pub state_key: Option<String>,
    pub content: Value,
    pub origin_server_ts: i64,
    pub created_at: chrono::DateTime<chrono::Utc>,
}
```

### 4. Create `src/api/matrix.rs` — Mini-Matrix API Handlers

**File:** `src/api/matrix.rs` (new)

This entire file is new. It will contain all Matrix C-S API routes.

```rust
use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    response::Json,
    routing::{get, post, put},
    Router,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

use crate::{AppState, AppError, auth};
use crate::db::matrix;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/:api_version/login", post(login))
        .route("/:api_version/account/whoami", get(whoami))
        .route("/:api_version/createRoom", post(create_room))
        .route("/:api_version/rooms/:room_id/join", post(join_room))
        .route("/:api_version/rooms/:room_id/invite", post(invite))
        .route("/:api_version/rooms/:room_id/messages", get(room_messages))
        .route("/:api_version/rooms/:room_id/send/:event_type/:txn_id", put(send_message))
        .route("/:api_version/sync", get(sync))
}

// === Auth / Identity ===

#[derive(Deserialize)]
struct LoginRequest {
    #[serde(rename = "type")]
    login_type: String,
    token: Option<String>,
}

#[derive(Serialize)]
struct LoginResponse {
    user_id: String,
    access_token: String,
    device_id: String,
    home_server: String,
}

async fn login(
    State(state): State<AppState>,
    Json(body): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {
    if body.login_type != "org.matrix.login.jwt" {
        return Err(AppError::BadRequest("Only org.matrix.login.jwt is supported".into()));
    }
    let token = body.token.ok_or_else(|| AppError::Auth("Missing token".into()))?;
    
    // Validate our existing JWT
    let claims = auth::validate_token(&token, &state.config.jwt_secret)
        .map_err(|_| AppError::Auth("Invalid token".into()))?;
    
    let user_id = format!("@{}:{}", claims.sub, state.config.domain);
    
    Ok(Json(LoginResponse {
        user_id: user_id.clone(),
        access_token: token, // Re-use the Bytescape JWT as the Matrix access token
        device_id: "bytescape_web".to_string(),
        home_server: state.config.domain.clone(),
    }))
}

#[derive(Serialize)]
struct WhoamiResponse {
    user_id: String,
}

async fn whoami(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<WhoamiResponse>, AppError> {
    let user_id = extract_matrix_user(&headers, &state.config.jwt_secret, &state.config.domain)?;
    Ok(Json(WhoamiResponse { user_id }))
}

// === Room Management ===

#[derive(Deserialize)]
struct CreateRoomRequest {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    topic: Option<String>,
    #[serde(default)]
    invite: Vec<String>,
}

#[derive(Serialize)]
struct CreateRoomResponse {
    room_id: String,
}

async fn create_room(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateRoomRequest>,
) -> Result<Json<CreateRoomResponse>, AppError> {
    let user_id = extract_matrix_user(&headers, &state.config.jwt_secret, &state.config.domain)?;
    let room_id = format!("!{}:{}", uuid::Uuid::new_v4(), state.config.domain);
    
    matrix::create_room(&state.db, &room_id, &user_id).await?;
    
    if let Some(name) = &body.name {
        matrix::create_event(&state.db, &room_id, &format!("${}", uuid::Uuid::new_v4()), 
            &user_id, "m.room.name", Some(""), &serde_json::json!({"name": name})).await?;
    }

    for invited in &body.invite {
        matrix::join_room(&state.db, &room_id, invited).await?;
    }
    
    Ok(Json(CreateRoomResponse { room_id }))
}

async fn join_room(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(room_id): Path<String>,
) -> Result<Json<Value>, AppError> {
    let user_id = extract_matrix_user(&headers, &state.config.jwt_secret, &state.config.domain)?;
    matrix::join_room(&state.db, &room_id, &user_id).await?;
    Ok(Json(serde_json::json!({"room_id": room_id})))
}

#[derive(Deserialize)]
struct InviteRequest {
    user_id: String,
}

async fn invite(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(room_id): Path<String>,
    Json(body): Json<InviteRequest>,
) -> Result<Json<Value>, AppError> {
    let _user_id = extract_matrix_user(&headers, &state.config.jwt_secret, &state.config.domain)?;
    matrix::join_room(&state.db, &room_id, &body.user_id).await?; // In Mini-Matrix, invite = auto-join
    Ok(Json(serde_json::json!({})))
}

// === Messages ===

#[derive(Deserialize)]
struct RoomMessagesQuery {
    #[serde(default = "default_limit")]
    limit: i64,
    #[serde(default)]
    from: i64, // timestamp
    #[serde(default = "default_dir")]
    dir: String,
}
fn default_limit() -> i64 { 20 }
fn default_dir() -> String { "b".to_string() }

#[derive(Serialize)]
struct RoomMessagesResponse {
    start: String,
    end: String,
    chunk: Vec<MatrixEventPayload>,
}

#[derive(Serialize)]
struct MatrixEventPayload {
    event_id: String,
    sender: String,
    #[serde(rename = "type")]
    event_type: String,
    content: Value,
    origin_server_ts: i64,
}

async fn room_messages(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(room_id): Path<String>,
    Query(query): Query<RoomMessagesQuery>,
) -> Result<Json<RoomMessagesResponse>, AppError> {
    let _user_id = extract_matrix_user(&headers, &state.config.jwt_secret, &state.config.domain)?;
    // TODO: verify user is in room
    
    let events = matrix::get_room_messages(&state.db, &room_id, query.from, query.limit, &query.dir).await?;
    let chunk: Vec<MatrixEventPayload> = events.into_iter().map(|e| MatrixEventPayload {
        event_id: e.event_id,
        sender: e.sender,
        event_type: e.event_type,
        content: e.content,
        origin_server_ts: e.origin_server_ts,
    }).collect();

    Ok(Json(RoomMessagesResponse {
        start: query.from.to_string(),
        end: events.last().map(|e| e.origin_server_ts.to_string()).unwrap_or_default(),
        chunk,
    }))
}

async fn send_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((room_id, event_type, _txn_id)): Path<(String, String, String)>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let user_id = extract_matrix_user(&headers, &state.config.jwt_secret, &state.config.domain)?;
    let event_id = format!("${}", uuid::Uuid::new_v4());
    
    matrix::create_event(&state.db, &room_id, &event_id, &user_id, &event_type, None, &body).await?;
    Ok(Json(serde_json::json!({"event_id": event_id})))
}

// === Sync (The Heart) ===

#[derive(Deserialize)]
struct SyncQuery {
    #[serde(default)]
    since: Option<String>,
    #[serde(default = "default_timeout")]
    timeout: u64,
}
fn default_timeout() -> u64 { 30000 }

#[derive(Serialize, Default)]
struct SyncResponse {
    next_batch: String,
    rooms: RoomsSync,
}

#[derive(Serialize, Default)]
struct RoomsSync {
    join: HashMap<String, JoinedRoom>,
}

#[derive(Serialize, Default)]
struct JoinedRoom {
    timeline: Timeline,
    state: StateBlock,
}

#[derive(Serialize, Default)]
struct Timeline {
    events: Vec<MatrixEventPayload>,
    #[serde(rename = "prev_batch")]
    prev_batch: String,
    limited: bool,
}

#[derive(Serialize, Default)]
struct StateBlock {
    events: Vec<MatrixEventPayload>,
}

async fn sync(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<SyncQuery>,
) -> Result<Json<SyncResponse>, AppError> {
    let user_id = extract_matrix_user(&headers, &state.config.jwt_secret, &state.config.domain)?;
    
    // since token is a nanosecond timestamp string
    let since_ts: i64 = query.since.and_then(|s| s.parse().ok()).unwrap_or(0);
    
    let rooms = matrix::get_user_rooms(&state.db, &user_id).await?;
    let mut joined = HashMap::new();
    
    for room_id in rooms {
        let events = matrix::get_room_events_since(&state.db, &room_id, since_ts, 100).await?;
        let timeline_events: Vec<MatrixEventPayload> = events.iter().cloned().map(|e| MatrixEventPayload {
            event_id: e.event_id,
            sender: e.sender,
            event_type: e.event_type,
            content: e.content,
            origin_server_ts: e.origin_server_ts,
        }).collect();

        // Also fetch latest state events for the room (name, avatar, etc.)
        // For MVP, just return timeline events. 
        joined.insert(room_id.clone(), JoinedRoom {
            timeline: Timeline {
                events: timeline_events,
                prev_batch: since_ts.to_string(),
                limited: false,
            },
            state: StateBlock::default(),
        });
    }
    
    let now = chrono::Utc::now().timestamp_millis();
    let next_batch = now.to_string();
    
    Ok(Json(SyncResponse {
        next_batch,
        rooms: RoomsSync { join: joined },
    }))
}

// === Helpers ===

fn extract_matrix_user(headers: &HeaderMap, jwt_secret: &str, domain: &str) -> Result<String, AppError> {
    let auth = headers.get("Authorization")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| AppError::Auth("Missing Authorization header".into()))?;
    
    let token = auth.strip_prefix("Bearer ")
        .ok_or_else(|| AppError::Auth("Invalid Authorization header format".into()))?;
    
    let claims = auth::validate_token(token, jwt_secret)
        .map_err(|_| AppError::Auth("Invalid token".into()))?;
    
    Ok(format!("@{}:{}", claims.sub, domain))
}
```

### 5. Wire Matrix Routes into Main Router

**File:** `src/api/mod.rs`

Add:
```rust
pub mod matrix;
```

In the `routes()` function, add:
```rust
.merge(matrix::routes())
```
*before* the `.layer(middleware)` so the middleware does not interfere with Matrix Bearer token parsing (Matrix middleware will be custom).

**Crucial:** The existing `auth_middleware` might reject requests to `/_matrix/*` because they use Matrix-formatted Bearer tokens (which are our JWTs). Ensure the route merge happens before the auth layer, or exclude `/_matrix/*` from the existing auth middleware. To keep it simple and correct, mount the Matrix router with its own CORS/CORS-less layer, or simply ensure we don't double-auth. Since our `extract_matrix_user` function does its own validation, we can mount `matrix::routes()` in `main.rs` directly alongside the API router without the existing auth middleware.

**File:** `src/main.rs` (Router assembly)

In `main.rs` where the router is built, change:
```rust
let app = Router::new()
    .merge(api::routes())
    .layer(...);
```

To:
```rust
let app = Router::new()
    .nest("/_matrix", api::matrix::routes())
    .merge(api::routes())
    .layer(...);
```

This ensures `/_matrix/client/...` hits our Matrix handlers.

### 6. Ensure CORS Allows `matrix-js-sdk`

The frontend runs on a different port in dev (`localhost:5173`). The existing CORS setup in `main.rs` should already allow it, but verify `Access-Control-Allow-Origin` and `Access-Control-Allow-Headers` include `Authorization` and `Content-Type` for `/_matrix/*` OPTIONS requests.

**File:** `src/main.rs`

If `tower_http::cors::CorsLayer` is applied globally, ensure `allow_headers([AUTHORIZATION, CONTENT_TYPE])` is set.

---

## Files to Modify

| File | Changes |
|------|---------|
| `migrations/011_matrix.sql` | **New** — matrix_events, matrix_room_members, matrix_sync_tokens tables |
| `src/db/matrix.rs` | **New** — DB CRUD for Matrix rooms, events, membership, sync |
| `src/db/mod.rs` | Add `pub mod matrix;` and wire MIGRATIONS_011 |
| `src/api/matrix.rs` | **New** — All Matrix C-S API handlers (login, whoami, createRoom, join, invite, messages, send, sync) |
| `src/api/mod.rs` | Add `pub mod matrix;` |
| `src/main.rs` | Nest `api::matrix::routes()` under `/_matrix` path |
| `src/config.rs` | (No changes needed, but document that `DOMAIN` is used for MXID generation) |

---

## Verification

```bash
cd bytescape-server
cargo check
cargo test
```

### Manual `curl` Tests:

1. **Well-Known:**
   ```bash
   curl http://localhost:8080/.well-known/matrix/client
   ```
   Expected: JSON with `m.homeserver.base_url`.

2. **Login:**
   ```bash
   curl -X POST http://localhost:8080/_matrix/client/v3/login \
     -H "Content-Type: application/json" \
     -d '{"type":"org.matrix.login.jwt","token":"<valid_jwt>"}'
   ```
   Expected: JSON with `user_id`, `access_token`.

3. **Whoami:**
   ```bash
   curl -H "Authorization: Bearer <valid_jwt>" http://localhost:8080/_matrix/client/v3/account/whoami
   ```
   Expected: JSON with `user_id: "@username:domain"`.

4. **Create Room:**
   ```bash
   curl -X POST -H "Authorization: Bearer <jwt>" -H "Content-Type: application/json" \
     http://localhost:8080/_matrix/client/v3/createRoom \
     -d '{"name":"Test Room"}'
   ```
   Expected: JSON with `room_id`.

5. **Send Message:**
   ```bash
   curl -X PUT -H "Authorization: Bearer <jwt>" -H "Content-Type: application/json" \
     "http://localhost:8080/_matrix/client/v3/rooms/!ROOM_ID:domain/send/m.room.message/T1" \
     -d '{"msgtype":"m.text","body":"Hello world"}'
   ```
   Expected: JSON with `event_id`.

6. **Sync:**
   ```bash
   curl -H "Authorization: Bearer <jwt>" "http://localhost:8080/_matrix/client/v3/sync?since=0"
   ```
   Expected: JSON with `rooms.join.{room_id}.timeline.events` containing the message sent above.

---

## Boundaries

- **Do NOT implement full Matrix Federation** (server-to-server) in this sprint. S2S is a massive undertaking and will be a future sprint. This sprint is strictly Client-Server.
- **Do NOT implement E2EE** (Olm/Megolm) in the backend. Encryption will be handled client-side by `matrix-js-sdk` in a future sprint.
- **Do NOT implement Matrix Admin API** or user registration via Matrix. Users are created via Bytescape signup (`/api/auth/signup`).
- **Do NOT implement push notifications** or third-party bridges (WhatsApp, Signal, etc.).
- **Do NOT implement state resolution** or complex room DAGs. Simple linear timelines per room are sufficient for V1.
- **Do NOT implement room directories, public rooms, or spaces.** Focus on private DMs and small friend-group rooms.
- The `since` token in `/sync` is intentionally a simple timestamp for MVP. A robust implementation would use an event stream cursor.
- `m.room.create`, `m.room.member` events are stored, but full state resolution (calculating current room state from a graph of state events) is not implemented. Room state is read directly from `matrix_room_members`.
- If `matrix-js-sdk` makes requests to endpoints we haven't implemented, the backend should return a `404` or `M_UNRECOGNIZED` error (which the SDK will handle gracefully for optional features).

---

## Post-Sprint Handoff

After this sprint completes, update `ROADMAP.md`:
- Mark "Chat Implementation (Backend — Mini-Matrix)" as done.
- Next: Frontend Chat UI integration (Sprint 21b).
- Future: Matrix Federation (S2S), E2EE, Group rooms/Spaces, Bridging.

(End of file)
