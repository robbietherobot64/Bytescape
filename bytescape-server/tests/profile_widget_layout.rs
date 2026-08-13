//! Integration tests for BYTES-53 — widget grid engine + layout persistence.
//!
//! Covers the acceptance criteria end to end through the real HTTP API:
//!   * drag/resize/place persists — `widget_layout` saved via
//!     `PUT /api/profile/me` round-trips byte-for-byte (exact x/y/w/h, same
//!     array order: no server-side compaction, no reordering).
//!   * public profile renders — `GET /api/profile/{handle}` serves the saved
//!     layout to an **unauthenticated** viewer (FR-9).
//!   * saves require a session (anonymous visitors can't edit).
//!
//! Requires a running Postgres on localhost:5432 (database: bytescape).
//! Run with:
//!   `cargo test --test profile_widget_layout -- --ignored --test-threads=1`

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

/// Create an active native user. Returns (user, raw access token).
async fn create_test_user(pool: &db::DbPool, prefix: &str) -> (UserRow, String) {
    let stamp = chrono::Utc::now().timestamp_millis() % 1_000_000;
    let username = format!("{prefix}{stamp}");
    let email = format!("{username}@test.bytescape.local");
    let password_hash =
        bytescape_server::auth::password::hash_password("correct-horse-battery-staple")
            .expect("hash");
    let user = UserRow::create(pool, &username, Some(&email), Some(&password_hash), "bytescape")
        .await
        .expect("create user");
    UserRow::update_status(pool, user.id, "active").await.expect("activate");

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

/// A deliberately non-compacted, non-sorted layout: wide/narrow widgets at
/// scattered coordinates with a gap, so any server-side compaction/reorder
/// would change the value.
fn sample_layout() -> Value {
    json!([
        { "i": "nav", "x": 0, "y": 0, "w": 5, "h": 12, "type": "navigation" },
        { "i": "header", "x": 5, "y": 0, "w": 10, "h": 15, "type": "profile_header" },
        { "i": "interests", "x": 15, "y": 4, "w": 5, "h": 10, "type": "interests" },
        { "i": "music", "x": 2, "y": 40, "w": 4, "h": 8, "type": "music_player", "data": { "tracks": [] } }
    ])
}

/// A second arrangement: widgets moved/resized, leaving the previous
/// positions untouched (persistence must return exactly this).
fn moved_layout() -> Value {
    json!([
        { "i": "nav", "x": 0, "y": 0, "w": 5, "h": 12, "type": "navigation" },
        { "i": "header", "x": 5, "y": 0, "w": 10, "h": 15, "type": "profile_header" },
        { "i": "interests", "x": 12, "y": 22, "w": 6, "h": 11, "type": "interests" },
        { "i": "music", "x": 9, "y": 6, "w": 3, "h": 6, "type": "music_player", "data": { "tracks": [] } }
    ])
}

async fn put_layout(app: &axum::Router, token: &str, layout: Value) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/profile/me")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::from(json!({ "widget_layout": layout }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn get_public_profile(app: &axum::Router, username: &str) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method("GET")
                .uri(format!("/api/profile/{username}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn body_json(resp: axum::response::Response) -> (StatusCode, Value) {
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .expect("read body");
    let value: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

// ==========================================================================
// 1. Save → public read round trip: layout persists exactly as placed
// ==========================================================================

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_widget_layout_round_trip_public_view() {
    let pool = test_pool().await;
    let (user, token) = create_test_user(&pool, "wlayout_").await;
    let app = build_app(pool).await;

    let layout = sample_layout();

    // Owner saves the layout (drag/resize/place → Save).
    let resp = put_layout(&app, &token, layout.clone()).await;
    let (status, body) = body_json(resp).await;
    assert_eq!(status, StatusCode::OK, "save failed: {body}");
    assert_eq!(
        body["widget_layout"], layout,
        "saved layout must be returned exactly (no compaction/reorder)"
    );
    assert_eq!(body["is_own"], Value::Bool(true), "owner sees is_own=true");
    // custom_profile_fields is the array contract the frontend renders
    // (ProfileHeader/AboutWidget call .find on it); object-map legacy rows
    // are normalized, never returned as objects.
    assert_eq!(
        body["custom_profile_fields"].as_array().map(|a| a.len()),
        Some(0),
        "custom_profile_fields must be an array"
    );

    // Anonymous visitor fetches the public profile — FR-9 unauthenticated view.
    let resp = get_public_profile(&app, &user.username).await;
    let (status, body) = body_json(resp).await;
    assert_eq!(status, StatusCode::OK, "public profile failed: {body}");
    assert_eq!(
        body["widget_layout"], layout,
        "public profile must render the exact placed layout"
    );
    assert_eq!(body["is_own"], Value::Bool(false), "anonymous is not the owner");
    assert_eq!(body["is_following"], Value::Bool(false));
    assert_eq!(body["status"], Value::String("active".into()));
}

// ==========================================================================
// 2. Move/resize after save: the new arrangement wins, old one is gone
// ==========================================================================

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_layout_update_replaces_previous_positions() {
    let pool = test_pool().await;
    let (user, token) = create_test_user(&pool, "wlayout_").await;
    let app = build_app(pool).await;

    put_layout(&app, &token, sample_layout()).await;
    let moved = moved_layout();
    let resp = put_layout(&app, &token, moved.clone()).await;
    let (status, body) = body_json(resp).await;
    assert_eq!(status, StatusCode::OK, "second save failed: {body}");
    assert_eq!(body["widget_layout"], moved);

    // Public view reflects the latest drag/resize positions exactly.
    let resp = get_public_profile(&app, &user.username).await;
    let (_, body) = body_json(resp).await;
    assert_eq!(
        body["widget_layout"], moved,
        "public profile must show the latest placed positions"
    );
}

// ==========================================================================
// 4. custom_profile_fields round-trips as an array (frontend contract)
// ==========================================================================

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_custom_profile_fields_array_contract() {
    let pool = test_pool().await;
    let (user, token) = create_test_user(&pool, "cpflds_").await;
    let app = build_app(pool).await;

    // Save identity-level fields plus a custom section array (ProfileEditForm /
    // sections modal shape: [{key,label,value,...}]).
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/profile/me")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::from(
                    json!({
                        "relationship": "single",
                        "occupation": "Builder",
                        "custom_profile_fields": [
                            { "key": "home_base", "label": "Home Base", "value": "Earth" }
                        ]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, body) = body_json(resp).await;
    assert_eq!(status, StatusCode::OK, "save failed: {body}");

    let fields = body["custom_profile_fields"].as_array().expect("must be an array");
    let keys: Vec<&str> = fields
        .iter()
        .filter_map(|f| f.get("key").and_then(|k| k.as_str()))
        .collect();
    assert!(keys.contains(&"relationship"), "relationship merged into array: {keys:?}");
    assert!(keys.contains(&"occupation"), "occupation merged into array: {keys:?}");
    assert!(keys.contains(&"home_base"), "custom section kept: {keys:?}");

    // Update only one field — the others must survive the merge.
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/profile/me")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, format!("Bearer {token}"))
                .body(Body::from(
                    json!({ "custom_profile_fields": [
                        { "key": "home_base", "label": "Home Base", "value": "Mars" }
                    ] })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, body) = body_json(resp).await;
    assert_eq!(status, StatusCode::OK, "second save failed: {body}");
    let fields = body["custom_profile_fields"].as_array().expect("must be an array");
    let home = fields
        .iter()
        .find(|f| f.get("key").and_then(|k| k.as_str()) == Some("home_base"))
        .expect("home_base present");
    assert_eq!(home["value"], "Mars");
    assert!(
        fields.iter().any(|f| f.get("key").and_then(|k| k.as_str()) == Some("occupation")),
        "occupation must survive partial update"
    );
    // Same for the anonymous public read.
    let resp = get_public_profile(&app, &user.username).await;
    let (status, body) = body_json(resp).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        body["custom_profile_fields"].is_array(),
        "public profile must serve the array contract"
    );
}

// ==========================================================================
// 5. Layout saves require a session; anonymous PUT is rejected
// ==========================================================================

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_layout_save_requires_auth() {
    let pool = test_pool().await;
    let app = build_app(pool).await;

    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/profile/me")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "widget_layout": sample_layout() }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        StatusCode::UNAUTHORIZED,
        "anonymous layout save must be rejected"
    );
}
