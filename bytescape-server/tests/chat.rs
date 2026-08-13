//! Integration tests for BYTES-63 — Chat: DMs + groups (FR-19 + FR-20).
//!
//! Covers both chat layers from AD-01d:
//!
//! **Layer 2 — Group chat (`space.bytescape.*`, Roomy structure):**
//!   * create a space (owner membership auto-created) → visible in the
//!     viewer's space list with `member_count` + `my_role`;
//!   * a second user joins (member record + count bump), duplicate join
//!     conflicts, non-member is denied rooms/messages;
//!   * create/list rooms; send a message; reply with `reply_to` (threads) —
//!     the reply lists with a `reply_preview` of the parent;
//!   * edit own message; only the author can delete/edit;
//!   * members receive a `chat_message` notification on new messages;
//!   * leave (owner cannot leave; must delete); owner deletes the space and
//!     the whole subtree disappears.
//!
//! **Layer 1 — 1:1 DMs (`chat.bsky.convo.*` proxy):**
//!   * without a linked Bluesky account → 401 with an actionable message;
//!   * with a linked account, the backend proxies to the configured chat
//!     service (a local mock here) forwarding the user's token, and passes
//!     the service response through to the client.
//!
//! Requires a running Postgres on localhost:5432 (database: bytescape).
//! Run with:
//!   `cargo test --test chat -- --ignored --test-threads=1`

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use bytescape_server::api;
use bytescape_server::auth::jwt::create_access_token;
use bytescape_server::db;
use bytescape_server::db::linked_accounts::LinkedAccountRow;
use bytescape_server::db::users::UserRow;
use bytescape_server::{AppState, config};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

const JWT_SECRET: &str = "test-secret-at-least-32-chars-long!!";

async fn test_pool() -> db::DbPool {
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://bytescape:bytescape@localhost:5432/bytescape".to_string());
    db::connect(&database_url)
        .await
        .expect("failed to connect to test database")
}

async fn create_test_user(pool: &db::DbPool, prefix: &str) -> (UserRow, String) {
    let stamp = chrono::Utc::now().timestamp_millis() % 1_000_000;
    let username = format!("{prefix}{stamp}p{}", std::process::id());
    let email = format!("{username}@test.bytescape.local");
    let password_hash =
        bytescape_server::auth::password::hash_password("correct-horse-battery-staple")
            .expect("hash");
    let user = UserRow::create(
        pool,
        &username,
        Some(&email),
        Some(&password_hash),
        "bytescape",
    )
    .await
    .expect("create user");
    UserRow::update_status(pool, user.id, "active")
        .await
        .expect("activate");
    bytescape_server::pds::account::create_pds_account(
        pool,
        user.id,
        &username,
        "test.bytescape.local",
    )
    .await
    .expect("create pds account");

    let user = UserRow::find_by_id(pool, user.id)
        .await
        .expect("refetch user")
        .expect("user exists");

    let token = create_access_token(
        JWT_SECRET,
        &user.id.to_string(),
        &user.username,
        "bytescape",
        user.did.as_deref(),
    )
    .expect("sign access token");

    (user, token)
}

/// Build the full API router with a real AppState. `chat_service_url` is
/// injectable so the DM proxy can be pointed at a local mock service.
async fn build_app(pool: db::DbPool, chat_service_url: &str) -> axum::Router {
    let config = Arc::new(config::AppConfig {
        database_url: "postgres://bytescape:bytescape@localhost:5432/bytescape".to_string(),
        jwt_secret: JWT_SECRET.to_string(),
        domain: "bytescape.social".to_string(),
        port: 8080,
        frontend_url: "http://localhost:1420".to_string(),
        s3_endpoint: None,
        s3_access_key: None,
        s3_secret_key: None,
        s3_bucket: None,
        s3_public_base_url: None,
        bluesky_client_id: "http://127.0.0.1:8080/oauth/client-metadata.json".to_string(),
        bluesky_redirect_uri: "http://127.0.0.1:8080/api/auth/bluesky/callback".to_string(),
        bluesky_authorize_url: "https://bsky.social/oauth/authorize".to_string(),
        bluesky_token_url: "https://bsky.social/oauth/token".to_string(),
        bluesky_par_url: "https://bsky.social/oauth/par".to_string(),
        bluesky_plc_directory: "https://plc.directory".to_string(),
        bluesky_scope: "atproto transition:generic".to_string(),
        chat_service_url: chat_service_url.to_string(),
        mastodon_redirect_uri: "http://localhost:8080/api/auth/mastodon/callback".to_string(),
        google_client_id: String::new(),
        google_client_secret: String::new(),
        smtp_host: "localhost".to_string(),
        smtp_port: 587,
        smtp_username: String::new(),
        smtp_password: String::new(),
        dev_email: true,
        smtp_from_address: "noreply@bytescape.social".to_string(),
        hcaptcha_secret: String::new(),
        hcaptcha_site_key: String::new(),
        require_invite_code: false,
        admin_token: "changeme-admin-token".to_string(),
    });
    let state = AppState {
        config,
        db: pool,
        handle_cache: Some(bytescape_server::appview::handle_resolver::new_cache()),
        import_hub: Arc::new(bytescape_server::api::import::ImportProgressHub::new()),
        notif_tx: AppState::notification_channel(),
    };
    api::routes(axum::Router::new()).with_state(state)
}

async fn req(
    app: &axum::Router,
    method: &str,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(t) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {t}"));
    }
    let request = match body {
        Some(b) => builder
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string()))
            .unwrap(),
        None => builder.body(Body::empty()).unwrap(),
    };
    let resp = app.clone().oneshot(request).await.expect("request");
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 4 * 1024 * 1024)
        .await
        .expect("read body");
    let raw = String::from_utf8_lossy(&bytes).to_string();
    let parsed = serde_json::from_str(&raw).unwrap_or_else(|_| Value::String(raw));
    (status, parsed)
}

/// Encode an AT URI for use in a path segment (the frontend does the same).
fn enc(uri: &str) -> String {
    uri.replace('%', "%25").replace('/', "%2F").replace(':', "%3A")
}

/// A canned chat-service convo for mock responses.
fn mock_convo() -> Value {
    json!({
        "id": "did:example:alice/convo123",
        "rev": "1",
        "members": [
            { "did": "did:plc:mockuser", "handle": "mockuser.bsky.social" },
            { "did": "did:plc:other", "handle": "other.bsky.social" }
        ],
        "lastMessage": {
            "id": "msg1",
            "rev": "1",
            "text": "hey!",
            "sentAt": "2026-08-13T12:00:00.000Z"
        },
        "unreadCount": 2
    })
}

/// Start a mock Bluesky chat service on a random localhost port. Returns the
/// base URL. The mock echoes the `Authorization` header back so tests can
/// assert the user's token was forwarded (Bytescape acts as chat client).
fn mock_chat_service() -> String {
    let (addr_tx, addr_rx) = std::sync::mpsc::channel::<std::net::SocketAddr>();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("mock runtime");
        rt.block_on(async move {
            // Bind inside the tokio runtime so the socket registers with the
            // reactor (std listeners cannot be converted into tokio ones).
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
                .await
                .expect("bind mock chat service");
            let addr = listener.local_addr().expect("mock addr");
            addr_tx.send(addr).expect("send mock addr");
            let app = axum::Router::new()
                .route(
                    "/xrpc/chat.bsky.convo.listConvos",
                    axum::routing::get(mock_list_convos),
                )
                .route(
                    "/xrpc/chat.bsky.convo.getMessages",
                    axum::routing::get(mock_get_messages),
                )
                .route(
                    "/xrpc/chat.bsky.convo.sendMessage",
                    axum::routing::post(mock_send_message),
                )
                .route(
                    "/xrpc/chat.bsky.convo.getConvoForMembers",
                    axum::routing::post(mock_get_convo_for_members),
                )
                .route(
                    "/xrpc/chat.bsky.convo.updateRead",
                    axum::routing::post(mock_ok),
                )
                .route(
                    "/xrpc/chat.bsky.convo.muteConvo",
                    axum::routing::post(mock_ok),
                )
                .route(
                    "/xrpc/chat.bsky.convo.unmuteConvo",
                    axum::routing::post(mock_ok),
                )
                .route(
                    "/xrpc/chat.bsky.convo.leaveConvo",
                    axum::routing::post(mock_ok),
                );
            axum::serve(listener, app).await.expect("serve mock chat service");
        });
    });
    let addr = addr_rx.recv().expect("receive mock addr");
    format!("http://{addr}")
}

fn echo_auth(headers: &axum::http::HeaderMap) -> Value {
    json!({
        "echo_auth": headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
    })
}

async fn mock_list_convos(
    headers: axum::http::HeaderMap,
) -> axum::Json<Value> {
    axum::Json(json!({
        "convos": [mock_convo()],
        "cursor": null,
        "echo_auth": echo_auth(&headers)["echo_auth"],
    }))
}

async fn mock_get_messages(
    headers: axum::http::HeaderMap,
) -> axum::Json<Value> {
    axum::Json(json!({
        "messages": [
            { "id": "msg1", "rev": "1", "text": "hi there", "sentAt": "2026-08-13T12:00:00.000Z" }
        ],
        "cursor": null,
        "echo_auth": echo_auth(&headers)["echo_auth"],
    }))
}

async fn mock_send_message(
    headers: axum::http::HeaderMap,
    axum::extract::Json(body): axum::extract::Json<Value>,
) -> axum::Json<Value> {
    axum::Json(json!({
        "message": {
            "id": "msg-new",
            "rev": "1",
            "text": body["message"]["text"],
            "sentAt": "2026-08-13T12:01:00.000Z",
        },
        "echo_auth": echo_auth(&headers)["echo_auth"],
    }))
}

async fn mock_get_convo_for_members(
    headers: axum::http::HeaderMap,
) -> axum::Json<Value> {
    axum::Json(json!({
        "convo": mock_convo(),
        "echo_auth": echo_auth(&headers)["echo_auth"],
    }))
}

async fn mock_ok() -> axum::Json<Value> {
    axum::Json(json!({ "ok": true }))
}

// ── Group chat CRUD + threads ───────────────────────────────────────

#[tokio::test]
#[ignore]
async fn group_spaces_rooms_messages_crud_and_threads() {
    let pool = test_pool().await;
    let app = build_app(pool.clone(), "https://chat.bsky.social").await;
    let (owner, owner_token) = create_test_user(&pool, "chatowner").await;
    let (member, member_token) = create_test_user(&pool, "chatmember").await;
    let owner_did = owner.did.clone().unwrap_or_default();
    let member_did = member.did.clone().unwrap_or_default();

    // ── Space creation (owner membership auto-created) ──────────────
    let name = format!("Terminal Club {}", chrono::Utc::now().timestamp_millis());
    let (status, space) = req(
        &app,
        "POST",
        "/api/chat/spaces",
        Some(&owner_token),
        Some(json!({
            "name": name,
            "description": "A space for terminal theme enjoyers",
            "handle": "terminal-club",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "create space: {space}");
    let space_uri = space["uri"].as_str().expect("space uri").to_string();
    assert!(space_uri.starts_with("at://"), "space uri: {space_uri}");
    assert_eq!(space["name"], json!(name));
    assert_eq!(space["member_count"], json!(1));
    assert_eq!(space["my_role"], json!("owner"));

    // ── Viewer's space list includes the new space ──────────────────
    let (status, list) = req(&app, "GET", "/api/chat/spaces?mine=1", Some(&owner_token), None).await;
    assert_eq!(status, StatusCode::OK);
    let spaces = list["spaces"].as_array().expect("spaces array");
    assert!(
        spaces.iter().any(|s| s["uri"] == json!(space_uri)),
        "new space in viewer list: {list}"
    );
    let mine = spaces.iter().find(|s| s["uri"] == json!(space_uri)).unwrap();
    assert_eq!(mine["my_role"], json!("owner"));
    assert_eq!(mine["member_count"], json!(1));
    assert_eq!(mine["author_did"], json!(owner_did));

    // ── Second user joins; duplicate join conflicts ─────────────────
    let (status, joined) = req(
        &app,
        "POST",
        &format!("/api/chat/spaces/{}/join", enc(&space_uri)),
        Some(&member_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "join: {joined}");
    assert_eq!(joined["member_did"], json!(member_did));
    assert_eq!(joined["member_count"], json!(2));

    let (status, dup) = req(
        &app,
        "POST",
        &format!("/api/chat/spaces/{}/join", enc(&space_uri)),
        Some(&member_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "duplicate join conflicts: {dup}");

    // ── Space detail: member sees rooms; non-member does not ─────────
    let (status, detail) = req(
        &app,
        "GET",
        &format!("/api/chat/spaces/{}", enc(&space_uri)),
        Some(&member_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "space detail: {detail}");
    assert_eq!(detail["is_member"], json!(true));
    assert_eq!(detail["space"]["member_count"], json!(2));
    assert_eq!(detail["space"]["my_role"], json!("member"));
    assert_eq!(detail["rooms"].as_array().map(|r| r.len()).unwrap_or(0), 0);

    // ── Rooms ───────────────────────────────────────────────────────
    let (status, room) = req(
        &app,
        "POST",
        &format!("/api/chat/spaces/{}/rooms", enc(&space_uri)),
        Some(&owner_token),
        Some(json!({ "name": "general", "description": "Default room" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "create room: {room}");
    let room_uri = room["uri"].as_str().expect("room uri").to_string();
    assert_eq!(room["name"], json!("general"));
    assert_eq!(room["space_uri"], json!(space_uri));

    let (status, rooms) = req(
        &app,
        "GET",
        &format!("/api/chat/spaces/{}/rooms", enc(&space_uri)),
        Some(&member_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let rooms = rooms["rooms"].as_array().expect("rooms array");
    assert_eq!(rooms.len(), 1, "one room: {rooms:?}");
    assert_eq!(rooms[0]["uri"], json!(room_uri));

    // ── Messages + threads (reply_to) ───────────────────────────────
    let (status, msg1) = req(
        &app,
        "POST",
        &format!("/api/chat/rooms/{}/messages", enc(&room_uri)),
        Some(&member_token),
        Some(json!({ "text": "hello from member" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "send message: {msg1}");
    let msg1_uri = msg1["uri"].as_str().expect("msg uri").to_string();
    assert_eq!(msg1["content"], json!("hello from member"));
    assert_eq!(msg1["author_did"], json!(member_did));
    assert_eq!(msg1["reply_to"], Value::Null);

    // Reply with reply_to → threaded; the reply preview shows the parent.
    let (status, reply) = req(
        &app,
        "POST",
        &format!("/api/chat/rooms/{}/messages", enc(&room_uri)),
        Some(&owner_token),
        Some(json!({ "text": "welcome!", "reply_to": msg1_uri })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "send reply: {reply}");
    assert_eq!(reply["reply_to"], json!(msg1_uri));
    assert_eq!(reply["reply_preview"], json!("hello from member"));

    // reply_to must reference a message in the same room.
    let (status, bad_reply) = req(
        &app,
        "POST",
        &format!("/api/chat/rooms/{}/messages", enc(&room_uri)),
        Some(&owner_token),
        Some(json!({ "text": "bad thread", "reply_to": "at://did:example:x/space.bytescape.message/nope" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "cross-room/unknown reply rejected: {bad_reply}");

    // ── Message list: newest first with reply previews ──────────────
    let (status, messages) = req(
        &app,
        "GET",
        &format!("/api/chat/rooms/{}/messages", enc(&room_uri)),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "list messages: {messages}");
    let messages = messages["messages"].as_array().expect("messages array");
    assert_eq!(messages.len(), 2, "two messages: {messages:?}");
    assert_eq!(messages[0]["uri"], json!(reply["uri"]), "newest first");
    assert_eq!(messages[0]["reply_to"], json!(msg1_uri));
    assert_eq!(messages[0]["reply_preview"], json!("hello from member"));
    assert_eq!(messages[0]["author_did"], json!(owner_did));
    assert_eq!(messages[1]["uri"], json!(msg1_uri));

    // ── Edit own message; only the author can edit/delete ───────────
    let (status, edited) = req(
        &app,
        "PATCH",
        &format!("/api/chat/messages/{}", enc(&msg1_uri)),
        Some(&member_token),
        Some(json!({ "text": "hello from member (edited)" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "edit message: {edited}");
    assert_eq!(edited["content"], json!("hello from member (edited)"));

    let (status, forbidden_edit) = req(
        &app,
        "PATCH",
        &format!("/api/chat/messages/{}", enc(&msg1_uri)),
        Some(&owner_token),
        Some(json!({ "text": "hijack" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "non-author edit forbidden: {forbidden_edit}");

    let (status, forbidden_delete) = req(
        &app,
        "DELETE",
        &format!("/api/chat/messages/{}", enc(&msg1_uri)),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "non-author delete forbidden: {forbidden_delete}");

    let (status, deleted) = req(
        &app,
        "DELETE",
        &format!("/api/chat/messages/{}", enc(&msg1_uri)),
        Some(&member_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "delete own message: {deleted}");
    assert_eq!(deleted["deleted"], json!(true));

    // ── Members receive a chat_message notification (FR-25) ─────────
    let (status, notifs) = req(
        &app,
        "GET",
        "/api/notifications?type=chat_message",
        Some(&member_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "notifications: {notifs}");
    let notifs = notifs["notifications"].as_array().expect("notifications array");
    assert!(
        notifs.iter().any(|n| n["subject_uri"] == json!(reply["uri"])),
        "member notified about the room message: {notifs:?}"
    );

    // ── Non-member cannot read rooms/messages ───────────────────────
    let (outsider, outsider_token) = create_test_user(&pool, "chatoutsider").await;
    let _ = outsider;
    let (status, denied) = req(
        &app,
        "GET",
        &format!("/api/chat/rooms/{}/messages", enc(&room_uri)),
        Some(&outsider_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "non-member denied: {denied}");

    // ── Leave: owner cannot leave; member leaves and count drops ────
    let (status, owner_leave) = req(
        &app,
        "DELETE",
        &format!("/api/chat/spaces/{}/members", enc(&space_uri)),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "owner cannot leave: {owner_leave}");

    let (status, left) = req(
        &app,
        "DELETE",
        &format!("/api/chat/spaces/{}/members", enc(&space_uri)),
        Some(&member_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "leave: {left}");
    assert_eq!(left["member_count"], json!(1));

    let (status, detail_after) = req(
        &app,
        "GET",
        &format!("/api/chat/spaces/{}", enc(&space_uri)),
        Some(&member_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail_after["is_member"], json!(false), "left member no longer in space");

    // ── Owner deletes the space; everything disappears ──────────────
    let (status, del) = req(
        &app,
        "DELETE",
        &format!("/api/chat/spaces/{}", enc(&space_uri)),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "delete space: {del}");
    assert_eq!(del["deleted"], json!(true));

    let (status, gone) = req(
        &app,
        "GET",
        &format!("/api/chat/spaces/{}", enc(&space_uri)),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "space gone after delete: {gone}");

    let (status, room_gone) = req(
        &app,
        "GET",
        &format!("/api/chat/rooms/{}/messages", enc(&room_uri)),
        Some(&owner_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "room gone with the space: {room_gone}");
}

#[tokio::test]
#[ignore]
async fn space_permissions_roles_and_rename() {
    let pool = test_pool().await;
    let app = build_app(pool.clone(), "https://chat.bsky.social").await;
    let (_owner, owner_token) = create_test_user(&pool, "chatperm").await;
    let (member, member_token) = create_test_user(&pool, "chatperm2").await;

    let (_, space) = req(
        &app,
        "POST",
        "/api/chat/spaces",
        Some(&owner_token),
        Some(json!({ "name": "Perm Space" })),
    )
    .await;
    let space_uri = space["uri"].as_str().unwrap().to_string();

    // Join, then promote to admin; member can rename the space.
    let _ = req(
        &app,
        "POST",
        &format!("/api/chat/spaces/{}/join", enc(&space_uri)),
        Some(&member_token),
        None,
    )
    .await;
    let (status, promoted) = req(
        &app,
        "PATCH",
        &format!("/api/chat/spaces/{}/members/{}", enc(&space_uri), enc(&member.did.clone().unwrap_or_default())),
        Some(&owner_token),
        Some(json!({ "role": "admin" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "promote: {promoted}");
    assert_eq!(promoted["role"], json!("admin"));

    // Admin renames the space.
    let (status, renamed) = req(
        &app,
        "PATCH",
        &format!("/api/chat/spaces/{}", enc(&space_uri)),
        Some(&member_token),
        Some(json!({ "name": "Perm Space Renamed" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "admin rename: {renamed}");
    assert_eq!(renamed["name"], json!("Perm Space Renamed"));

    // Plain member (the owner demoted back) cannot rename.
    let _ = req(
        &app,
        "PATCH",
        &format!("/api/chat/spaces/{}/members/{}", enc(&space_uri), enc(&member.did.clone().unwrap_or_default())),
        Some(&owner_token),
        Some(json!({ "role": "member" })),
    )
    .await;
    let (status, denied_rename) = req(
        &app,
        "PATCH",
        &format!("/api/chat/spaces/{}", enc(&space_uri)),
        Some(&member_token),
        Some(json!({ "name": "Nope" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "member cannot rename: {denied_rename}");

    // Non-owner cannot delete the space.
    let (status, denied_delete) = req(
        &app,
        "DELETE",
        &format!("/api/chat/spaces/{}", enc(&space_uri)),
        Some(&member_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "member cannot delete: {denied_delete}");
}

// ── Layer 1 — DM proxy ──────────────────────────────────────────────

#[tokio::test]
#[ignore]
async fn dm_proxy_requires_linked_bluesky_account() {
    let pool = test_pool().await;
    let app = build_app(pool.clone(), "https://chat.bsky.social").await;
    let (_, token) = create_test_user(&pool, "chatdm").await;

    // No linked Bluesky account → actionable 401 (screen spec §1.1 upsell).
    let (status, body) = req(&app, "GET", "/api/chat/convos", Some(&token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "unlinked user blocked: {body}");
    let message = body["message"].as_str().unwrap_or("");
    assert!(
        message.contains("Connect a Bluesky account"),
        "actionable message: {message}"
    );

    let (status, body) = req(
        &app,
        "POST",
        "/api/chat/convos",
        Some(&token),
        Some(json!({ "members": ["did:plc:someone"] })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "send path also gated: {body}");
}

#[tokio::test]
#[ignore]
async fn dm_proxy_forwards_token_and_passthrough() {
    let pool = test_pool().await;
    let mock_url = mock_chat_service();
    let app = build_app(pool.clone(), &mock_url).await;
    let (user, token) = create_test_user(&pool, "chatdm2").await;

    // Link a Bluesky account with an OAuth token (FR-27 path).
    LinkedAccountRow::create(
        &pool,
        user.id,
        "bluesky",
        "did:plc:mockuser",
        Some("mockuser.bsky.social"),
        Some("mock-oauth-token-123"),
        None,
        None,
        None,
    )
    .await
    .expect("link bluesky account");

    // GET /api/chat/convos → proxy passes the service response through and
    // forwarded the user's token (mock echoes the Authorization header).
    let (status, convos) = req(&app, "GET", "/api/chat/convos", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK, "list convos: {convos}");
    assert_eq!(convos["convos"][0]["id"], json!("did:example:alice/convo123"));
    assert_eq!(convos["convos"][0]["unreadCount"], json!(2));
    assert!(
        convos["echo_auth"].as_str().unwrap_or("").contains("mock-oauth-token-123"),
        "token forwarded as Bearer: {convos}"
    );

    // Find-or-create a convo for a member.
    let (status, convo) = req(
        &app,
        "POST",
        "/api/chat/convos",
        Some(&token),
        Some(json!({ "members": ["did:plc:other"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "get convo for members: {convo}");
    assert_eq!(convo["convo"]["id"], json!("did:example:alice/convo123"));

    // Send a message.
    let (status, sent) = req(
        &app,
        "POST",
        &format!("/api/chat/convos/{}/messages", enc("did:example:alice/convo123")),
        Some(&token),
        Some(json!({ "text": "hi from bytescape" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "send dm: {sent}");
    assert_eq!(sent["message"]["text"], json!("hi from bytescape"));

    // Fetch messages.
    let (status, messages) = req(
        &app,
        "GET",
        &format!("/api/chat/convos/{}/messages", enc("did:example:alice/convo123")),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "get messages: {messages}");
    assert_eq!(messages["messages"][0]["text"], json!("hi there"));

    // Mark read / mute / unmute / leave all proxy through.
    let (status, read) = req(
        &app,
        "POST",
        &format!("/api/chat/convos/{}/read", enc("did:example:alice/convo123")),
        Some(&token),
        Some(json!({ "message_id": "msg1" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "mark read: {read}");

    let (status, muted) = req(
        &app,
        "POST",
        &format!("/api/chat/convos/{}/mute", enc("did:example:alice/convo123")),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "mute: {muted}");
    assert_eq!(muted["ok"], json!(true));

    let (status, unmuted) = req(
        &app,
        "POST",
        &format!("/api/chat/convos/{}/unmute", enc("did:example:alice/convo123")),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "unmute: {unmuted}");

    let (status, left) = req(
        &app,
        "POST",
        &format!("/api/chat/convos/{}/leave", enc("did:example:alice/convo123")),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "leave: {left}");
}
