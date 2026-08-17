//! Chat API (FR-19 + FR-20, BYTES-63).
//!
//! Two layers (AD-01d):
//!
//! **Layer 1 — 1:1 DMs** via Bluesky's chat service (`chat.bsky.convo.*`
//! XRPC endpoints on `chat.bsky.social`). Bytescape acts as a chat client:
//! messages are stored by Bluesky's chat service, never in the AppView
//! Postgres DB. Both PDS user classes (Bytescape-hosted `did:web` and
//! Bluesky-hosted `did:plc`) reach the same endpoints; the caller supplies
//! the viewer's Bluesky OAuth token (from `linked_accounts`) as Bearer/DPoP
//! auth.
//!
//! **Layer 2 — Roomy-style group chat** via the custom `space.bytescape.*`
//! lexicons (Space → Room → Message, replicating Roomy's `space.roomy.*`
//! structure, AD-01c). Records are committed to the author's PDS first
//! (signed commit for Bytescape-hosted users), then fast-path indexed into
//! the AppView tables (`spaces` / `space_members` / `rooms` /
//! `room_messages`) for read-after-write; the firehose consumer reconciles
//! the same tables (appview/lexicons.rs). `reply_to` on messages provides
//! threaded conversations.
//!
//! Endpoints (DMs):
//!   GET    /api/chat/convos                      list conversations
//!   POST   /api/chat/convos                      { members: [did] } — find-or-create
//!   GET    /api/chat/convos/{id}/messages        ?limit=&cursor=
//!   POST   /api/chat/convos/{id}/messages        { text }
//!   POST   /api/chat/convos/{id}/read            { message_id? }
//!   POST   /api/chat/convos/{id}/mute | /unmute | /leave
//!
//! Endpoints (Groups):
//!   GET    /api/chat/spaces                      ?mine=1|0&cursor=&limit=
//!   POST   /api/chat/spaces                      { name, description?, handle? }
//!   GET    /api/chat/spaces/{uri}                space detail (+rooms for members)
//!   PATCH  /api/chat/spaces/{uri}                { name?, description?, handle? }
//!   DELETE /api/chat/spaces/{uri}
//!   POST   /api/chat/spaces/{uri}/join           join (writes member record)
//!   DELETE /api/chat/spaces/{uri}/members        leave
//!   GET    /api/chat/spaces/{uri}/members        members with profiles + roles
//!   PATCH  /api/chat/spaces/{uri}/members/{did}  { role } (owner/admin)
//!   POST   /api/chat/spaces/{uri}/rooms          { name, description? }
//!   GET    /api/chat/spaces/{uri}/rooms
//!   PATCH  /api/chat/rooms/{uri}                 { name?, description? }
//!   DELETE /api/chat/rooms/{uri}
//!   GET    /api/chat/rooms/{uri}/messages        ?limit=&cursor= (newest first)
//!   POST   /api/chat/rooms/{uri}/messages        { text, reply_to? }
//!   PATCH  /api/chat/messages/{uri}              { text }
//!   DELETE /api/chat/messages/{uri}

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::bluesky::chat::{ChatAuth, ChatServiceClient};
use crate::db::chat::{
    NewRoom, NewRoomMessage, NewSpace, RoomMessageRow, RoomRow, SpaceMemberRow, SpaceRow,
};
use crate::db::linked_accounts::LinkedAccountRow;
use crate::error::{AppError, AppResult};
use crate::pds::atproto_client::AtProtoClient;
use crate::AppState;

/// The group chat record collections (space.bytescape.*, AD-01c).
const SPACE_COLLECTION: &str = "space.bytescape.space";
const MEMBER_COLLECTION: &str = "space.bytescape.member";
const ROOM_COLLECTION: &str = "space.bytescape.room";
const MESSAGE_COLLECTION: &str = "space.bytescape.message";

/// Roles in a space (space.bytescape.member#role values).
const ROLE_OWNER: &str = "owner";
const ROLE_ADMIN: &str = "admin";
const ROLE_MEMBER: &str = "member";

fn default_limit() -> i64 {
    30
}

fn is_valid_role(role: &str) -> bool {
    matches!(role, ROLE_OWNER | ROLE_ADMIN | ROLE_MEMBER)
}

/// Resolve the authenticated viewer's AT DID from the Bearer token.
async fn viewer_did(state: &AppState, headers: &HeaderMap) -> Option<String> {
    let user_id = crate::api::profile::viewer_id_from_headers(state, headers)?;
    sqlx::query_scalar("SELECT did FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
}

/// The viewer's DID, or the shared placeholder for anonymous/dev calls.
async fn actor_did(state: &AppState, headers: &HeaderMap) -> String {
    viewer_did(state, headers)
        .await
        .unwrap_or_else(|| "did:web:placeholder.bytescape.social".to_string())
}

/// The viewer's DID, or a 401 (group chat requires an authenticated actor).
async fn require_did(state: &AppState, headers: &HeaderMap) -> AppResult<String> {
    viewer_did(state, headers).await.ok_or_else(|| AppError::Auth("Login required".into()))
}

// ── PDS write helpers (AD-01 / AD-01b — same fallback as api/events.rs) ──

/// Commit a custom-lexicon record to the author's local PDS when they are
/// Bytescape-hosted; otherwise derive URI/CID directly (the AppView index
/// is the source of truth for Bluesky-hosted/anonymous writes). Returns
/// `(uri, cid)`.
async fn pds_create(
    state: &AppState,
    did: &str,
    collection: &str,
    rkey: &str,
    record: &serde_json::Value,
) -> AppResult<(String, String)> {
    match crate::api::import::build_local_client(&state.db, did).await {
        Some(client) => {
            let result = client.create_record(collection, Some(rkey), record).await?;
            Ok((result.uri, result.cid))
        }
        None => {
            let uri = format!("at://{did}/{collection}/{rkey}");
            let cid = format!("bafy{}", &rkey[..12.min(rkey.len())]);
            Ok((uri, cid))
        }
    }
}

/// Remove a custom-lexicon record from the author's local PDS (best-effort —
/// Bluesky-hosted/anonymous accounts have no local repo to delete from).
async fn pds_delete(state: &AppState, did: &str, collection: &str, uri: &str) {
    if let Some(client) = crate::api::import::build_local_client(&state.db, did).await {
        let rkey = uri.rsplit('/').next().unwrap_or("").to_string();
        if !rkey.is_empty() {
            let _ = client.delete_record(collection, &rkey).await;
        }
    }
}

/// A fresh rkey (millis + sub-millis, matching api/events.rs).
fn new_rkey(now: chrono::DateTime<chrono::Utc>) -> String {
    format!(
        "{}{}",
        now.timestamp_millis(),
        (now.timestamp_subsec_nanos() % 1000) as u16
    )
}

/// Author handle/display/avatar for an actor DID (empty strings when the
/// profile isn't indexed yet).
#[derive(Debug, Clone, Serialize)]
struct AuthorProfile {
    handle: String,
    display_name: Option<String>,
    avatar_url: Option<String>,
}

async fn profile_for(state: &AppState, did: &str) -> AuthorProfile {
    let row: Option<(Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT dh.handle, pr.display_name, pr.avatar_url
         FROM (SELECT $1::text AS did) d
         LEFT JOIN appview_did_handle dh ON dh.did = d.did
         LEFT JOIN appview_profiles pr ON pr.did = d.did",
    )
    .bind(did)
    .fetch_optional(&state.db)
    .await
    .ok()
    .flatten();
    match row {
        Some((handle, display_name, avatar_url)) => AuthorProfile {
            handle: handle.unwrap_or_else(|| did.to_string()),
            display_name,
            avatar_url,
        },
        None => AuthorProfile {
            handle: did.to_string(),
            display_name: None,
            avatar_url: None,
        },
    }
}

// ============================================================================
// Layer 1 — 1:1 DMs (chat.bsky.convo.*)
// ============================================================================

/// Resolve the viewer's Bluesky chat auth material (AD-01d §1.1).
///
/// Bytescape-hosted users must link a Bluesky account (FR-27) to obtain a
/// chat token; Bluesky-hosted users already carry one. The chat service
/// identifies users by DID, so both classes hit the same endpoints.
async fn bluesky_chat_auth(state: &AppState, headers: &HeaderMap) -> AppResult<ChatAuth> {
    let user_id = crate::api::profile::viewer_id_from_headers(state, headers)
        .ok_or_else(|| AppError::Auth("Login required to use chat".into()))?;
    let accounts = LinkedAccountRow::find_by_user_id(&state.db, user_id)
        .await
        .map_err(|e| AppError::Internal(format!("linked-account lookup failed: {e}")))?;
    let linked = accounts
        .iter()
        .find(|a| a.provider == "bluesky")
        .ok_or_else(|| {
            AppError::Auth(
                "Connect a Bluesky account to use DMs (Accounts → Link Bluesky)".into(),
            )
        })?;
    let token = linked
        .access_token
        .as_deref()
        .ok_or_else(|| AppError::Auth("Linked Bluesky account has no access token".into()))?
        .to_string();
    let dpop_seed_hex = linked.dpop_private_key.clone();
    Ok(ChatAuth {
        token,
        dpop_seed_hex,
    })
}

/// The chat service client (base URL from config; override in tests via
/// CHAT_SERVICE_URL so the DM proxy can be exercised against a mock).
fn chat_client(state: &AppState) -> ChatServiceClient {
    ChatServiceClient::new(&state.config.chat_service_url)
}

/// GET /api/chat/convos — the viewer's DM conversations (newest first).
pub async fn list_convos(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<CursorParams>,
) -> AppResult<Json<serde_json::Value>> {
    let auth = bluesky_chat_auth(&state, &headers).await?;
    let limit = params.limit.unwrap_or_else(default_limit);
    let resp = chat_client(&state)
        .list_convos(&auth, limit, params.cursor.as_deref())
        .await?;
    Ok(Json(resp))
}

#[derive(Debug, Deserialize)]
pub struct CursorParams {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateConvoRequest {
    /// DIDs of the other participants (the viewer is implied).
    pub members: Vec<String>,
}

/// POST /api/chat/convos — find or create the 1:1 convo with the given
/// members (`chat.bsky.convo.getConvoForMembers`).
pub async fn create_convo(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateConvoRequest>,
) -> AppResult<Json<serde_json::Value>> {
    if req.members.is_empty() {
        return Err(AppError::BadRequest("members is required".into()));
    }
    let auth = bluesky_chat_auth(&state, &headers).await?;
    let resp = chat_client(&state)
        .get_convo_for_members(&auth, &req.members)
        .await?;
    Ok(Json(resp))
}

// ── Frontend-compatible conversation endpoints ───────────────────────

/// A single conversation in the shape the frontend expects.
#[derive(Debug, Serialize)]
pub struct Conversation {
    pub id: String,
    pub platform: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_sent_at: Option<String>,
    pub unread_count: i64,
}

/// Map the raw XRPC `chat.bsky.convo.listConvos` response to the
/// frontend's `Conversation[]` shape.
fn map_convos(raw: &serde_json::Value) -> Vec<Conversation> {
    let empty = vec![];
    let convos = raw.get("convos").and_then(|v| v.as_array()).unwrap_or(&empty);
    convos
        .iter()
        .map(|c| {
            let id = c
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let members = c
                .get("members")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            // Pick the first member that isn't the viewer's placeholder, or just the first.
            let other = members.first();
            let name = other
                .and_then(|m| {
                    m.get("displayName")
                        .or_else(|| m.get("handle"))
                        .and_then(|v| v.as_str())
                })
                .unwrap_or("Unknown")
                .to_string();
            let avatar = other
                .and_then(|m| m.get("avatar").and_then(|v| v.as_str()))
                .map(|s| s.to_string());
            let last_message = c
                .get("lastMessage")
                .and_then(|m| m.get("text").or_else(|| m.get("value").and_then(|v| v.get("text"))))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let last_sent_at = c
                .get("lastMessage")
                .and_then(|m| m.get("sentAt").and_then(|v| v.as_str()))
                .map(|s| s.to_string());
            let unread_count = c
                .get("unreadCount")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            Conversation {
                id,
                platform: "bluesky".to_string(),
                name,
                avatar,
                last_message,
                last_sent_at,
                unread_count,
            }
        })
        .collect()
}

/// GET /api/chat/conversations — the viewer's conversations in the
/// frontend's expected shape. Returns an empty array when no Bluesky
/// account is linked so the chat page can still load gracefully.
pub async fn list_conversations(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Json<Vec<Conversation>> {
    let auth = match bluesky_chat_auth(&state, &headers).await {
        Ok(a) => a,
        Err(e) => {
            tracing::warn!("chat conversations: auth failed: {e}");
            return Json(vec![]);
        }
    };
    let raw = match chat_client(&state).list_convos(&auth, 50, None).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!("chat conversations: list_convos failed: {e}");
            return Json(vec![]);
        }
    };
    Json(map_convos(&raw))
}

#[derive(Debug, Deserialize)]
pub struct StartConversationRequest {
    pub handle: String,
}

/// POST /api/chat/conversations — find or create the 1:1 convo with the
/// user identified by `handle`. Returns the conversation in the frontend's
/// expected shape.
pub async fn start_conversation(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<StartConversationRequest>,
) -> AppResult<Json<Conversation>> {
    let auth = bluesky_chat_auth(&state, &headers).await?;
    let did = crate::appview::handle_resolver::resolve_did(&state.db, &req.handle).await?;
    let raw = chat_client(&state)
        .get_convo_for_members(&auth, &[did])
        .await?;
    // The response has a "convo" key with a single convo object.
    let convo = raw.get("convo").unwrap_or(&raw);
    let mapped = map_convos(&serde_json::json!({ "convos": [convo] }));
    Ok(Json(mapped.into_iter().next().unwrap_or(Conversation {
        id: String::new(),
        platform: "bluesky".to_string(),
        name: req.handle,
        avatar: None,
        last_message: None,
        last_sent_at: None,
        unread_count: 0,
    })))
}

/// GET /api/chat/convos/{id}/messages — messages in a convo (newest first).
pub async fn get_convo_messages(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(convo_id): Path<String>,
    Query(params): Query<CursorParams>,
) -> AppResult<Json<serde_json::Value>> {
    let auth = bluesky_chat_auth(&state, &headers).await?;
    let limit = params.limit.unwrap_or_else(default_limit);
    let resp = chat_client(&state)
        .get_messages(&auth, &convo_id, limit, params.cursor.as_deref())
        .await?;
    Ok(Json(resp))
}

#[derive(Debug, Deserialize)]
pub struct SendDmRequest {
    pub text: String,
}

/// POST /api/chat/convos/{id}/messages — send a DM.
pub async fn send_dm(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(convo_id): Path<String>,
    Json(req): Json<SendDmRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let text = req.text.trim().to_string();
    if text.is_empty() {
        return Err(AppError::BadRequest("Message text is required".into()));
    }
    if text.chars().count() > 10_000 {
        return Err(AppError::BadRequest("Message is limited to 10000 characters".into()));
    }
    let auth = bluesky_chat_auth(&state, &headers).await?;
    let resp = chat_client(&state)
        .send_message(&auth, &convo_id, &text)
        .await?;
    Ok(Json(resp))
}

#[derive(Debug, Deserialize)]
pub struct MarkReadRequest {
    /// The message id to mark read (everything before it becomes read).
    pub message_id: Option<String>,
}

/// POST /api/chat/convos/{id}/read — mark a convo read. Without
/// `message_id`, all conversations are marked read (`updateAllRead`).
pub async fn mark_convo_read(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(convo_id): Path<String>,
    Json(req): Json<MarkReadRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let auth = bluesky_chat_auth(&state, &headers).await?;
    let resp = match req.message_id {
        Some(message_id) if !message_id.is_empty() => {
            chat_client(&state)
                .update_read(&auth, &convo_id, &message_id)
                .await?
        }
        _ => chat_client(&state).update_all_read(&auth).await?,
    };
    Ok(Json(resp))
}

/// POST /api/chat/convos/{id}/mute — mute a conversation.
pub async fn mute_convo(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(convo_id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let auth = bluesky_chat_auth(&state, &headers).await?;
    let resp = chat_client(&state).mute_convo(&auth, &convo_id).await?;
    Ok(Json(resp))
}

/// POST /api/chat/convos/{id}/unmute — unmute a conversation.
pub async fn unmute_convo(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(convo_id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let auth = bluesky_chat_auth(&state, &headers).await?;
    let resp = chat_client(&state).unmute_convo(&auth, &convo_id).await?;
    Ok(Json(resp))
}

/// POST /api/chat/convos/{id}/leave — leave a conversation.
pub async fn leave_convo(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(convo_id): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let auth = bluesky_chat_auth(&state, &headers).await?;
    let resp = chat_client(&state).leave_convo(&auth, &convo_id).await?;
    Ok(Json(resp))
}

// ============================================================================
// Layer 2 — Group chat (space.bytescape.*)
// ============================================================================

// ── Spaces ─────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct ListSpacesParams {
    /// 1 (default) = the viewer's spaces; 0 = browse recent public spaces.
    pub mine: Option<i64>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct SpaceEntry {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub author_handle: String,
    pub author_display_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub handle: Option<String>,
    pub member_count: i64,
    pub created_at: String,
    /// The viewer's role in the space (owner|admin|member), if a member.
    pub my_role: Option<String>,
}

/// Enriched space row (spaces + author profile + viewer role).
#[derive(Debug, sqlx::FromRow)]
struct SpaceQueryRow {
    uri: String,
    cid: String,
    author_did: String,
    author_handle: String,
    author_display_name: Option<String>,
    author_avatar_url: Option<String>,
    name: String,
    description: Option<String>,
    handle: Option<String>,
    member_count: i32,
    created_at: chrono::DateTime<chrono::Utc>,
    my_role: Option<String>,
}

fn space_entry_row(r: SpaceQueryRow) -> SpaceEntry {
    SpaceEntry {
        uri: r.uri,
        cid: r.cid,
        author_did: r.author_did,
        author_handle: r.author_handle,
        author_display_name: r.author_display_name,
        author_avatar_url: r.author_avatar_url,
        name: r.name,
        description: r.description,
        handle: r.handle,
        member_count: r.member_count as i64,
        created_at: r.created_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        my_role: r.my_role,
    }
}

const SPACE_SELECT: &str = "SELECT s.uri AS uri, s.cid AS cid, s.author_did AS author_did,
        COALESCE(dh.handle, s.author_did) AS author_handle,
        pr.display_name AS author_display_name, pr.avatar_url AS author_avatar_url,
        s.name AS name, s.description AS description, s.handle AS handle,
        s.member_count AS member_count, s.created_at AS created_at,
        (SELECT m.role FROM space_members m WHERE m.space_uri = s.uri AND m.member_did = $1) AS my_role";

/// GET /api/chat/spaces — the viewer's spaces (`mine=1`, default) or a
/// browse of recent spaces (`mine=0`), newest first with cursor pagination.
pub async fn list_spaces(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<ListSpacesParams>,
) -> AppResult<Json<serde_json::Value>> {
    let viewer = viewer_did(&state, &headers).await;
    let mine = params.mine.unwrap_or(1) != 0;
    let limit = params.limit.unwrap_or_else(default_limit).clamp(1, 100);
    let fetch = limit + 1;
    let cursor = params
        .cursor
        .as_deref()
        .and_then(|c| chrono::DateTime::parse_from_rfc3339(c).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc));

    let rows: Vec<SpaceQueryRow> = if mine {
        let did = viewer.clone().unwrap_or_default();
        sqlx::query_as(&format!(
            "{SPACE_SELECT}
             FROM spaces s
             JOIN space_members m ON m.space_uri = s.uri
             LEFT JOIN appview_did_handle dh ON s.author_did = dh.did
             LEFT JOIN appview_profiles pr ON s.author_did = pr.did
             WHERE m.member_did = $2
               AND ($3::timestamptz IS NULL OR s.created_at < $3::timestamptz)
             ORDER BY s.created_at DESC
             LIMIT $4"
        ))
        .bind(viewer.as_deref())
        .bind(&did)
        .bind(cursor)
        .bind(fetch)
        .fetch_all(&state.db)
        .await?
    } else {
        sqlx::query_as(&format!(
            "{SPACE_SELECT}
             FROM spaces s
             LEFT JOIN appview_did_handle dh ON s.author_did = dh.did
             LEFT JOIN appview_profiles pr ON s.author_did = pr.did
             WHERE $2::timestamptz IS NULL OR s.created_at < $2::timestamptz
             ORDER BY s.created_at DESC
             LIMIT $3"
        ))
        .bind(viewer.as_deref())
        .bind(cursor)
        .bind(fetch)
        .fetch_all(&state.db)
        .await?
    };

    let has_more = rows.len() as i64 > limit;
    let spaces: Vec<SpaceEntry> = rows
        .into_iter()
        .take(limit as usize)
        .map(space_entry_row)
        .collect();
    let cursor = if has_more {
        spaces.last().map(|s| s.created_at.clone())
    } else {
        None
    };

    Ok(Json(serde_json::json!({
        "spaces": spaces,
        "cursor": cursor,
        "mine": mine,
    })))
}

#[derive(Debug, Deserialize)]
pub struct CreateSpaceRequest {
    pub name: String,
    pub description: Option<String>,
    /// Optional human-readable handle (e.g. `bytescape-community`).
    pub handle: Option<String>,
}

/// POST /api/chat/spaces — create a space + the owner's membership record.
pub async fn create_space(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateSpaceRequest>,
) -> AppResult<Json<SpaceEntry>> {
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::BadRequest("Space name is required".into()));
    }
    if name.chars().count() > 100 {
        return Err(AppError::BadRequest("Space name is limited to 100 characters".into()));
    }
    if let Some(d) = &req.description {
        if d.chars().count() > 3000 {
            return Err(AppError::BadRequest("Space description is limited to 3000 characters".into()));
        }
    }

    let did = require_did(&state, &headers).await?;
    let now = chrono::Utc::now();
    let rkey = new_rkey(now);

    let record = serde_json::json!({
        "$type": SPACE_COLLECTION,
        "name": name,
        "description": req.description.as_deref().unwrap_or(""),
        "handle": req.handle.as_deref().unwrap_or(""),
        "memberCount": 1,
        "createdAt": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    });
    let (uri, cid) = pds_create(&state, &did, SPACE_COLLECTION, &rkey, &record).await?;

    // Fast-path index insert (read-after-write, AD-01).
    SpaceRow::upsert(
        &state.db,
        &NewSpace {
            uri: uri.clone(),
            cid: cid.clone(),
            author_did: did.clone(),
            name: name.clone(),
            description: req
                .description
                .as_deref()
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty()),
            handle: req
                .handle
                .as_deref()
                .map(|h| h.trim().to_string())
                .filter(|h| !h.is_empty()),
            member_count: 1,
            created_at: now,
        },
    )
    .await?;

    // The creator's owner membership record (space.bytescape.member).
    let member_rkey = new_rkey(now + chrono::Duration::milliseconds(1));
    let member_record = serde_json::json!({
        "$type": MEMBER_COLLECTION,
        "space": { "uri": uri, "cid": cid },
        "role": ROLE_OWNER,
        "createdAt": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    });
    let (member_uri, _member_cid) =
        pds_create(&state, &did, MEMBER_COLLECTION, &member_rkey, &member_record).await?;
    SpaceMemberRow::upsert(&state.db, &member_uri, &uri, &did, ROLE_OWNER, now).await?;

    Ok(Json(SpaceEntry {
        uri,
        cid,
        author_did: did,
        author_handle: actor_handle(&state, &headers).await,
        author_display_name: None,
        author_avatar_url: None,
        name,
        description: req.description.as_deref().map(|d| d.trim().to_string()).filter(|d| !d.is_empty()),
        handle: req.handle.as_deref().map(|h| h.trim().to_string()).filter(|h| !h.is_empty()),
        member_count: 1,
        created_at: now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        my_role: Some(ROLE_OWNER.to_string()),
    }))
}

/// The viewer's handle (from the AppView handle index, else the DID).
async fn actor_handle(state: &AppState, headers: &HeaderMap) -> String {
    let did = actor_did(state, headers).await;
    sqlx::query_scalar::<_, Option<String>>("SELECT handle FROM appview_did_handle WHERE did = $1")
        .bind(&did)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
        .flatten()
        .unwrap_or(did)
}

/// GET /api/chat/spaces/{uri} — space detail. Rooms are included for
/// members; non-members get the public space metadata only.
pub async fn get_space(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let viewer = viewer_did(&state, &headers).await;
    let row: Option<SpaceQueryRow> = sqlx::query_as(&format!(
        "{SPACE_SELECT}
         FROM spaces s
         LEFT JOIN appview_did_handle dh ON s.author_did = dh.did
         LEFT JOIN appview_profiles pr ON s.author_did = pr.did
         WHERE s.uri = $2"
    ))
    .bind(viewer.as_deref())
    .bind(&uri)
    .fetch_optional(&state.db)
    .await?;
    let Some(row) = row else {
        return Err(AppError::NotFound(format!("space {uri} not found")));
    };

    let space = space_entry_row(row);
    let is_member = match viewer.as_deref() {
        Some(did) => SpaceMemberRow::find_by_space_member(&state.db, &space.uri, did)
            .await
            .ok()
            .flatten()
            .is_some(),
        None => false,
    };

    let rooms = if is_member {
        RoomRow::list_by_space(&state.db, &space.uri)
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|r| room_entry(&r))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    Ok(Json(serde_json::json!({
        "space": space,
        "is_member": is_member,
        "rooms": rooms,
    })))
}

#[derive(Debug, Deserialize)]
pub struct UpdateSpaceRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub handle: Option<String>,
}

/// PATCH /api/chat/spaces/{uri} — rename/re-describe a space (owner/admin).
pub async fn update_space(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
    Json(req): Json<UpdateSpaceRequest>,
) -> AppResult<Json<SpaceEntry>> {
    let did = require_did(&state, &headers).await?;
    let space = SpaceRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("space {uri} not found")))?;
    require_space_role(&state, &uri, &did, &[ROLE_OWNER, ROLE_ADMIN]).await?;

    let name = req
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&space.name)
        .to_string();
    let description = req
        .description
        .as_deref()
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty())
        .or_else(|| space.description.clone());
    let handle = req
        .handle
        .as_deref()
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
        .or_else(|| space.handle.clone());

    let now = chrono::Utc::now();
    let rkey = space.uri.rsplit('/').next().unwrap_or_default().to_string();
    let record = serde_json::json!({
        "$type": SPACE_COLLECTION,
        "name": name.clone(),
        "description": description.clone().unwrap_or_default(),
        "handle": handle.clone().unwrap_or_default(),
        "memberCount": space.member_count,
        "createdAt": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    });
    // Overwrite the PDS record at the same rkey (MST put at an existing key
    // updates), then fast-path refresh the index row.
    pds_create(&state, &did, SPACE_COLLECTION, &rkey, &record).await?;
    SpaceRow::upsert(
        &state.db,
        &NewSpace {
            uri: uri.clone(),
            cid: space.cid.clone(),
            author_did: space.author_did.clone(),
            name: name.clone(),
            description: description.clone(),
            handle: handle.clone(),
            member_count: space.member_count,
            created_at: space.created_at,
        },
    )
    .await?;

    let author = profile_for(&state, &space.author_did).await;
    let my_role = SpaceMemberRow::role_of(&state.db, &uri, &did).await?;
    Ok(Json(SpaceEntry {
        uri,
        cid: space.cid,
        author_did: space.author_did,
        author_handle: author.handle,
        author_display_name: author.display_name,
        author_avatar_url: author.avatar_url,
        name,
        description,
        handle,
        member_count: space.member_count as i64,
        created_at: space.created_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        my_role,
    }))
}

/// Ensure the actor holds one of the allowed roles in the space.
async fn require_space_role(
    state: &AppState,
    space_uri: &str,
    did: &str,
    allowed: &[&str],
) -> AppResult<()> {
    let role = SpaceMemberRow::role_of(&state.db, space_uri, did)
        .await?
        .ok_or_else(|| AppError::Forbidden("You are not a member of this space".into()))?;
    if !allowed.contains(&role.as_str()) {
        return Err(AppError::Forbidden("You don't have permission for this action".into()));
    }
    Ok(())
}

/// DELETE /api/chat/spaces/{uri} — delete a space (owner only). Removes the
/// space + owner membership records from the PDS and the whole space subtree
/// (members, rooms, messages) from the AppView index.
pub async fn delete_space(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let did = require_did(&state, &headers).await?;
    let space = SpaceRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("space {uri} not found")))?;
    if space.author_did != did {
        return Err(AppError::Forbidden("Only the space owner can delete it".into()));
    }

    // PDS records owned by the actor (space + their member record).
    pds_delete(&state, &did, SPACE_COLLECTION, &uri).await;
    let members = SpaceMemberRow::list_by_space(&state.db, &uri).await.unwrap_or_default();
    for m in &members {
        if m.member_did == did {
            pds_delete(&state, &did, MEMBER_COLLECTION, &m.uri).await;
        }
    }

    // AppView index cascade: messages → rooms → members → space.
    let rooms = RoomRow::list_by_space(&state.db, &uri).await.unwrap_or_default();
    for r in &rooms {
        let _ = RoomMessageRow::delete_by_room(&state.db, &r.uri).await;
        let _ = RoomRow::delete_by_uri(&state.db, &r.uri).await;
    }
    for m in &members {
        let _ = SpaceMemberRow::delete_by_space_member(&state.db, &uri, &m.member_did).await;
    }
    SpaceRow::delete_by_uri(&state.db, &uri).await?;

    Ok(Json(serde_json::json!({ "deleted": true, "uri": uri })))
}

// ── Membership ─────────────────────────────────────────────────────

/// POST /api/chat/spaces/{uri}/join — join a space (writes the viewer's
/// `space.bytescape.member` record + fast-path index).
pub async fn join_space(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let did = require_did(&state, &headers).await?;
    let space = SpaceRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("space {uri} not found")))?;
    if SpaceMemberRow::find_by_space_member(&state.db, &uri, &did)
        .await?
        .is_some()
    {
        return Err(AppError::Conflict("You are already a member of this space".into()));
    }

    let now = chrono::Utc::now();
    let rkey = new_rkey(now);
    let record = serde_json::json!({
        "$type": MEMBER_COLLECTION,
        "space": { "uri": space.uri, "cid": space.cid },
        "role": ROLE_MEMBER,
        "createdAt": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    });
    let (member_uri, _member_cid) = pds_create(&state, &did, MEMBER_COLLECTION, &rkey, &record).await?;
    SpaceMemberRow::upsert(&state.db, &member_uri, &uri, &did, ROLE_MEMBER, now).await?;

    let count = SpaceMemberRow::count_by_space(&state.db, &uri).await.unwrap_or(1);
    let _ = SpaceRow::update_member_count(&state.db, &uri, count).await;

    Ok(Json(serde_json::json!({
        "uri": member_uri,
        "space_uri": uri,
        "member_did": did,
        "role": ROLE_MEMBER,
        "member_count": count,
    })))
}

/// DELETE /api/chat/spaces/{uri}/members — leave a space (owner must delete
/// the space instead).
pub async fn leave_space(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let did = require_did(&state, &headers).await?;
    let space = SpaceRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("space {uri} not found")))?;
    if space.author_did == did {
        return Err(AppError::Conflict("The owner cannot leave — delete the space instead".into()));
    }
    let row = SpaceMemberRow::find_by_space_member(&state.db, &uri, &did)
        .await?
        .ok_or_else(|| AppError::NotFound("You are not a member of this space".into()))?;

    pds_delete(&state, &did, MEMBER_COLLECTION, &row.uri).await;
    SpaceMemberRow::delete_by_space_member(&state.db, &uri, &did).await?;

    let count = SpaceMemberRow::count_by_space(&state.db, &uri).await.unwrap_or(0);
    let _ = SpaceRow::update_member_count(&state.db, &uri, count).await;

    Ok(Json(serde_json::json!({
        "left": true,
        "space_uri": uri,
        "member_count": count,
    })))
}

#[derive(Debug, Serialize)]
pub struct MemberEntry {
    pub uri: String,
    pub member_did: String,
    pub handle: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub role: String,
    pub joined_at: String,
}

/// GET /api/chat/spaces/{uri}/members — the space roster (members only).
pub async fn list_members(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let did = require_did(&state, &headers).await?;
    require_space_role(&state, &uri, &did, &[ROLE_OWNER, ROLE_ADMIN, ROLE_MEMBER]).await?;

    #[derive(Debug, sqlx::FromRow)]
    struct MemberQueryRow {
        uri: String,
        member_did: String,
        handle: String,
        display_name: Option<String>,
        avatar_url: Option<String>,
        role: String,
        joined_at: chrono::DateTime<chrono::Utc>,
    }

    let rows: Vec<MemberQueryRow> = sqlx::query_as(
        "SELECT m.uri AS uri, m.member_did AS member_did,
                COALESCE(dh.handle, m.member_did) AS handle,
                pr.display_name AS display_name, pr.avatar_url AS avatar_url,
                m.role AS role, m.joined_at AS joined_at
         FROM space_members m
         LEFT JOIN appview_did_handle dh ON m.member_did = dh.did
         LEFT JOIN appview_profiles pr ON m.member_did = pr.did
         WHERE m.space_uri = $1
         ORDER BY m.joined_at ASC",
    )
    .bind(&uri)
    .fetch_all(&state.db)
    .await?;

    let members: Vec<MemberEntry> = rows
        .into_iter()
        .map(|r| MemberEntry {
            uri: r.uri,
            member_did: r.member_did,
            handle: r.handle,
            display_name: r.display_name,
            avatar_url: r.avatar_url,
            role: r.role,
            joined_at: r.joined_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        })
        .collect();

    Ok(Json(serde_json::json!({ "members": members })))
}

#[derive(Debug, Deserialize)]
pub struct UpdateRoleRequest {
    pub role: String,
}

/// PATCH /api/chat/spaces/{uri}/members/{did} — promote/demote a member
/// (owner or admin).
pub async fn update_member_role(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((uri, target_did)): Path<(String, String)>,
    Json(req): Json<UpdateRoleRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let did = require_did(&state, &headers).await?;
    if !is_valid_role(&req.role) {
        return Err(AppError::BadRequest(format!(
            "invalid role '{}' — expected owner, admin, or member",
            req.role
        )));
    }
    let actor_role = SpaceMemberRow::role_of(&state.db, &uri, &did)
        .await?
        .ok_or_else(|| AppError::Forbidden("You are not a member of this space".into()))?;
    if actor_role != ROLE_OWNER && actor_role != ROLE_ADMIN {
        return Err(AppError::Forbidden("Only owners and admins can change roles".into()));
    }
    let target = SpaceMemberRow::find_by_space_member(&state.db, &uri, &target_did)
        .await?
        .ok_or_else(|| AppError::NotFound("Member not found in this space".into()))?;
    // Only the owner can change the owner's role; admins manage members.
    if target.role == ROLE_OWNER && actor_role != ROLE_OWNER {
        return Err(AppError::Forbidden("Only the owner can change the owner's role".into()));
    }
    if req.role == ROLE_OWNER && actor_role != ROLE_OWNER {
        return Err(AppError::Forbidden("Only the owner can appoint an owner".into()));
    }

    SpaceMemberRow::upsert(
        &state.db,
        &target.uri,
        &target.space_uri,
        &target_did,
        &req.role,
        target.joined_at,
    )
    .await?;

    Ok(Json(serde_json::json!({
        "uri": target.uri,
        "space_uri": uri,
        "member_did": target_did,
        "role": req.role,
    })))
}

// ── Rooms ──────────────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct RoomEntry {
    pub uri: String,
    pub cid: String,
    pub space_uri: String,
    pub author_did: String,
    pub author_handle: String,
    pub author_display_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub created_at: String,
}

fn room_entry(r: &RoomRow) -> RoomEntry {
    RoomEntry {
        uri: r.uri.clone(),
        cid: r.cid.clone(),
        space_uri: r.space_uri.clone(),
        author_did: r.author_did.clone(),
        author_handle: r.author_did.clone(),
        author_display_name: None,
        author_avatar_url: None,
        name: r.name.clone(),
        description: r.description.clone(),
        created_at: r.created_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    }
}

/// Enriched room row with the author profile.
#[derive(Debug, sqlx::FromRow)]
struct RoomQueryRow {
    uri: String,
    cid: String,
    space_uri: String,
    author_did: String,
    author_handle: String,
    author_display_name: Option<String>,
    author_avatar_url: Option<String>,
    name: String,
    description: Option<String>,
    created_at: chrono::DateTime<chrono::Utc>,
}

fn room_entry_row(r: RoomQueryRow) -> RoomEntry {
    RoomEntry {
        uri: r.uri,
        cid: r.cid,
        space_uri: r.space_uri,
        author_did: r.author_did,
        author_handle: r.author_handle,
        author_display_name: r.author_display_name,
        author_avatar_url: r.author_avatar_url,
        name: r.name,
        description: r.description,
        created_at: r.created_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    }
}

/// Ensure the actor is a member of the room's space; returns the room row.
async fn require_room_member(state: &AppState, room_uri: &str, did: &str) -> AppResult<RoomRow> {
    let room = RoomRow::find_by_uri(&state.db, room_uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("room {room_uri} not found")))?;
    require_space_role(state, &room.space_uri, did, &[ROLE_OWNER, ROLE_ADMIN, ROLE_MEMBER]).await?;
    Ok(room)
}

#[derive(Debug, Deserialize)]
pub struct CreateRoomRequest {
    pub name: String,
    pub description: Option<String>,
}

/// POST /api/chat/spaces/{uri}/rooms — create a room in a space.
pub async fn create_room(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(space_uri): Path<String>,
    Json(req): Json<CreateRoomRequest>,
) -> AppResult<Json<RoomEntry>> {
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::BadRequest("Room name is required".into()));
    }
    if name.chars().count() > 100 {
        return Err(AppError::BadRequest("Room name is limited to 100 characters".into()));
    }
    let did = require_did(&state, &headers).await?;
    let space = SpaceRow::find_by_uri(&state.db, &space_uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("space {space_uri} not found")))?;
    require_space_role(&state, &space_uri, &did, &[ROLE_OWNER, ROLE_ADMIN, ROLE_MEMBER]).await?;

    let now = chrono::Utc::now();
    let rkey = new_rkey(now);
    let record = serde_json::json!({
        "$type": ROOM_COLLECTION,
        "space": { "uri": space.uri, "cid": space.cid },
        "name": name,
        "description": req.description.as_deref().unwrap_or(""),
        "createdAt": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    });
    let (uri, cid) = pds_create(&state, &did, ROOM_COLLECTION, &rkey, &record).await?;

    RoomRow::upsert(
        &state.db,
        &NewRoom {
            uri: uri.clone(),
            cid: cid.clone(),
            space_uri: space_uri.clone(),
            author_did: did.clone(),
            name: name.clone(),
            description: req
                .description
                .as_deref()
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty()),
            created_at: now,
        },
    )
    .await?;

    let author = profile_for(&state, &did).await;
    Ok(Json(RoomEntry {
        uri,
        cid,
        space_uri,
        author_did: did,
        author_handle: author.handle,
        author_display_name: author.display_name,
        author_avatar_url: author.avatar_url,
        name,
        description: req.description.as_deref().map(|d| d.trim().to_string()).filter(|d| !d.is_empty()),
        created_at: now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    }))
}

/// GET /api/chat/spaces/{uri}/rooms — list a space's rooms (members only).
pub async fn list_rooms(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(space_uri): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let did = require_did(&state, &headers).await?;
    require_space_role(&state, &space_uri, &did, &[ROLE_OWNER, ROLE_ADMIN, ROLE_MEMBER]).await?;

    #[derive(Debug, sqlx::FromRow)]
    struct RoomRowQ {
        uri: String,
        cid: String,
        space_uri: String,
        author_did: String,
        author_handle: String,
        author_display_name: Option<String>,
        author_avatar_url: Option<String>,
        name: String,
        description: Option<String>,
        created_at: chrono::DateTime<chrono::Utc>,
    }

    let rows: Vec<RoomRowQ> = sqlx::query_as(
        "SELECT r.uri AS uri, r.cid AS cid, r.space_uri AS space_uri,
                r.author_did AS author_did,
                COALESCE(dh.handle, r.author_did) AS author_handle,
                pr.display_name AS author_display_name, pr.avatar_url AS author_avatar_url,
                r.name AS name, r.description AS description, r.created_at AS created_at
         FROM rooms r
         LEFT JOIN appview_did_handle dh ON r.author_did = dh.did
         LEFT JOIN appview_profiles pr ON r.author_did = pr.did
         WHERE r.space_uri = $1
         ORDER BY r.created_at ASC",
    )
    .bind(&space_uri)
    .fetch_all(&state.db)
    .await?;

    let rooms: Vec<RoomEntry> = rows
        .into_iter()
        .map(|r| room_entry_row(RoomQueryRow {
            uri: r.uri,
            cid: r.cid,
            space_uri: r.space_uri,
            author_did: r.author_did,
            author_handle: r.author_handle,
            author_display_name: r.author_display_name,
            author_avatar_url: r.author_avatar_url,
            name: r.name,
            description: r.description,
            created_at: r.created_at,
        }))
        .collect();

    Ok(Json(serde_json::json!({ "rooms": rooms })))
}

#[derive(Debug, Deserialize)]
pub struct UpdateRoomRequest {
    pub name: Option<String>,
    pub description: Option<String>,
}

/// PATCH /api/chat/rooms/{uri} — rename a room (space owner/admin or the
/// room's author).
pub async fn update_room(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
    Json(req): Json<UpdateRoomRequest>,
) -> AppResult<Json<RoomEntry>> {
    let did = require_did(&state, &headers).await?;
    let room = RoomRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("room {uri} not found")))?;

    // Allowed: space owner/admin, or the room author.
    let role = SpaceMemberRow::role_of(&state.db, &room.space_uri, &did)
        .await?
        .ok_or_else(|| AppError::Forbidden("You are not a member of this space".into()))?;
    if role != ROLE_OWNER && role != ROLE_ADMIN && room.author_did != did {
        return Err(AppError::Forbidden("You don't have permission to edit this room".into()));
    }

    let name = req
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&room.name)
        .to_string();
    let description = req
        .description
        .as_deref()
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty())
        .or_else(|| room.description.clone());

    let now = chrono::Utc::now();
    let rkey = room.uri.rsplit('/').next().unwrap_or_default().to_string();
    let record = serde_json::json!({
        "$type": ROOM_COLLECTION,
        "space": { "uri": room.space_uri.clone(), "cid": room.cid.clone() },
        "name": name.clone(),
        "description": description.clone().unwrap_or_default(),
        "createdAt": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    });
    pds_create(&state, &did, ROOM_COLLECTION, &rkey, &record).await?;
    RoomRow::upsert(
        &state.db,
        &NewRoom {
            uri: uri.clone(),
            cid: room.cid.clone(),
            space_uri: room.space_uri.clone(),
            author_did: room.author_did.clone(),
            name: name.clone(),
            description: description.clone(),
            created_at: room.created_at,
        },
    )
    .await?;

    let author = profile_for(&state, &room.author_did).await;
    Ok(Json(RoomEntry {
        uri,
        cid: room.cid,
        space_uri: room.space_uri,
        author_did: room.author_did,
        author_handle: author.handle,
        author_display_name: author.display_name,
        author_avatar_url: author.avatar_url,
        name,
        description,
        created_at: room.created_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    }))
}

/// DELETE /api/chat/rooms/{uri} — delete a room (space owner/admin or the
/// room author). Removes the room record from the author's PDS and the room
/// + its messages from the AppView index.
pub async fn delete_room(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let did = require_did(&state, &headers).await?;
    let room = RoomRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("room {uri} not found")))?;

    let role = SpaceMemberRow::role_of(&state.db, &room.space_uri, &did)
        .await?
        .ok_or_else(|| AppError::Forbidden("You are not a member of this space".into()))?;
    if role != ROLE_OWNER && role != ROLE_ADMIN && room.author_did != did {
        return Err(AppError::Forbidden("You don't have permission to delete this room".into()));
    }

    pds_delete(&state, &room.author_did, ROOM_COLLECTION, &uri).await;
    let _ = RoomMessageRow::delete_by_room(&state.db, &uri).await;
    RoomRow::delete_by_uri(&state.db, &uri).await?;

    Ok(Json(serde_json::json!({ "deleted": true, "uri": uri })))
}

// ── Messages (threads via reply_to) ────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct SendMessageRequest {
    pub text: String,
    /// URI of the message this replies to (thread support, FR-20).
    pub reply_to: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MessageEntry {
    pub uri: String,
    pub cid: String,
    pub room_uri: String,
    pub author_did: String,
    pub author_handle: String,
    pub author_display_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub content: String,
    pub reply_to: Option<String>,
    /// Preview of the replied-to message content (for thread rendering).
    pub reply_preview: Option<String>,
    pub created_at: String,
}

/// POST /api/chat/rooms/{uri}/messages — send a room message. `reply_to`
/// (a message URI in the same room) creates a threaded reply.
pub async fn send_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(room_uri): Path<String>,
    Json(req): Json<SendMessageRequest>,
) -> AppResult<Json<MessageEntry>> {
    let text = req.text.trim().to_string();
    if text.is_empty() {
        return Err(AppError::BadRequest("Message text is required".into()));
    }
    if text.chars().count() > 10_000 {
        return Err(AppError::BadRequest("Message is limited to 10000 characters".into()));
    }
    let did = require_did(&state, &headers).await?;
    let room = require_room_member(&state, &room_uri, &did).await?;

    // Thread validation: reply_to must reference a message in the same room.
    let mut reply_cid: Option<String> = None;
    if let Some(reply_to) = req.reply_to.as_deref().filter(|r| !r.is_empty()) {
        let parent = RoomMessageRow::find_by_uri(&state.db, reply_to)
            .await?
            .ok_or_else(|| AppError::BadRequest("reply_to message not found".into()))?;
        if parent.room_uri != room_uri {
            return Err(AppError::BadRequest(
                "reply_to must reference a message in the same room".into(),
            ));
        }
        reply_cid = Some(parent.cid);
    }

    let now = chrono::Utc::now();
    let rkey = new_rkey(now);
    let record = serde_json::json!({
        "$type": MESSAGE_COLLECTION,
        "room": { "uri": room.uri, "cid": room.cid },
        "text": text.clone(),
        "replyTo": req.reply_to.as_deref().map(|uri| serde_json::json!({ "uri": uri, "cid": reply_cid })),
        "createdAt": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    });
    let (uri, cid) = pds_create(&state, &did, MESSAGE_COLLECTION, &rkey, &record).await?;

    RoomMessageRow::upsert(
        &state.db,
        &NewRoomMessage {
            uri: uri.clone(),
            cid: cid.clone(),
            room_uri: room_uri.clone(),
            author_did: did.clone(),
            content: text.clone(),
            reply_to: req
                .reply_to
                .as_deref()
                .map(str::to_string)
                .filter(|r| !r.is_empty()),
            created_at: now,
        },
    )
    .await?;

    // Notify the other space members (FR-25: chat_message).
    let members = SpaceMemberRow::list_by_space(&state.db, &room.space_uri)
        .await
        .unwrap_or_default();
    let preview = text.chars().take(120).collect::<String>();
    for m in &members {
        if m.member_did != did {
            crate::api::notifications::insert_notification(
                &state,
                &m.member_did,
                crate::api::notifications::NT_CHAT_MESSAGE,
                &did,
                Some(&uri),
                Some(&preview),
            )
            .await;
        }
    }

    let author = profile_for(&state, &did).await;
    let reply_preview = match req.reply_to.as_deref().filter(|r| !r.is_empty()) {
        Some(parent_uri) => sqlx::query_scalar::<_, String>(
            "SELECT content FROM room_messages WHERE uri = $1",
        )
        .bind(parent_uri)
        .fetch_optional(&state.db)
        .await?
        .map(|c| c.chars().take(120).collect()),
        None => None,
    };

    Ok(Json(MessageEntry {
        uri,
        cid,
        room_uri,
        author_did: did,
        author_handle: author.handle,
        author_display_name: author.display_name,
        author_avatar_url: author.avatar_url,
        content: text,
        reply_to: req.reply_to.as_deref().map(str::to_string).filter(|r| !r.is_empty()),
        reply_preview,
        created_at: now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    }))
}

#[derive(Debug, Deserialize)]
pub struct ListMessagesParams {
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

/// GET /api/chat/rooms/{uri}/messages — room messages, newest first, with
/// author profiles and thread reply previews. Cursor = created_at of the
/// last message on the previous page.
pub async fn list_messages(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(room_uri): Path<String>,
    Query(params): Query<ListMessagesParams>,
) -> AppResult<Json<serde_json::Value>> {
    let did = require_did(&state, &headers).await?;
    require_room_member(&state, &room_uri, &did).await?;

    let limit = params.limit.unwrap_or_else(default_limit).clamp(1, 100);
    let fetch = limit + 1;
    let cursor = params
        .cursor
        .as_deref()
        .and_then(|c| chrono::DateTime::parse_from_rfc3339(c).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc));

    #[derive(Debug, sqlx::FromRow)]
    struct MessageQueryRow {
        uri: String,
        cid: String,
        room_uri: String,
        author_did: String,
        author_handle: String,
        author_display_name: Option<String>,
        author_avatar_url: Option<String>,
        content: String,
        reply_to: Option<String>,
        reply_preview: Option<String>,
        created_at: chrono::DateTime<chrono::Utc>,
    }

    let rows: Vec<MessageQueryRow> = match cursor {
        Some(c) => sqlx::query_as(
            "SELECT m.uri AS uri, m.cid AS cid, m.room_uri AS room_uri,
                    m.author_did AS author_did,
                    COALESCE(dh.handle, m.author_did) AS author_handle,
                    pr.display_name AS author_display_name, pr.avatar_url AS author_avatar_url,
                    m.content AS content, m.reply_to AS reply_to,
                    rp.content AS reply_preview,
                    m.created_at AS created_at
             FROM room_messages m
             LEFT JOIN appview_did_handle dh ON m.author_did = dh.did
             LEFT JOIN appview_profiles pr ON m.author_did = pr.did
             LEFT JOIN room_messages rp ON m.reply_to = rp.uri
             WHERE m.room_uri = $1 AND m.created_at < $2
             ORDER BY m.created_at DESC
             LIMIT $3",
        )
        .bind(&room_uri)
        .bind(c)
        .bind(fetch)
        .fetch_all(&state.db)
        .await?,
        None => sqlx::query_as(
            "SELECT m.uri AS uri, m.cid AS cid, m.room_uri AS room_uri,
                    m.author_did AS author_did,
                    COALESCE(dh.handle, m.author_did) AS author_handle,
                    pr.display_name AS author_display_name, pr.avatar_url AS author_avatar_url,
                    m.content AS content, m.reply_to AS reply_to,
                    rp.content AS reply_preview,
                    m.created_at AS created_at
             FROM room_messages m
             LEFT JOIN appview_did_handle dh ON m.author_did = dh.did
             LEFT JOIN appview_profiles pr ON m.author_did = pr.did
             LEFT JOIN room_messages rp ON m.reply_to = rp.uri
             WHERE m.room_uri = $1
             ORDER BY m.created_at DESC
             LIMIT $2",
        )
        .bind(&room_uri)
        .bind(fetch)
        .fetch_all(&state.db)
        .await?,
    };

    let has_more = rows.len() as i64 > limit;
    let messages: Vec<MessageEntry> = rows
        .into_iter()
        .take(limit as usize)
        .map(|r| MessageEntry {
            uri: r.uri,
            cid: r.cid,
            room_uri: r.room_uri,
            author_did: r.author_did,
            author_handle: r.author_handle,
            author_display_name: r.author_display_name,
            author_avatar_url: r.author_avatar_url,
            content: r.content,
            reply_to: r.reply_to,
            reply_preview: r.reply_preview,
            created_at: r.created_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        })
        .collect();
    let cursor = if has_more {
        messages.last().map(|m| m.created_at.clone())
    } else {
        None
    };

    Ok(Json(serde_json::json!({
        "messages": messages,
        "cursor": cursor,
    })))
}

#[derive(Debug, Deserialize)]
pub struct UpdateMessageRequest {
    pub text: String,
}

/// PATCH /api/chat/messages/{uri} — edit one of your own messages.
pub async fn update_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
    Json(req): Json<UpdateMessageRequest>,
) -> AppResult<Json<MessageEntry>> {
    let text = req.text.trim().to_string();
    if text.is_empty() {
        return Err(AppError::BadRequest("Message text is required".into()));
    }
    if text.chars().count() > 10_000 {
        return Err(AppError::BadRequest("Message is limited to 10000 characters".into()));
    }
    let did = require_did(&state, &headers).await?;
    let msg = RoomMessageRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("message {uri} not found")))?;
    if msg.author_did != did {
        return Err(AppError::Forbidden("Only the author can edit a message".into()));
    }

    let now = chrono::Utc::now();
    let rkey = uri.rsplit('/').next().unwrap_or_default().to_string();
    let record = serde_json::json!({
        "$type": MESSAGE_COLLECTION,
        "room": { "uri": msg.room_uri.clone(), "cid": msg.cid.clone() },
        "text": text.clone(),
        "replyTo": msg.reply_to.as_deref().map(|parent_uri| serde_json::json!({ "uri": parent_uri })),
        "createdAt": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    });
    pds_create(&state, &did, MESSAGE_COLLECTION, &rkey, &record).await?;
    RoomMessageRow::upsert(
        &state.db,
        &NewRoomMessage {
            uri: uri.clone(),
            cid: msg.cid.clone(),
            room_uri: msg.room_uri.clone(),
            author_did: did.clone(),
            content: text.clone(),
            reply_to: msg.reply_to.clone(),
            created_at: msg.created_at,
        },
    )
    .await?;

    let author = profile_for(&state, &did).await;
    let reply_preview = match msg.reply_to.as_deref() {
        Some(parent_uri) => sqlx::query_scalar::<_, String>(
            "SELECT content FROM room_messages WHERE uri = $1",
        )
        .bind(parent_uri)
        .fetch_optional(&state.db)
        .await?
        .map(|c| c.chars().take(120).collect()),
        None => None,
    };

    Ok(Json(MessageEntry {
        uri,
        cid: msg.cid,
        room_uri: msg.room_uri,
        author_did: did,
        author_handle: author.handle,
        author_display_name: author.display_name,
        author_avatar_url: author.avatar_url,
        content: text,
        reply_to: msg.reply_to,
        reply_preview,
        created_at: msg.created_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    }))
}

/// DELETE /api/chat/messages/{uri} — delete one of your own messages.
pub async fn delete_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let did = require_did(&state, &headers).await?;
    let msg = RoomMessageRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("message {uri} not found")))?;
    if msg.author_did != did {
        return Err(AppError::Forbidden("Only the author can delete a message".into()));
    }

    pds_delete(&state, &did, MESSAGE_COLLECTION, &uri).await;
    RoomMessageRow::delete_by_uri(&state.db, &uri).await?;

    Ok(Json(serde_json::json!({ "deleted": true, "uri": uri })))
}
