# Sprint 22a — Backend: Bluesky DM Proxy API

**Target:** `bytescape-server/` (backend-executor)

**Sprint number:** 22a

---

## Target Scope

Build a **Bytescape-native REST API** that proxies Bluesky DMs into Bytescape's existing chat UI. The frontend will call `GET /api/chat/conversations` and `POST /api/chat/send` — completely decoupled from Bluesky's XRPC protocol — while the backend fetches DMs from Bluesky's `chat.bsky.convo.*` endpoints, caches them locally, and proxies replies back.

This sprint also creates the foundational cache tables for a **unified chat inbox** that will eventually hold Matrix, Mastodon, and Bluesky messages side by side.

---

## Background Context

**Current State:**
- Bytescape has linked Bluesky accounts that store `access_token`, `dpop_private_key`, and `pds_url` in `linked_accounts` (provider="bluesky").
- The `BlueskyApiClient` in `src/oauth/bluesky.rs` supports XRPC GET calls only (`xrpc_call`), with DPoP auth. It does not make POST calls.
- There is no chat cache in the database — messages are only stored in Matrix tables (`matrix_events`) from Sprint 21.

**Bluesky Chat API:**
- Requires the `atproto-proxy: did:web:api.bsky.chat#bsky_chat` header on every request.
- Auth: Same DPoP-bound access token as the rest of Bluesky.
- Key endpoints: `listConvos`, `getMessages`, `sendMessage`, `getLog`.
- The `lastMessage` field inside `convoView` is the only reliable timestamp for sorting conversations by recency.

---

## Required Changes

### 1. Extend `BlueskyApiClient` with XRPC POST helper

**File:** `src/oauth/bluesky.rs`

#### 1a. Update `xrpc_call` to support POST and the chat proxy header

Add a new `xrpc_post` method:

```rust
async fn xrpc_post(&self, nsid: &str, body: &Value) -> Result<Value, String> {
    let url = format!("{}/xrpc/{}", self.pds_url, nsid);
    let ath = oauth::dpop_ath(&self.access_token);
    let dpop_proof = oauth::create_dpop_proof(&self.dpop_sk, "POST", &url, Some(&ath))?;

    let resp = self
        .http
        .post(&url)
        .header("Authorization", format!("DPoP {}", self.access_token))
        .header("DPoP", &dpop_proof)
        .header("atproto-proxy", "did:web:api.bsky.chat#bsky_chat")
        .header("Content-Type", "application/json")
        .json(body)
        .send()
        .await
        .map_err(|e| format!("XRPC POST failed: {}", e))?;

    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read failed: {}", e))?;

    if !status.is_success() {
        return Err(format!("XRPC POST error ({}): {}", status.as_u16(), text));
    }

    serde_json::from_str(&text).map_err(|e| format!("JSON parse failed: {} — body: {}", e, text))
}
```

#### 1b. Add `atproto-proxy` header to all existing `xrpc_call` methods

In `xrpc_call` (the GET version), add the `atproto-proxy` header to the `.get()` request builder.

---

### 2. Add Bluesky Chat API methods to `BlueskyApiClient`

**File:** `src/oauth/bluesky.rs` (inside `impl BlueskyApiClient`)

```rust
pub async fn list_convos(&self, limit: u32, cursor: Option<&str>) -> Result<Value, String> {
    let limit_str = limit.to_string();
    let mut params: Vec<(&str, &str)> = vec![("limit", &limit_str)];
    if let Some(c) = cursor {
        params.push(("cursor", c));
    }
    self.xrpc_call("chat.bsky.convo.listConvos", params).await
}

pub async fn get_messages(&self, convo_id: &str, limit: u32, cursor: Option<&str>) -> Result<Value, String> {
    let limit_str = limit.to_string();
    let mut params: Vec<(&str, &str)> = vec![("convoId", convo_id), ("limit", &limit_str)];
    if let Some(c) = cursor {
        params.push(("cursor", c));
    }
    self.xrpc_call("chat.bsky.convo.getMessages", params).await
}

pub async fn send_message(&self, convo_id: &str, text: &str) -> Result<Value, String> {
    let body = serde_json::json!({
        "convoId": convo_id,
        "message": {
            "text": text
        }
    });
    self.xrpc_post("chat.bsky.convo.sendMessage", &body).await
}

pub async fn get_log(&self, cursor: Option<&str>) -> Result<Value, String> {
    let mut params: Vec<(&str, &str)> = vec![];
    if let Some(c) = cursor {
        params.push(("cursor", c));
    }
    self.xrpc_call("chat.bsky.convo.getLog", params).await
}
```

---

### 3. Create `chat_messages` cache table

**New file:** `migrations/012_chat_cache.sql`

```sql
CREATE TABLE IF NOT EXISTS chat_messages (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    platform        TEXT NOT NULL,      -- "bluesky", "matrix", "mastodon"
    conversation_id TEXT NOT NULL,      -- Bluesky convoId, Matrix roomId, etc.
    provider_account_id TEXT,           -- linked_accounts.id for Bluesky/Mastodon
    message_id      TEXT NOT NULL,      -- Bluesky message id, Matrix event_id
    sender_id       TEXT NOT NULL,      -- Bluesky DID, Matrix MXID
    sender_name     TEXT,               -- display name
    sender_avatar   TEXT,
    content         TEXT NOT NULL,      -- message body
    sent_at         TIMESTAMPTZ NOT NULL,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (platform, message_id)
);

CREATE INDEX IF NOT EXISTS idx_chat_messages_convo ON chat_messages(platform, conversation_id, sent_at DESC);
CREATE INDEX IF NOT EXISTS idx_chat_messages_provider ON chat_messages(provider_account_id);
```

**File:** `src/db/mod.rs`

Add:
```rust
pub mod chat;
const MIGRATIONS_012: &str = include_str!("../../migrations/012_chat_cache.sql");
```

Register `MIGRATIONS_012` in `run_migrations`.

---

### 4. Create `src/db/chat.rs` — Cache DB operations

```rust
use sqlx::PgPool;
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ChatMessageRow {
    pub id: uuid::Uuid,
    pub platform: String,
    pub conversation_id: String,
    pub provider_account_id: Option<String>,
    pub message_id: String,
    pub sender_id: String,
    pub sender_name: Option<String>,
    pub sender_avatar: Option<String>,
    pub content: String,
    pub sent_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

impl ChatMessageRow {
    pub async fn upsert(
        pool: &PgPool,
        platform: &str,
        conversation_id: &str,
        provider_account_id: Option<&str>,
        message_id: &str,
        sender_id: &str,
        sender_name: Option<&str>,
        sender_avatar: Option<&str>,
        content: &str,
        sent_at: DateTime<Utc>,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            INSERT INTO chat_messages
                (platform, conversation_id, provider_account_id, message_id, sender_id, sender_name, sender_avatar, content, sent_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
            ON CONFLICT (platform, message_id) DO UPDATE SET
                sender_name = EXCLUDED.sender_name,
                sender_avatar = EXCLUDED.sender_avatar,
                content = EXCLUDED.content,
                sent_at = EXCLUDED.sent_at
            RETURNING *
            "#
        )
        .bind(platform)
        .bind(conversation_id)
        .bind(provider_account_id)
        .bind(message_id)
        .bind(sender_id)
        .bind(sender_name)
        .bind(sender_avatar)
        .bind(content)
        .bind(sent_at)
        .fetch_one(pool)
        .await
    }

    pub async fn list_for_conversation(
        pool: &PgPool,
        platform: &str,
        conversation_id: &str,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM chat_messages
             WHERE platform = $1 AND conversation_id = $2
             ORDER BY sent_at DESC LIMIT $3 OFFSET $4"
        )
        .bind(platform)
        .bind(conversation_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await
    }

    pub async fn latest_for_platform(
        pool: &PgPool,
        platform: &str,
        provider_account_id: &str,
    ) -> Result<Vec<(String, i64)>, sqlx::Error> {
        sqlx::query_as(
            "SELECT conversation_id, COUNT(*) as unread
             FROM chat_messages
             WHERE platform = $1 AND provider_account_id = $2
             GROUP BY conversation_id"
        )
        .bind(platform)
        .bind(provider_account_id)
        .fetch_all(pool)
        .await
    }
}
```

---

### 5. Create `src/api/bluesky_chat.rs` — Bytescape-native Chat API

**New file:** `src/api/bluesky_chat.rs`

This file provides `/api/chat/*` endpoints. All auth uses the existing Bytescape JWT (from `extract_user_id`). The backend then looks up the user's linked Bluesky account, instantiates a `BlueskyApiClient`, makes the XRPC call, caches the response, and returns simplified JSON.

```rust
use axum::{
    extract::{Json, Path, Query, State},
    http::HeaderMap,
    response::Json as AxumJson,
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{AppState, AppError};
use crate::auth;
use crate::oauth::bluesky::BlueskyApiClient;
use crate::db;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/chat/conversations", get(list_conversations))
        .route("/api/chat/conversations/:id/messages", get(get_messages).post(send_message))
        .route("/api/chat/sync", post(sync_chat))
}

fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<uuid::Uuid, AppError> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;
    let claims = auth::validate_token(auth, secret)?;
    uuid::Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

// === Conversation List ===

#[derive(Serialize)]
struct ConversationView {
    id: String,
    platform: String,
    name: String,
    avatar: Option<String>,
    last_message: Option<String>,
    last_sent_at: Option<String>,
    unread_count: u32,
}

async fn list_conversations(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<AxumJson<Vec<ConversationView>>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    // Find all linked Bluesky accounts for this user
    let accounts = db::accounts::LinkedAccountRow::find_by_provider(
        &state.db, user_id, "bluesky"
    ).await.map_err(AppError::Database)?;

    let mut conversations = vec![];

    for account in accounts {
        let client = build_bluesky_client(&account)
            .ok_or_else(|| AppError::Internal("Bluesky client failed".into()))?;

        let convos = client.list_convos(50, None).await
            .map_err(|e| AppError::Internal(format!("Bluesky listConvos failed: {}", e)))?;

        if let Some(arr) = convos["convos"].as_array() {
            for c in arr {
                let members = c["members"].as_array().unwrap_or(&vec![]).clone();
                // Use the first member that is NOT the current user as the convo name
                let other = members.iter().find(|m| {
                    m["did"].as_str() != Some(account.external_id.as_str())
                }).unwrap_or(members.first().unwrap_or(&serde_json::json!({})));

                let name = other["displayName"].as_str()
                    .or(other["handle"].as_str())
                    .unwrap_or("Unknown")
                    .to_string();
                let avatar = other["avatar"].as_str().map(|s| s.to_string());

                let last_msg = c["lastMessage"]["text"].as_str().map(|s| s.to_string());
                let last_sent = c["lastMessage"]["sentAt"].as_str().map(|s| s.to_string());

                conversations.push(ConversationView {
                    id: c["id"].as_str().unwrap_or("").to_string(),
                    platform: "bluesky".to_string(),
                    name,
                    avatar,
                    last_message: last_msg,
                    last_sent_at: last_sent,
                    unread_count: c["unreadCount"].as_u64().unwrap_or(0) as u32,
                });
            }
        }
    }

    // In future: also query Matrix rooms from matrix_events table and append here

    // Sort by most recent message (Bluesky sentAt)
    conversations.sort_by(|a, b| {
        b.last_sent_at.as_ref().unwrap_or(&String::new())
            .cmp(a.last_sent_at.as_ref().unwrap_or(&String::new()))
    });

    Ok(AxumJson(conversations))
}

// === Get Messages ===

#[derive(Deserialize)]
struct MessagesQuery {
    limit: Option<i64>,
    offset: Option<i64>,
}

#[derive(Serialize)]
struct ChatMessageView {
    id: String,
    sender_id: String,
    sender_name: String,
    sender_avatar: Option<String>,
    content: String,
    sent_at: String,
    platform: String,
}

async fn get_messages(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(convo_id): Path<String>,
    Query(query): Query<MessagesQuery>,
) -> Result<AxumJson<Vec<ChatMessageView>>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let limit = query.limit.unwrap_or(50).min(100);
    let offset = query.offset.unwrap_or(0);

    let accounts = db::accounts::LinkedAccountRow::find_by_provider(
        &state.db, user_id, "bluesky"
    ).await.map_err(AppError::Database)?;

    for account in accounts {
        // Try to find which account owns this convo by calling getConvo
        let client = build_bluesky_client(&account)
            .ok_or_else(|| AppError::Internal("Bluesky client failed".into()))?;

        let cached = db::chat::ChatMessageRow::list_for_conversation(
            &state.db, "bluesky", &convo_id, limit, offset
        ).await.map_err(AppError::Database)?;

        if !cached.is_empty() {
            return Ok(AxumJson(
                cached.into_iter().map(|m| ChatMessageView {
                    id: m.message_id,
                    sender_id: m.sender_id,
                    sender_name: m.sender_name.unwrap_or_else(|| m.sender_id.clone()),
                    sender_avatar: m.sender_avatar,
                    content: m.content,
                    sent_at: m.sent_at.to_rfc3339(),
                    platform: m.platform,
                }).collect()
            ));
        }

        // Fallback: fetch from Bluesky
        let msgs = client.get_messages(&convo_id, limit as u32, None).await
            .map_err(|e| AppError::Internal(format!("Bluesky getMessages failed: {}", e)))?;

        let mut views = vec![];
        if let Some(arr) = msgs["messages"].as_array() {
            for msg in arr {
                let msg_type = msg["$type"].as_str().unwrap_or("");
                if msg_type != "chat.bsky.convo.defs#messageView" {
                    continue; // Skip deleted/system messages for MVP
                }
                let sender_did = msg["sender"]["did"].as_str().unwrap_or("");
                let text = msg["text"].as_str().unwrap_or("");
                let sent = msg["sentAt"].as_str().unwrap_or("");
                let msg_id = msg["id"].as_str().unwrap_or("");

                // Resolve sender name from relatedProfiles
                let sender_name = get_sender_name(&msgs, sender_did);
                let sender_avatar = get_sender_avatar(&msgs, sender_did);

                views.push(ChatMessageView {
                    id: msg_id.to_string(),
                    sender_id: sender_did.to_string(),
                    sender_name,
                    sender_avatar,
                    content: text.to_string(),
                    sent_at: sent.to_string(),
                    platform: "bluesky".to_string(),
                });

                // Cache in background (fire-and-forget)
                let pool = state.db.clone();
                let pid = account.id.to_string();
                let cid = convo_id.clone();
                let mid = msg_id.to_string();
                let sid = sender_did.to_string();
                let sn = get_sender_name(&msgs, sender_did);
                let sa = get_sender_avatar(&msgs, sender_did);
                let t = text.to_string();
                let ts = chrono::DateTime::parse_from_rfc3339(sent)
                    .map(|d| d.with_timezone(&chrono::Utc))
                    .unwrap_or_else(|_| chrono::Utc::now());
                tokio::spawn(async move {
                    let _ = db::chat::ChatMessageRow::upsert(
                        &pool, "bluesky", &cid, Some(&pid), &mid, &sid, Some(&sn), sa.as_deref(), &t, ts
                    ).await;
                });
            }
        }

        return Ok(AxumJson(views));
    }

    Err(AppError::NotFound("Conversation not found or not linked to Bluesky".into()))
}

// === Send Message ===

#[derive(Deserialize)]
struct SendMessageReq {
    text: String,
}

async fn send_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(convo_id): Path<String>,
    Json(body): Json<SendMessageReq>,
) -> Result<AxumJson<ChatMessageView>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let accounts = db::accounts::LinkedAccountRow::find_by_provider(
        &state.db, user_id, "bluesky"
    ).await.map_err(AppError::Database)?;

    for account in accounts {
        let client = build_bluesky_client(&account)
            .ok_or_else(|| AppError::Internal("Bluesky client failed".into()))?;

        let result = client.send_message(&convo_id, &body.text).await
            .map_err(|e| AppError::Internal(format!("Bluesky sendMessage failed: {}", e)))?;

        let msg = &result;
        let sender_did = msg["sender"]["did"].as_str().unwrap_or(&account.external_id);
        let sent = msg["sentAt"].as_str().unwrap_or("");
        let msg_id = msg["id"].as_str().unwrap_or("");

        return Ok(AxumJson(ChatMessageView {
            id: msg_id.to_string(),
            sender_id: sender_did.to_string(),
            sender_name: account.external_username.clone(),
            sender_avatar: None,
            content: body.text.clone(),
            sent_at: sent.to_string(),
            platform: "bluesky".to_string(),
        }));
    }

    Err(AppError::NotFound("No linked Bluesky account found".into()))
}

// === Sync ===

async fn sync_chat(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<AxumJson<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let accounts = db::accounts::LinkedAccountRow::find_by_provider(
        &state.db, user_id, "bluesky"
    ).await.map_err(AppError::Database)?;

    for account in accounts {
        let client = build_bluesky_client(&account)
            .ok_or_else(|| AppError::Internal("Bluesky client failed".into()))?;

        let log = client.get_log(None).await
            .map_err(|e| AppError::Internal(format!("Bluesky getLog failed: {}", e)))?;

        if let Some(logs) = log["logs"].as_array() {
            for entry in logs {
                if let Some(msg) = entry["message"].as_object() {
                    let msg_type = msg["$type"].as_str().unwrap_or("");
                    if msg_type == "chat.bsky.convo.defs#messageView" {
                        let convo_id = entry["convoId"].as_str().unwrap_or("");
                        let msg_id = msg["id"].as_str().unwrap_or("");
                        let sender = msg["sender"]["did"].as_str().unwrap_or("");
                        let text = msg["text"].as_str().unwrap_or("");
                        let sent = msg["sentAt"].as_str().unwrap_or("");
                        let ts = chrono::DateTime::parse_from_rfc3339(sent)
                            .map(|d| d.with_timezone(&chrono::Utc))
                            .unwrap_or_else(|_| chrono::Utc::now());

                        let pool = state.db.clone();
                        let pid = account.id.to_string();
                        tokio::spawn(async move {
                            let _ = db::chat::ChatMessageRow::upsert(
                                &pool, "bluesky", &convo_id, Some(&pid), &msg_id, &sender, None, None, &text, ts
                            ).await;
                        });
                    }
                }
            }
        }
    }

    Ok(AxumJson(serde_json::json!({"synced": true})))
}

// === Helpers ===

fn build_bluesky_client(account: &db::accounts::LinkedAccountRow) -> Option<BlueskyApiClient> {
    let dpop_seed = account.dpop_private_key.as_ref()
        .and_then(|s| hex::decode(s).ok())?;
    let pds_url = account.metadata["instance"].as_str()
        .unwrap_or("https://bsky.social");
    BlueskyApiClient::new(&account.access_token, &dpop_seed, pds_url).ok()
}

fn get_sender_name(msgs: &Value, did: &str) -> String {
    msgs["relatedProfiles"].as_array()
        .and_then(|arr| arr.iter()
            .find(|p| p["did"].as_str() == Some(did))
            .and_then(|p| p["displayName"].as_str())
        )
        .or_else(|| msgs["members"].as_array()
            .and_then(|arr| arr.iter()
                .find(|p| p["did"].as_str() == Some(did))
                .and_then(|p| p["displayName"].as_str())
            )
        )
        .unwrap_or(did)
        .to_string()
}

fn get_sender_avatar(msgs: &Value, did: &str) -> Option<String> {
    msgs["relatedProfiles"].as_array()
        .and_then(|arr| arr.iter()
            .find(|p| p["did"].as_str() == Some(did))
            .and_then(|p| p["avatar"].as_str())
        )
        .or_else(|| msgs["members"].as_array()
            .and_then(|arr| arr.iter()
                .find(|p| p["did"].as_str() == Some(did))
                .and_then(|p| p["avatar"].as_str())
            )
        )
        .map(|s| s.to_string())
}
```

---

### 6. Wire routes into `src/api/mod.rs` and `src/main.rs`

**File:** `src/api/mod.rs`

Add:
```rust
pub mod bluesky_chat;
```

In `routes()`:
```rust
.merge(bluesky_chat::routes())
```

**File:** `src/main.rs`

The `bluesky_chat` routes are already mounted via `api::routes()` merge. No changes needed in `main.rs`.

---

## Files to Modify

| File | Changes |
|------|---------|
| `migrations/012_chat_cache.sql` | **New** — `chat_messages` table with indexes |
| `src/db/chat.rs` | **New** — `ChatMessageRow` upsert, list, latest methods |
| `src/db/mod.rs` | Add `pub mod chat;` and wire `MIGRATIONS_012` |
| `src/oauth/bluesky.rs` | Add `xrpc_post`, `atproto-proxy` header to `xrpc_call`, add `list_convos`, `get_messages`, `send_message`, `get_log` |
| `src/api/bluesky_chat.rs` | **New** — `/api/chat/conversations`, `/api/chat/conversations/:id/messages`, `/api/chat/sync` |
| `src/api/mod.rs` | Register `bluesky_chat` module and routes |

---

## Verification

```bash
cd bytescape-server
cargo check
cargo test
```

### Manual Tests (requires linked Bluesky account):

1. **List conversations:**
   ```bash
   curl -H "Authorization: Bearer <jwt>" http://localhost:8080/api/chat/conversations
   ```
   Expected: JSON array of `{id, platform, name, avatar, last_message, unreadCount}`.

2. **Get messages for a convo:**
   ```bash
   curl -H "Authorization: Bearer <jwt>" \
     "http://localhost:8080/api/chat/conversations/<convo_id>/messages?limit=20"
   ```
   Expected: JSON array of `{id, sender_id, sender_name, content, sent_at}`.

3. **Send a message:**
   ```bash
   curl -X POST -H "Authorization: Bearer <jwt>" -H "Content-Type: application/json" \
     http://localhost:8080/api/chat/conversations/<convo_id>/messages \
     -d '{"text": "Hello from Bytescape!"}'
   ```
   Expected: JSON with the sent message object.

4. **Sync chat log:**
   ```bash
   curl -X POST -H "Authorization: Bearer <jwt>" \
     http://localhost:8080/api/chat/sync
   ```
   Expected: `{"synced": true}`.

---

## Boundaries

- **Do NOT implement Mastodon chat APIs in this sprint.** That will be Sprint 23.
- **Do NOT modify the existing Matrix chat infrastructure** from Sprint 21. The frontend will query both `/api/chat/conversations` (Bluesky) and `/api/matrix/...` (Matrix) and merge them client-side.
- **Do NOT implement E2EE** for Bluesky messages. Bluesky DMs are server-side encrypted at rest (handled by Bluesky); we proxy the plaintext over TLS.
- **Do NOT delete existing Matrix code** or tables.
- **Do NOT implement message reactions, typing indicators, or read receipts** for Bluesky chat. Text-only send/receive for MVP.
- **Do NOT implement group chat creation from Bytescape.** Only existing Bluesky DMs are loaded.
- `dpop_private_key` for Bluesky accounts must be present (hex-encoded). OAuth-linked Bluesky accounts may not have this field (they use a different key per auth). For MVP, credential-linked Bluesky accounts (which store `dpop_private_key`) are supported first.

---

## Post-Sprint Handoff

After this sprint completes, update `ROADMAP.md`:
- Mark "Bluesky Chat Integration" as done.
- Next: Mastodon chat integration (Sprint 23).

(End of file)
