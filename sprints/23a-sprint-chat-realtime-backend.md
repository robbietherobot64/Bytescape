# Sprint 23a — Real-time Chat Push (Backend)

**Target scope:** `bytescape-server/` — SSE stream endpoint, Bluesky incremental sync, unread tracking.

---

## Background

Bluesky DMs are now functional (list, send, receive, create). The remaining gap is real-time delivery: new messages from Bluesky only appear after a manual refresh. This sprint implements server-sent events (SSE) so the frontend receives push notifications for new chat activity without polling.

### Current state (relevant files)

- `src/api/bluesky_chat.rs` — Chat handlers: `list_conversations`, `get_messages`, `send_message`, `start_conversation`. Uses `build_bluesky_client` which now resolves the correct chat service endpoint and supports Bearer auth.
- `src/oauth/bluesky.rs` — `BlueskyApiClient` with `xrpc_call_chat`, `xrpc_post_chat`, `list_convos`, `get_messages`, `send_message`.
- `src/api/mod.rs` — Route composition. `bluesky_chat::routes()` is merged at `/api/chat/*`.
- `migrations/013_chat_cache.sql` — `chat_messages` table (platform, conversation_id, message_id, sender_id, content, sent_at).
- `src/main.rs` — `AppState { config, db }`. Server runs on `0.0.0.0:8080`.

### What already works
- `GET /api/chat/conversations` — lists Bluesky convos.
- `GET /api/chat/conversations/{id}/messages` — lists messages for a convo.
- `POST /api/chat/conversations/{id}/messages` — sends a message.
- `POST /api/chat/conversations` — creates/opens a DM.

### What is missing
- No push mechanism from server → frontend.
- No unread-count tracking per user per conversation.
- No background sync with Bluesky to detect new messages.

---

## Required Changes

### 1. Migration — Unread Tracking Table

**File:** `migrations/016_chat_unread.sql`

```sql
CREATE TABLE IF NOT EXISTS chat_conversation_state (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id         UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    platform        TEXT NOT NULL,
    conversation_id TEXT NOT NULL,
    last_read_at    TIMESTAMPTZ,
    UNIQUE (user_id, platform, conversation_id)
);

CREATE INDEX IF NOT EXISTS idx_chat_state_user ON chat_conversation_state(user_id, platform);
```

### 2. DB Module — Conversation State CRUD

**File:** `src/db/chat_state.rs` (new file)

Provide:
- `ChatConversationStateRow` struct with `id, user_id, platform, conversation_id, last_read_at`.
- `find_by_user_and_convo(pool, user_id, platform, conversation_id) -> Option<Self>`
- `upsert_last_read(pool, user_id, platform, conversation_id, last_read_at) -> Result<(), sqlx::Error>`
- `count_unread_for_user(pool, user_id, platform) -> Result<i64, sqlx::Error>` — counts conversations where the latest `chat_messages.sent_at` > `last_read_at` (or `last_read_at IS NULL`). Joins `chat_messages` on `platform + conversation_id`.

Register module in `src/db/mod.rs`.

### 3. Event Bus — In-Memory Broadcast Channel

**File:** `src/api/bluesky_chat.rs` (additions)

Add a module-level broadcast channel using `tokio::sync::broadcast`:

```rust
use tokio::sync::broadcast;

#[derive(Clone, Debug, serde::Serialize)]
struct ChatEvent {
    event: String, // "new_message" | "convo_update"
    platform: String,
    conversation_id: String,
    message: Option<ChatMessageView>, // present for new_message
}

static CHAT_TX: once_cell::sync::Lazy<broadcast::Sender<ChatEvent>> =
    once_cell::sync::Lazy::new(|| broadcast::channel(256).0);
```

**Note:** If `once_cell` is not in `Cargo.toml`, add it or use `std::sync::LazyLock` (Rust 1.80+). The server already uses `LazyLock` in other modules.

### 4. SSE Endpoint

**File:** `src/api/bluesky_chat.rs`

Add `GET /api/chat/stream` handler:

```rust
async fn chat_stream(
    headers: HeaderMap,
    State(state): State<AppState>,
) -> Result<axum::response::Sse<impl futures::Stream<Item = Result<axum::response::sse::Event, String>>>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let mut rx = CHAT_TX.subscribe();
    let stream = async_stream::stream! {
        loop {
            match rx.recv().await {
                Ok(evt) => {
                    // Only emit events relevant to this user
                    // For now, emit all events (frontend filters by conversation_id)
                    let json = match serde_json::to_string(&evt) {
                        Ok(s) => s,
                        Err(_) => continue,
                    };
                    yield Ok(axum::response::sse::Event::default().data(json));
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    };

    Ok(axum::response::Sse::new(stream))
}
```

**Dependencies:** Add `async-stream` and `futures` to `Cargo.toml` if not present. Check first:

```bash
grep -E "^async-stream|^futures" Cargo.toml
```

If missing, add under `[dependencies]`:

```toml
async-stream = "0.3"
futures = "0.3"
```

Register the route in `routes()`:

```rust
.route("/api/chat/stream", get(chat_stream))
```

### 5. Background Sync Task — Bluesky Chat Log Polling

**File:** `src/api/bluesky_chat.rs`

Add a `tokio::spawn` background task in `main.rs` (or triggered from `bluesky_chat.rs` via a `pub fn start_sync_loop(state: AppState)`).

**Recommended:** Add `pub fn start_background_sync(state: AppState)` in `bluesky_chat.rs` and call it from `main.rs` after building the router.

Implementation sketch:

```rust
pub fn start_background_sync(state: AppState) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(5));
        loop {
            interval.tick().await;
            let _ = sync_all_bluesky_chat(state.clone()).await;
        }
    });
}

async fn sync_all_bluesky_chat(state: AppState) -> Result<(), AppError> {
    // Find all users with linked Bluesky accounts
    let accounts = db::accounts::LinkedAccountRow::find_all_bluesky(&state.db)
        .await.map_err(AppError::Database)?;

    for account in accounts {
        let Some(client) = build_bluesky_client(&account).await else { continue };

        // Call chat.bsky.convo.getLog with cursor if we have one stored
        // For first iteration, call without cursor to get recent events
        let result = match client.xrpc_call_chat("chat.bsky.convo.getLog", vec![]).await {
            Ok(r) => r,
            Err(e) => {
                eprintln!("[sync] getLog error for {}: {}", account.external_id, e);
                continue;
            }
        };

        let events = result["logs"].as_array().cloned().unwrap_or_default();
        for ev in events {
            let ev_type = ev["$type"].as_str().unwrap_or("");
            if ev_type == "chat.bsky.convo.defs#logCreateMessage" {
                let convo_id = ev["convoId"].as_str().unwrap_or("");
                let msg = &ev["message"];
                // Upsert into chat_messages
                // Then broadcast
                let _ = CHAT_TX.send(ChatEvent {
                    event: "new_message".into(),
                    platform: "bluesky".into(),
                    conversation_id: convo_id.into(),
                    message: Some(ChatMessageView { ... }),
                });
            }
        }
    }
    Ok(())
}
```

**Important details:**
- `find_all_bluesky` must be added to `db::accounts` or use `find_by_provider` per user. Since we need all Bluesky accounts across all users, add:

```rust
// In src/db/accounts.rs
pub async fn find_all_by_provider(pool: &PgPool, provider: &str) -> Result<Vec<LinkedAccountRow>, sqlx::Error> {
    sqlx::query_as::<_, LinkedAccountRow>(
        "SELECT * FROM linked_accounts WHERE provider = $1"
    )
    .bind(provider)
    .fetch_all(pool)
    .await
}
```

- `chat.bsky.convo.getLog` returns a log of conversation events. The response shape is:

```json
{
  "cursor": "...",
  "logs": [
    { "$type": "chat.bsky.convo.defs#logCreateMessage", "convoId": "...", "message": { ... } },
    { "$type": "chat.bsky.convo.defs#logLeaveConvo", "convoId": "..." }
  ]
}
```

- Only process `#logCreateMessage` for this sprint. Other log types can be no-ops.
- Store `cursor` per account in a simple in-memory `HashMap<account_id, String>` (protected by `Mutex`) or skip cursor for the MVP (fetch all recent every 5s).
- Upsert messages into `chat_messages` using the same logic as `sync_chat` endpoint.
- After inserting, broadcast via `CHAT_TX.send(...)`.

### 6. Mark-as-Read Endpoint

**File:** `src/api/bluesky_chat.rs`

Add `POST /api/chat/conversations/{id}/read`:

```rust
async fn mark_convo_read(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(convo_id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    db::chat_state::ChatConversationStateRow::upsert_last_read(
        &state.db, user_id, "bluesky", &convo_id, chrono::Utc::now()
    ).await.map_err(AppError::Database)?;
    Ok(Json(serde_json::json!({ "ok": true })))
}
```

Add to `routes()`:

```rust
.route("/api/chat/conversations/{id}/read", post(mark_convo_read))
```

### 7. Unread Count Endpoint

**File:** `src/api/bluesky_chat.rs`

Add `GET /api/chat/unread`:

```rust
async fn unread_count(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let count = db::chat_state::ChatConversationStateRow::count_unread_for_user(
        &state.db, user_id, "bluesky"
    ).await.map_err(AppError::Database)?;
    Ok(Json(serde_json::json!({ "count": count })))
}
```

Add to `routes()`:

```rust
.route("/api/chat/unread", get(unread_count))
```

### 8. Wire Background Sync into `main.rs`

**File:** `src/main.rs`

After creating `state`, before building the router, call:

```rust
api::bluesky_chat::start_background_sync(state.clone());
```

Add `pub mod bluesky_chat;` if not already accessible (it should be via `api::bluesky_chat` since `api/mod.rs` already has `pub mod bluesky_chat;`).

---

## Files to Modify

| File | Change |
|------|--------|
| `migrations/016_chat_unread.sql` | New — unread tracking table |
| `src/db/chat_state.rs` | New — DB CRUD for conversation state |
| `src/db/mod.rs` | Add `pub mod chat_state;` |
| `src/db/accounts.rs` | Add `find_all_by_provider` |
| `src/api/bluesky_chat.rs` | SSE endpoint, broadcast channel, mark-read, unread-count, background sync spawn function |
| `src/api/mod.rs` | Register new routes in `bluesky_chat::routes()` (handled inside that file) |
| `src/main.rs` | Call `start_background_sync(state.clone())` |
| `Cargo.toml` | Add `async-stream`, `futures` if missing |

---

## Verification

1. `cargo check` passes.
2. `cargo run` starts without panic.
3. Open browser, log in, click CHAT.
4. Open DevTools → Network → EventSource.
5. You should see a pending request to `http://localhost:8080/api/chat/stream`.
6. From another Bluesky app, send a DM to the linked account.
7. Within ~5 seconds, the EventSource should receive a JSON payload.
8. `GET /api/chat/unread` should return `{"count": N}`.
9. `POST /api/chat/conversations/{id}/read` should return `{"ok": true}` and decrement the unread count.

---

## Boundaries (What NOT to do)

- Do NOT implement WebSockets — SSE only.
- Do NOT implement Matrix sync in this sprint.
- Do NOT implement Mastodon DM sync.
- Do NOT implement cursor persistence to DB (in-memory cursor per account is fine for now).
- Do NOT implement offline/retry queue for missed events.
- Do NOT change existing chat REST endpoints (list, send, get).

---

## Post-sprint Handoff

Update `ROADMAP.md`:
- Move "Real-time chat push (SSE)" to Done.
- Mark "Browser push notifications" as deferred to a later sprint.
- Note: Matrix real-time sync is the next chat-related priority after this sprint.
