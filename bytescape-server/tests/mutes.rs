//! Integration tests for BYTES-61 — mute lists (FR-26).
//!
//! End-to-end through the real HTTP API:
//!   * muting hides the muted user's posts from the muter's feed;
//!   * muting suppresses notifications from the muted user (while other
//!     users' notifications still arrive);
//!   * unmute restores the muted user's posts to the feed;
//!   * GET/POST/DELETE /api/mutes manage the mute list;
//!   * self-mute and unauthenticated access are rejected.
//!
//! Requires a running Postgres on localhost:5432 (database: bytescape).
//! Run with:
//!   `cargo test --test mutes -- --ignored --test-threads=1`

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use bytescape_server::api;
use bytescape_server::auth::jwt::create_access_token;
use bytescape_server::db;
use bytescape_server::db::users::UserRow;
use bytescape_server::{config, AppState};
use serde_json::{json, Value};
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
        sqlx::query("DELETE FROM appview_posts WHERE author_did = $1 OR uri LIKE $2")
            .bind(&did)
            .bind(format!("%{did}%"))
            .execute(pool)
            .await
            .ok();
        sqlx::query("DELETE FROM muted_accounts WHERE user_did = $1 OR muted_did = $1")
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

/// Does Alice's feed contain the post with the given URI?
async fn feed_has_post(app: &axum::Router, token: &str, uri: &str) -> bool {
    let (status, feed) = req(app, "GET", "/api/feed?limit=100", Some(token), None).await;
    assert_eq!(status, StatusCode::OK);
    feed["posts"]
        .as_array()
        .expect("posts array")
        .iter()
        .any(|p| p["uri"].as_str() == Some(uri))
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_mute_hides_posts_suppresses_notifications_and_unmute_restores() {
    let pool = test_pool().await;
    let (alice, alice_token) = create_test_user(&pool, "mutealice").await;
    let (bob, bob_token) = create_test_user(&pool, "mutebob").await;
    let (carol, carol_token) = create_test_user(&pool, "mutecarol").await;
    let alice_handle = alice.username.clone();
    let bob_handle = bob.username.clone();
    let alice_did = alice.did.clone().expect("alice did");
    let bob_did = bob.did.clone().expect("bob did");
    let app = build_app(pool.clone()).await;

    // ── Bob posts; the post is visible in Alice's feed ─────────────
    let (status, bob_post) = req(
        &app,
        "POST",
        "/api/feed/post",
        Some(&bob_token),
        Some(json!({ "text": "Bob's post" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let bob_post_uri = bob_post["post"]["uri"]
        .as_str()
        .expect("post uri")
        .to_string();
    assert!(
        feed_has_post(&app, &alice_token, &bob_post_uri).await,
        "bob's post visible before mute"
    );

    // ── Unauthenticated list is rejected ───────────────────────────
    let (status, _) = req(&app, "GET", "/api/mutes", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // ── Self-mute is rejected ──────────────────────────────────────
    let (status, _) = req(
        &app,
        "POST",
        "/api/mutes",
        Some(&alice_token),
        Some(json!({ "did": alice_did })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "self-mute rejected");

    // ── Alice mutes Bob ────────────────────────────────────────────
    let (status, mute_resp) = req(
        &app,
        "POST",
        "/api/mutes",
        Some(&alice_token),
        Some(json!({ "did": bob_did })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(mute_resp["muted"], json!(true));
    assert_eq!(mute_resp["account"]["did"], json!(bob_did));
    assert_eq!(
        mute_resp["account"]["handle"],
        json!(bob_handle),
        "bytescape user resolves to their handle"
    );

    // ── Bob's posts vanish from Alice's feed ───────────────────────
    assert!(
        !feed_has_post(&app, &alice_token, &bob_post_uri).await,
        "bob's post hidden after mute"
    );

    // ── Mute list shows Bob ────────────────────────────────────────
    let (status, list) = req(&app, "GET", "/api/mutes", Some(&alice_token), None).await;
    assert_eq!(status, StatusCode::OK);
    let listed: Vec<&Value> = list["muted"]
        .as_array()
        .expect("muted array")
        .iter()
        .collect();
    assert!(
        listed.iter().any(|m| m["did"].as_str() == Some(&bob_did)),
        "mute list contains bob"
    );

    // ── Bob's notifications to Alice are suppressed ────────────────
    let (status, alice_post) = req(
        &app,
        "POST",
        "/api/feed/post",
        Some(&alice_token),
        Some(json!({ "text": "Alice's post" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let alice_post_uri = alice_post["post"]["uri"]
        .as_str()
        .expect("post uri")
        .to_string();

    let (status, _) = req(
        &app,
        "POST",
        "/api/feed/like",
        Some(&bob_token),
        Some(json!({ "uri": alice_post_uri, "cid": alice_post["post"]["cid"] })),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "bob can still like (mutes are one-directional)"
    );

    let (status, _) = req(
        &app,
        "POST",
        "/api/feed/like",
        Some(&carol_token),
        Some(json!({ "uri": alice_post_uri, "cid": alice_post["post"]["cid"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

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
    let bob_notified = arr
        .iter()
        .any(|n| n["type"].as_str() == Some("like") && n["actor_did"].as_str() == Some(&bob_did));
    let carol_notified = arr.iter().any(|n| {
        n["type"].as_str() == Some("like")
            && n["actor_did"].as_str() == Some(carol.did.as_deref().unwrap())
    });
    assert!(!bob_notified, "muted bob's like produces no notification");
    assert!(carol_notified, "unmuted carol's like still notifies");

    // ── Unmute: idempotent DELETE + feed restored ──────────────────
    let (status, _) = req(
        &app,
        "DELETE",
        &format!("/api/mutes/{bob_did}"),
        Some(&alice_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, list) = req(&app, "GET", "/api/mutes", Some(&alice_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        !list["muted"]
            .as_array()
            .expect("muted array")
            .iter()
            .any(|m| m["did"].as_str() == Some(&bob_did)),
        "mute list empty after unmute"
    );

    assert!(
        feed_has_post(&app, &alice_token, &bob_post_uri).await,
        "bob's post restored after unmute"
    );

    // ── Muting the same account twice is idempotent ────────────────
    let (status, _) = req(
        &app,
        "POST",
        "/api/mutes",
        Some(&alice_token),
        Some(json!({ "did": bob_did })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = req(
        &app,
        "POST",
        "/api/mutes",
        Some(&alice_token),
        Some(json!({ "did": bob_did })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "double mute is idempotent");
    let (status, list) = req(&app, "GET", "/api/mutes", Some(&alice_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        list["muted"].as_array().expect("muted array").len(),
        1,
        "no duplicate mute rows"
    );

    cleanup(&pool, &[&alice_handle, &bob_handle, &carol.username]).await;
}
