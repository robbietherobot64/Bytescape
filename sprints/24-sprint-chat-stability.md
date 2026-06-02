# Sprint 24 — Chat Stability & Profile Persistence

**Target scope:** `bytescape-server/` — Add persistent `chat_profiles` table, replace transient name resolution, fix `get_messages` to always return fresh data, fix `send_message` persist-to-cache.

---

## Background

Chat was working after Sprint 22 but degraded over Sprint 23. The current `bluesky_chat.rs` has multiple compounding bugs:

1. **Name inconsistency**: `get_sender_name` relies on Bluesky's `relatedProfiles` / `members` transient arrays. These arrays intentionally exclude the viewer's own profile, so the viewer's own messages show the raw handle ("korendian64.bsky.social") or DID instead of the display name ("Korendian").
2. **Missing messages**: `get_messages` returns the DB cache unconditionally and skips the Bluesky API. New messages on Bluesky never enter the UI.
3. **Sent messages vanish**: `send_message` never writes to the DB cache, so after刷新 the message is gone.
4. **No background sync**: The background sync loop was `FAILED_ACCOUNTS` permanently skipping expired tokens. New remote messages were silently ignored.
5. **Compilation errors after hotfix cascade**: 9 compile errors exist in the current codebase.

## Fix Strategy

1. **Add a `chat_profiles` table** (persistent store for DID → display_name, handle, avatar).
2. **Add a universal `resolve_name(pool, platform, did, did_doc_json)` helper** that:
   - First checks `chat_profiles` DB table
   - Then looks at Bluesky `relatedProfiles`/`members` 
   - Then falls back to DID
   - Caches the result into `chat_profiles`
3. **For the viewer's own messages**, always use `account.metadata["display_name"]` or `external_username` as a hard default without consulting Bluesky arrays.
4. **`get_messages`**: Always call `client.get_messages` fresh → resolve names → return to frontend → write to DB cache synchronously (no `tokio::spawn` fire-and-forget).
5. **`send_message`**: After Bluesky `send_message` returns, write the response to DB cache synchronously.
6. **Background sync loop** in `main.rs`: Poll `chat.bsky.convo.getLog` every 5s, update cursors, persist new messages, handle `ExpiredToken` with refresh-or-skip (no permanent FAILED_ACCOUNTS).

---

## Files to Modify / Create

| File | Action |
|------|--------|
| `migrations/016_chat_profiles.sql` | **New** — `chat_profiles` table: `(platform, did)` PK + `display_name`, `handle`, `avatar`, `updated_at` |
| `src/db/chat_profiles.rs` | **New** — `ChatProfileRow` with `upsert(pool, platform, did, display_name, handle, avatar)` and `find(pool, platform, did) -> Option<(name, handle, avatar)>` |
| `src/db/mod.rs` | Add `pub mod chat_profiles;`, add `MIGRATIONS_016`, run migration |
| `src/api/bluesky_chat.rs` | **Major rewrite** — remove dead code, remove `eprintln!`, add `resolve_name`, fix `get_messages`, fix `send_message`, fix `list_conversations`, fix `start_conversation` |
| `src/main.rs` | Add `api::bluesky_chat::start_background_sync(state.clone())` before router build |
| `src/oauth/bluesky.rs` | Ensure `get_log` / `refresh_session` / `get_log` exist and compile |
| `src/api/posts.rs` | Fix `delete_post` compile error (comment or stub) |

---

## Detailed Specifications

### Migration

```sql
CREATE TABLE IF NOT EXISTS chat_profiles (
    platform      TEXT NOT NULL,
    did           TEXT NOT NULL,
    display_name  TEXT,
    handle        TEXT,
    avatar        TEXT,
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (platform, did)
);
```

### `db::chat_profiles::ChatProfileRow`

`upsert` runs `INSERT ... ON CONFLICT (platform, did) DO UPDATE SET ... RETURNING *`.

`find` returns `Option<(String, String, Option<String>)>` where the first `String` is `COALESCE(display_name, handle, did)`.

### Name resolution helper

```rust
async fn resolve_name(pool: &PgPool, platform: &str, did: &str, viewer_did: &str, viewer_name: &str, transient: &Value) -> (String, Option<String>) {
    // 1. Viewer override (fast path, no DB needed)
    if did == viewer_did {
        return (viewer_name.to_string(), None);
    }
    // 2. Persistent table
    if let Ok(Some((name, _handle, avatar))) = db::chat_profiles::ChatProfileRow::find(pool, platform, did).await {
        return (name, avatar);
    }
    // 3. Transient Bluesky arrays
    if let Some(p) = find_in_json(transient, did) {
        let name = p["displayName"].as_str().filter(|s| !s.is_empty())
            .or_else(|| p["handle"].as_str())
            .unwrap_or(did)
            .to_string();
        let avatar = p["avatar"].as_str().map(|s| s.to_string());
        let _ = db::chat_profiles::ChatProfileRow::upsert(pool, platform, did, p["displayName"].as_str(), p["handle"].as_str(), p["avatar"].as_str()).await;
        return (name, avatar);
    }
    // 4. Fallback
    (did.to_string(), None)
}
```

### `get_messages`

1. Extract account → build client.
2. **Always call** `client.get_messages(convo_id, limit, None)`.
3. Iterate messages (Bluesky returns newest-first; reverse to oldest-first as you map).
4. For each message, call `resolve_name(pool, "bluesky", sender_did, viewer_did, viewer_name, &full_messages_response)`.
5. Build `ChatMessageView` + collect into `views` (oldest first).
6. After building ALL views, write them to `chat_messages` DB **synchronously** (await the futures in a single `futures::future::join_all`).
7. Return `views`.

### `send_message`

1. Call Bluesky `send_message`.
2. Extract `id`, `sender.did`, `text`, `sentAt`.
3. `viewer_name = account.metadata["display_name"].as_str().unwrap_or(&account.external_username)`.
4. Cache to `chat_messages` **synchronously** (await).
5. Return `ChatMessageView` with `sender_name = viewer_name`.

### `list_conversations`

1. Call Bluesky `list_convos`.
2. For each convo, resolve the OTHER member's name using `resolve_name` (the member comes from the convo JSON which has `displayName` + `handle` inline).
3. Return.

### Background sync loop in `main.rs`

Call `api::bluesky_chat::start_background_sync(state.clone())` after creating `state`.

Inside `start_background_sync`:
- `tokio::spawn` with `tokio::time::interval(Duration::from_secs(5))`
- Query all accounts via `find_all_by_provider`
- For each account:
  - Build client
  - Get cursor from in-memory `HashMap`
  - Call `get_log` with cursor
  - If `ExpiredToken` and `refresh_token` present: call `refresh_session`, update DB tokens, retry once
  - If `ExpiredToken` and NO refresh: log warn, skip this cycle (retry next cycle automatically)
  - Otherwise parse `#logCreateMessage`, sync to DB, update cursor

---

## Verification

1. `cargo check` passes **zero** errors.
2. `cargo run` starts without panic.
3. In browser:
   - Load CHAT tab → conversation list shows display names (not handles/DIDs)
   - Open a conversation → verify oldest message at top, newest at bottom
   - Send a message → name is your display name, not handle/DID
   - Refresh page → message still there
   - From another Bluesky client, reply → within 5-10s the new message appears in Bytescape

---

## Boundaries

- Do NOT change frontend code.
- Do NOT implement WebSockets or Matrix sync.
- Do NOT change existing non-chat API endpoints.
- Do NOT add new dependencies beyond what's already in Cargo.toml (sqlx, tokio, serde_json, reqwest, etc.).
- Do NOT implement read receipts or typing indicators.

---

## Post-sprint

Update `ROADMAP.md`:
- Mark "Real-time chat push (SSE)" as partially working (SSE exists but may need per-user filtering)
- Mark "Persistent chat profiles" as done
- Mark "Message persistence" as done
