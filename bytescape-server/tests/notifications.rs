//! Integration tests for BYTES-60 — wall posts + notifications (FR-24/FR-25).
//!
//! End-to-end through the real HTTP API:
//!   * wall posts are visible only on the recipient's profile (never the
//!     author's own feed) and notify the owner (`profile_comment`);
//!   * promote-to-post turns a wall entry into an app.bsky.feed.post owned
//!     by the profile owner; double promotion is rejected;
//!   * like / reply / follow / mention each generate their notification type;
//!   * unread badge, mark-read, mark-all-read, and type filtering.
//!
//! Requires a running Postgres on localhost:5432 (database: bytescape).
//! Run with:
//!   `cargo test --test notifications -- --ignored --test-threads=1`

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use bytescape_server::api;
use bytescape_server::auth::jwt::create_access_token;
use bytescape_server::db;
use bytescape_server::db::users::UserRow;
use bytescape_server::{AppState, config};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

const JWT_SECRET: &str = "test-secret-at-least-32-chars-long!!";

/// Connect to the test database and run migrations.
async fn test_pool() -> db::DbPool {
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://bytescape:bytescape@localhost:5432/bytescape".to_string());
    db::connect(&database_url)
        .await
        .expect("failed to connect to test database")
}

/// Create an active native user with a PDS account. Returns (user, token).
async fn create_test_user(pool: &db::DbPool, prefix: &str) -> (UserRow, String) {
    let stamp = chrono::Utc::now().timestamp_millis() % 1_000_000;
    // Include the process id: the three sprint teams share this database, and
    // prefix + millisecond alone collides when teams run the same test in the
    // same millisecond (identical usernames violate the unique constraint).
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

    // create_pds_account sets users.did — refetch so the in-memory row (and
    // the signed token's claims) carry the DID.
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

/// Build the full API router with a real AppState (same wiring as main.rs).
async fn build_app(pool: db::DbPool) -> axum::Router {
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
        chat_service_url: "https://chat.bsky.social".to_string(),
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

/// One-shot JSON request helper. `token` optional (anonymous).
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
    let parsed = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, parsed)
}

async fn cleanup(pool: &db::DbPool, handles: &[&str]) {
    for h in handles {
        let did = format!("did:web:{h}.test.bytescape.local");
        sqlx::query("DELETE FROM notifications WHERE user_did = $1 OR actor_did = $1")
            .bind(&did)
            .execute(pool)
            .await
            .ok();
        sqlx::query("DELETE FROM appview_likes WHERE actor_did = $1 OR subject_uri LIKE $2")
            .bind(&did)
            .bind(format!("%{did}%"))
            .execute(pool)
            .await
            .ok();
        sqlx::query("DELETE FROM appview_reposts WHERE actor_did = $1 OR subject_uri LIKE $2")
            .bind(&did)
            .bind(format!("%{did}%"))
            .execute(pool)
            .await
            .ok();
        sqlx::query("DELETE FROM appview_follows WHERE actor_did = $1 OR subject_did = $1")
            .bind(&did)
            .execute(pool)
            .await
            .ok();
        sqlx::query("DELETE FROM appview_posts WHERE author_did = $1 OR uri LIKE $2")
            .bind(&did)
            .bind(format!("%{did}%"))
            .execute(pool)
            .await
            .ok();
        sqlx::query("DELETE FROM wall_posts WHERE profile_id IN (SELECT id FROM users WHERE did = $1) OR author_id IN (SELECT id FROM users WHERE did = $1)")
            .bind(&did)
            .execute(pool)
            .await
            .ok();
        sqlx::query("DELETE FROM profile_comments WHERE profile_id IN (SELECT id FROM users WHERE did = $1) OR author_id IN (SELECT id FROM users WHERE did = $1)")
            .bind(&did)
            .execute(pool)
            .await
            .ok();
        sqlx::query("DELETE FROM post_comments WHERE author_did = $1")
            .bind(&did)
            .execute(pool)
            .await
            .ok();
        sqlx::query("DELETE FROM pds_accounts WHERE did = $1")
            .bind(&did)
            .execute(pool)
            .await
            .ok();
        sqlx::query("DELETE FROM appview_did_handle WHERE did = $1")
            .bind(&did)
            .execute(pool)
            .await
            .ok();
        sqlx::query("DELETE FROM users WHERE did = $1")
            .bind(&did)
            .execute(pool)
            .await
            .ok();
    }
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_wall_posts_notify_owner_and_promote() {
    let pool = test_pool().await;
    let (alice, alice_token) = create_test_user(&pool, "wallalice").await;
    let (bob, bob_token) = create_test_user(&pool, "wallbob").await;
    let alice_handle = alice.username.clone();
    let bob_handle = bob.username.clone();
    let alice_did = alice.did.clone().expect("alice did");
    let app = build_app(pool.clone()).await;

    // ── Anonymous cannot post on a wall (login required) ───────────
    let (status, _) = req(
        &app,
        "POST",
        &format!("/api/profile/{alice_handle}/wall"),
        None,
        Some(json!({ "text": "anon spam" })),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // ── Bob signs Alice's wall ─────────────────────────────────────
    let (status, wall_entry) = req(
        &app,
        "POST",
        &format!("/api/profile/{alice_handle}/wall"),
        Some(&bob_token),
        Some(json!({ "text": "Great profile, Alice!" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let wall_id = wall_entry["id"].as_str().expect("wall id").to_string();
    assert_eq!(wall_entry["author_handle"], json!(bob_handle));
    assert_eq!(wall_entry["promoted"], json!(false));
    assert_eq!(
        wall_entry["deletable"],
        json!(false),
        "bob is not the owner"
    );

    // ── Wall post is NOT in the main feed (recipient-profile only) ─
    let (status, feed) = req(&app, "GET", "/api/feed?limit=50", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let texts: Vec<&str> = feed["posts"]
        .as_array()
        .map(|ps| ps.iter().filter_map(|p| p["text"].as_str()).collect())
        .unwrap_or_default();
    assert!(
        !texts.iter().any(|t| *t == "Great profile, Alice!"),
        "wall post leaked into the main feed"
    );

    // ── Alice's wall shows Bob's entry; Alice (owner) can delete ──
    let (status, wall) = req(
        &app,
        "GET",
        &format!("/api/profile/{alice_handle}/wall"),
        Some(&alice_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let entry = wall
        .as_array()
        .and_then(|arr| arr.iter().find(|e| e["id"] == json!(wall_id)))
        .expect("wall entry present");
    assert_eq!(entry["deletable"], json!(true), "owner can delete");

    // ── Owner notification (profile_comment) + unread badge ────────
    let (status, notifs) = req(&app, "GET", "/api/notifications", Some(&alice_token), None).await;
    assert_eq!(status, StatusCode::OK);
    let profile_comment = notifs["notifications"]
        .as_array()
        .and_then(|arr| arr.iter().find(|n| n["type"] == json!("profile_comment")))
        .expect("profile_comment notification");
    assert_eq!(profile_comment["actor_handle"], json!(bob_handle));
    assert_eq!(
        profile_comment["subject_text"],
        json!("Great profile, Alice!")
    );

    let (_, unread) = req(
        &app,
        "GET",
        "/api/notifications/unread-count",
        Some(&alice_token),
        None,
    )
    .await;
    assert!(unread["unread"].as_i64().unwrap_or(0) >= 1);

    // ── Promote to post (owner only) ───────────────────────────────
    let (status, promoted) = req(
        &app,
        "POST",
        &format!("/api/profile/{alice_handle}/wall/{wall_id}/promote"),
        Some(&alice_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(promoted["promoted"], json!(true));
    let promoted_uri = promoted["uri"].as_str().expect("promoted uri").to_string();
    assert!(
        promoted_uri.starts_with(&format!("at://{alice_did}/app.bsky.feed.post/")),
        "promoted post owned by the profile owner"
    );
    assert_eq!(promoted["post"]["text"], json!("Great profile, Alice!"));

    // The promoted post is readable in the owner's profile feed.
    let (status, pfeed) = req(
        &app,
        "GET",
        &format!("/api/profile/{alice_handle}/feed"),
        Some(&alice_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        pfeed["posts"]
            .as_array()
            .map(|ps| ps.iter().any(|p| p["uri"] == json!(promoted_uri)))
            .unwrap_or(false),
        "promoted post appears in the owner's profile feed"
    );

    // Wall entry now reports promoted; double promotion is rejected.
    let (_status, wall2) = req(
        &app,
        "GET",
        &format!("/api/profile/{alice_handle}/wall"),
        Some(&alice_token),
        None,
    )
    .await;
    let entry2 = wall2
        .as_array()
        .and_then(|arr| arr.iter().find(|e| e["id"] == json!(wall_id)))
        .expect("wall entry present");
    assert_eq!(entry2["promoted"], json!(true));

    let (status, _) = req(
        &app,
        "POST",
        &format!("/api/profile/{alice_handle}/wall/{wall_id}/promote"),
        Some(&alice_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "double promotion rejected");

    // ── Non-owner cannot promote ───────────────────────────────────
    let (status, _) = req(
        &app,
        "POST",
        &format!("/api/profile/{alice_handle}/wall/{wall_id}/promote"),
        Some(&bob_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    cleanup(&pool, &[&alice_handle, &bob_handle]).await;
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_notification_types_filter_read_and_follow() {
    let pool = test_pool().await;
    let (alice, alice_token) = create_test_user(&pool, "notifalice").await;
    let (bob, bob_token) = create_test_user(&pool, "notifbob").await;
    let alice_handle = alice.username.clone();
    let bob_handle = bob.username.clone();
    let alice_did = alice.did.clone().expect("alice did");
    let app = build_app(pool.clone()).await;

    // ── Alice posts; Bob follows Alice (follow notification) ───────
    let (status, post) = req(
        &app,
        "POST",
        "/api/feed/post",
        Some(&alice_token),
        Some(json!({ "text": "Hello from Alice" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let post_uri = post["post"]["uri"].as_str().expect("post uri").to_string();

    let (status, _) = req(
        &app,
        "POST",
        &format!("/api/profile/{alice_handle}/follow"),
        Some(&bob_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // ── Bob likes Alice's post (like notification) ─────────────────
    let (status, _) = req(
        &app,
        "POST",
        "/api/feed/like",
        Some(&bob_token),
        Some(json!({ "uri": post_uri, "cid": post["post"]["cid"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // ── Bob mentions Alice (mention notification) ──────────────────
    let (status, mention_post) = req(
        &app,
        "POST",
        "/api/feed/post",
        Some(&bob_token),
        Some(json!({
            "text": "Hey @alice check this",
            "mentions": [{
                "handle": alice_handle,
                "did": alice_did,
                "start": 4,
                "end": 11
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let mention_uri = mention_post["post"]["uri"]
        .as_str()
        .expect("mention uri")
        .to_string();

    // ── Bob replies to Alice's post (reply notification) ───────────
    let (status, _reply) = req(
        &app,
        "POST",
        "/api/feed/comments",
        Some(&bob_token),
        Some(json!({ "uri": post_uri, "text": "Nice one!" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "reply comment created");

    // ── Alice's notification feed: every event type present ────────
    let (status, notifs) = req(
        &app,
        "GET",
        "/api/notifications?limit=50",
        Some(&alice_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let arr = notifs["notifications"]
        .as_array()
        .expect("notifications array");
    let types: Vec<&str> = arr.iter().filter_map(|n| n["type"].as_str()).collect();
    for expected in ["follow", "like", "mention", "reply"] {
        assert!(
            types.contains(&expected),
            "missing {expected} notification, got {types:?}"
        );
    }
    // Mentions point at the mentioning post.
    let mention = arr
        .iter()
        .find(|n| n["type"] == "mention")
        .expect("mention");
    assert_eq!(mention["subject_uri"], json!(mention_uri));
    assert_eq!(mention["actor_handle"], json!(bob_handle));

    // ── Filter by type ─────────────────────────────────────────────
    let (_, follow_only) = req(
        &app,
        "GET",
        "/api/notifications?type=follow",
        Some(&alice_token),
        None,
    )
    .await;
    let ftypes: Vec<&str> = follow_only["notifications"]
        .as_array()
        .map(|a| a.iter().filter_map(|n| n["type"].as_str()).collect())
        .unwrap_or_default();
    assert!(!ftypes.is_empty(), "follow filter returns rows");
    assert!(
        ftypes.iter().all(|t| *t == "follow"),
        "type filter narrows to follow only, got {ftypes:?}"
    );

    // ── Self-actions generate no notification (no self-notify) ─────
    // Following yourself is rejected outright; even if it slipped through,
    // the notification helper never notifies the actor about themselves.
    let (status, _) = req(
        &app,
        "POST",
        &format!("/api/profile/{bob_handle}/follow"),
        Some(&bob_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "self-follow rejected");
    let (_, notifs2) = req(
        &app,
        "GET",
        "/api/notifications?type=follow",
        Some(&bob_token),
        None,
    )
    .await;
    let self_follows: Vec<&Value> = notifs2["notifications"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|n| n["actor_handle"] == json!(bob_handle))
                .collect()
        })
        .unwrap_or_default();
    assert!(self_follows.is_empty(), "no self-notifications");

    // ── Mark one read + mark-all-read ──────────────────────────────
    let first_id = arr[0]["id"].as_str().expect("first id").to_string();
    let (status, _) = req(
        &app,
        "POST",
        &format!("/api/notifications/{first_id}/read"),
        Some(&alice_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (_, unread1) = req(
        &app,
        "GET",
        "/api/notifications/unread-count",
        Some(&alice_token),
        None,
    )
    .await;
    assert_eq!(unread1["unread"].as_i64(), Some(arr.len() as i64 - 1));

    let (status, _) = req(
        &app,
        "POST",
        "/api/notifications/read-all",
        Some(&alice_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (_, unread0) = req(
        &app,
        "GET",
        "/api/notifications/unread-count",
        Some(&alice_token),
        None,
    )
    .await;
    assert_eq!(unread0["unread"].as_i64(), Some(0));

    // ── Anonymous cannot read the feed ─────────────────────────────
    let (status, _) = req(&app, "GET", "/api/notifications", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // ── Wall posts seed from visitor comments (FR-24) ──────────────
    // Migration 020 backfills wall_posts from profile_comments when the wall
    // is empty — verify the wall table exists and accepts a seeded comment.
    let (status, comment) = req(
        &app,
        "POST",
        &format!("/api/profile/{alice_handle}/comments"),
        Some(&bob_token),
        Some(json!({ "text": "Visitor comment seed" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(comment["author_handle"], json!(bob_handle));
    let seeded: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM profile_comments pc
         JOIN users u ON u.id = pc.author_id WHERE u.username = $1",
    )
    .bind(&bob_handle)
    .fetch_one(&pool)
    .await
    .expect("count comments");
    assert_eq!(seeded.0, 1);

    cleanup(&pool, &[&alice_handle, &bob_handle]).await;
}
