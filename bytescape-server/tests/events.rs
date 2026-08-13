//! Integration tests for BYTES-62 — Events: discover, create, RSVP (FR-17).
//!
//! End-to-end through the real HTTP API:
//!   * create an event → visible in the upcoming listing (read-after-write)
//!     and on the detail endpoint;
//!   * discovery filters: search (title/description), location
//!     (name/address), sort modes (upcoming/past/all) + cursor pagination;
//!   * RSVP going/interested/not_going updates counts and the viewer's
//!     status; a second RSVP replaces the status (UNIQUE upsert);
//!   * clear RSVP removes the viewer's status;
//!   * comments + emoji reactions on an event URI work through the shared
//!     feed endpoints (subject check accepts event URIs);
//!   * the event author receives an `event_rsvp` notification.
//!
//! Requires a running Postgres on localhost:5432 (database: bytescape).
//! Run with:
//!   `cargo test --test events -- --ignored --test-threads=1`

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
    let raw = String::from_utf8_lossy(&bytes).to_string();
    let parsed = serde_json::from_str(&raw).unwrap_or_else(|_| Value::String(raw));
    (status, parsed)
}

/// Encode an AT URI for use in a path segment (the frontend does the same).
fn enc(uri: &str) -> String {
    uri.replace('%', "%25").replace('/', "%2F").replace(':', "%3A")
}

/// Percent-encode a value for a query string (spaces, punctuation, …).
fn qenc(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Create an event via POST /api/events; returns the response JSON.
async fn create_event(app: &axum::Router, token: &str, title: &str, start_time: &str) -> Value {
    let (status, body) = req(
        app,
        "POST",
        "/api/events",
        Some(token),
        Some(json!({
            "title": title,
            "description": "Test description",
            "start_time": start_time,
            "end_time": null,
            "location": { "name": "Bytescape HQ", "address": "1 Terminal St", "lat": 12.34, "lng": 56.78 },
            "image_url": null,
        })),
    )
    .await;
    if status != StatusCode::OK {
        eprintln!("CREATE EVENT FAILED: status={status} body={body}");
    }
    assert_eq!(status, StatusCode::OK, "create event: {body}");
    body
}

/// An RFC3339 timestamp `hours` from now.
fn in_hours(hours: i64) -> String {
    (chrono::Utc::now() + chrono::Duration::hours(hours))
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

// ── CRUD + discovery ────────────────────────────────────────────────

#[tokio::test]
#[ignore]
async fn create_event_and_list_upcoming() {
    let pool = test_pool().await;
    let app = build_app(pool.clone()).await;
    let (author, token) = create_test_user(&pool, "evcreate").await;

    let title = format!("Launch Party {}", chrono::Utc::now().timestamp_millis());
    let created = create_event(&app, &token, &title, &in_hours(24)).await;
    let uri = created["uri"].as_str().expect("event uri").to_string();
    assert!(uri.starts_with("at://"), "uri is an AT URI: {uri}");

    // Upcoming listing includes the new event (read-after-write). Searched
    // by unique title: the shared dev DB accumulates many upcoming events,
    // so the new one can fall past the first listing page.
    let (status, list) = req(
        &app,
        "GET",
        &format!("/api/events?sort=upcoming&search={}", qenc(&title)),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let events = list["events"].as_array().expect("events array");
    let found = events.iter().find(|e| e["uri"] == json!(uri));
    assert!(found.is_some(), "new event present in upcoming listing: {list}");
    let ev = found.unwrap();
    assert_eq!(ev["title"], json!(title));
    assert_eq!(ev["author_did"], json!(author.did.as_deref().unwrap_or("")));
    assert_eq!(ev["location"]["name"], json!("Bytescape HQ"));
    assert_eq!(ev["going_count"], json!(0));
    assert_eq!(ev["viewer_rsvp"], Value::Null);

    // Detail endpoint returns the same event.
    let (status, detail) = req(&app, "GET", &format!("/api/events/{}", enc(&uri)), Some(&token), None).await;
    assert_eq!(status, StatusCode::OK, "detail: {detail}");
    assert_eq!(detail["uri"], json!(uri));
    assert_eq!(detail["title"], json!(title));
}

#[tokio::test]
#[ignore]
async fn discovery_filters_search_location_sort() {
    let pool = test_pool().await;
    let app = build_app(pool.clone()).await;
    let (_, token) = create_test_user(&pool, "evfilter").await;

    let stamp = chrono::Utc::now().timestamp_millis();
    // Search narrows by title/description (unique full-title term).
    let unicorn_title = format!("Unicorn Meetup {stamp}");
    create_event(&app, &token, &unicorn_title, &in_hours(48)).await;
    let past = format!("Zombie Walk {stamp}");
    create_event(&app, &token, &past, &in_hours(-48)).await;

    // Search narrows by title/description.
    let (_, list) = req(&app, "GET", &format!("/api/events?search=Unicorn%20Meetup%20{stamp}"), Some(&token), None).await;
    let events = list["events"].as_array().expect("events array");
    assert_eq!(events.len(), 1, "search finds only the matching event: {list}");
    assert_eq!(events[0]["title"].as_str().unwrap(), unicorn_title);

    // Location filter matches location.name.
    let (_, list) = req(&app, "GET", "/api/events?location=Bytescape%20HQ", Some(&token), None).await;
    let events = list["events"].as_array().expect("events array");
    assert!(!events.is_empty(), "location filter finds events at Bytescape HQ");

    // Past sort returns only the past event.
    let (_, list) = req(&app, "GET", "/api/events?sort=past", Some(&token), None).await;
    let events = list["events"].as_array().expect("events array");
    let titles: Vec<&str> = events.iter().filter_map(|e| e["title"].as_str()).collect();
    assert!(
        titles.iter().any(|t| *t == past),
        "past listing includes the past event: {titles:?}"
    );
    assert!(
        !titles.iter().any(|t| t.contains("Unicorn")),
        "past listing excludes the upcoming event: {titles:?}"
    );

    // All sort returns everything.
    let (_, list) = req(&app, "GET", "/api/events?sort=all", Some(&token), None).await;
    let events = list["events"].as_array().expect("events array");
    assert!(events.len() >= 2, "all listing includes both: {list}");

    // Cursor pagination: limit 1 returns a cursor and pages forward.
    let (_, page1) = req(&app, "GET", "/api/events?sort=all&limit=1", Some(&token), None).await;
    let cursor = page1["cursor"].as_str().expect("cursor present").to_string();
    let (_, page2) = req(&app, "GET", &format!("/api/events?sort=all&limit=1&cursor={cursor}"), Some(&token), None).await;
    let p1 = page1["events"].as_array().unwrap();
    let p2 = page2["events"].as_array().unwrap();
    assert_eq!(p1.len(), 1);
    assert_eq!(p2.len(), 1);
    assert_ne!(p1[0]["uri"], p2[0]["uri"], "pages advance");
}

// ── RSVP ────────────────────────────────────────────────────────────

#[tokio::test]
#[ignore]
async fn rsvp_going_maybe_not_and_clear() {
    let pool = test_pool().await;
    let app = build_app(pool.clone()).await;
    let (author, author_token) = create_test_user(&pool, "evrsvpa").await;
    let (_, rsvper_token) = create_test_user(&pool, "evrsvpb").await;

    let created = create_event(&app, &author_token, &format!("RSVP Test {}", chrono::Utc::now().timestamp_millis()), &in_hours(24)).await;
    let uri = created["uri"].as_str().unwrap().to_string();
    let path = format!("/api/events/{}/rsvp", enc(&uri));

    // going
    let (status, body) = req(&app, "POST", &path, Some(&rsvper_token), Some(json!({"status": "going"}))).await;
    assert_eq!(status, StatusCode::OK, "rsvp going: {body}");
    assert_eq!(body["viewer_rsvp"], json!("going"));
    assert_eq!(body["going_count"], json!(1));

    // switch to interested (UNIQUE upsert — no duplicate row)
    let (status, body) = req(&app, "POST", &path, Some(&rsvper_token), Some(json!({"status": "interested"}))).await;
    assert_eq!(status, StatusCode::OK, "rsvp interested: {body}");
    assert_eq!(body["viewer_rsvp"], json!("interested"));
    assert_eq!(body["interested_count"], json!(1));
    assert_eq!(body["going_count"], json!(0));

    // not_going
    let (status, body) = req(&app, "POST", &path, Some(&rsvper_token), Some(json!({"status": "not_going"}))).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["viewer_rsvp"], json!("not_going"));

    // viewer status surfaces on the listing + detail
    let (_, list) = req(
        &app,
        "GET",
        &format!("/api/events?sort=upcoming&search={}", qenc(created["title"].as_str().unwrap())),
        Some(&rsvper_token),
        None,
    )
    .await;
    let ev = list["events"].as_array().unwrap().iter().find(|e| e["uri"] == json!(uri)).expect("event listed");
    assert_eq!(ev["viewer_rsvp"], json!("not_going"));
    assert_eq!(ev["not_going_count"], json!(1));

    // invalid status rejected
    let (status, _) = req(&app, "POST", &path, Some(&rsvper_token), Some(json!({"status": "definitely"}))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // clear RSVP
    let (status, body) = req(&app, "DELETE", &path, Some(&rsvper_token), None).await;
    assert_eq!(status, StatusCode::OK, "clear rsvp: {body}");
    assert_eq!(body["viewer_rsvp"], Value::Null);
    assert_eq!(body["not_going_count"], json!(0));

    // RSVP on a missing event → 404
    let (status, _) = req(
        &app,
        "POST",
        &format!("/api/events/{}/rsvp", enc("at://did:plc:nope/community.lexicon.calendar.event/abc")),
        Some(&rsvper_token),
        Some(json!({"status": "going"})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // RSVP notifies the event author (FR-25 / OQ-7: event_rsvp).
    let author_did = author.did.as_deref().unwrap();
    let (_, notifs) = req(&app, "GET", "/api/notifications", Some(&author_token), None).await;
    let items = notifs["notifications"].as_array().expect("notifications array");
    assert!(
        items.iter().any(|n| n["type"] == json!("event_rsvp") && n["subject_uri"] == json!(uri)),
        "event author receives event_rsvp notification: {notifs}"
    );
    let _ = author_did;
}

// ── Comments + reactions on events ──────────────────────────────────

#[tokio::test]
#[ignore]
async fn comments_and_reactions_on_events() {
    let pool = test_pool().await;
    let app = build_app(pool.clone()).await;
    let (_, author_token) = create_test_user(&pool, "evcmta").await;
    let (_, other_token) = create_test_user(&pool, "evcmtb").await;

    let created = create_event(&app, &author_token, &format!("Comment Fest {}", chrono::Utc::now().timestamp_millis()), &in_hours(24)).await;
    let uri = created["uri"].as_str().unwrap().to_string();
    let cid = created["cid"].as_str().unwrap().to_string();

    // Comment on the event via the shared feed comments endpoint.
    let (status, comment) = req(
        &app,
        "POST",
        "/api/feed/comments",
        Some(&other_token),
        Some(json!({ "uri": uri, "text": "Can't wait for this event!", "parent_id": null })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "event comment: {comment}");
    assert_eq!(comment["post_uri"], json!(uri));

    // Comments list returns it.
    let (status, comments) = req(&app, "GET", &format!("/api/feed/comments?uri={}", enc(&uri)), Some(&other_token), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(comments.as_array().unwrap().len(), 1);
    assert_eq!(comments[0]["text"], json!("Can't wait for this event!"));

    // Emoji reaction (non-❤️) works on the event subject.
    let (status, react) = req(
        &app,
        "POST",
        "/api/feed/react",
        Some(&other_token),
        Some(json!({ "uri": uri, "cid": cid, "emoji": "🔥" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "event reaction: {react}");
    assert_eq!(react["viewer_emoji"], json!("🔥"));

    // ❤️ like works on the event subject (like_count fallback path).
    let (status, like) = req(
        &app,
        "POST",
        "/api/feed/like",
        Some(&other_token),
        Some(json!({ "uri": uri, "cid": cid })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "event like: {like}");
    assert!(like["reactions"]["counts"]["❤️"].as_i64().unwrap_or(0) >= 1, "like count present: {like}");
}
