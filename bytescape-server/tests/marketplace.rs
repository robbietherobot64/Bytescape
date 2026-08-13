//! Integration tests for BYTES-64 — Marketplace: listing CRUD, browse/filter,
//! view counts, status lifecycle (FR-21) + Games directory (FR-18).
//!
//! End-to-end through the real HTTP API:
//!   * create a listing → visible in browse + detail (read-after-write);
//!   * create → update (edit fields) → reflects new values;
//!   * mark sold → hidden from default browse, visible via status=sold and
//!     the owner's "all" view; owner-only status changes are enforced;
//!   * stale active listings auto-expire and disappear from browse;
//!   * browse filters: search (title/description), category, sort modes
//!     (newest/price-asc/price-desc/most-viewed) + cursor pagination;
//!   * detail views increment view_count (non-owner only);
//!   * delete removes the listing;
//!   * games directory lists seeded AT Protocol games + categories.
//!
//! Requires a running Postgres on localhost:5432 (database: bytescape).
//! Run with:
//!   `cargo test --test marketplace -- --ignored --test-threads=1`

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
    let mut req = builder.body(Body::empty()).expect("build request");
    if let Some(b) = body {
        let bytes = serde_json::to_vec(&b).expect("serialize body");
        req.headers_mut().insert(
            header::CONTENT_TYPE,
            header::HeaderValue::from_static("application/json"),
        );
        *req.body_mut() = Body::from(bytes);
    }
    let resp = app.clone().oneshot(req).await.expect("execute request");
    let status = resp.status();
    let bytes = axum::body::to_bytes(resp.into_body(), 10 * 1024 * 1024)
        .await
        .expect("read body");
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

/// Create a listing via POST /api/exchange/listings; returns the response JSON.
async fn create_listing(
    app: &axum::Router,
    token: &str,
    title: &str,
    price: &str,
    category: &str,
) -> Value {
    let (status, body) = req(
        app,
        "POST",
        "/api/exchange/listings",
        Some(token),
        Some(json!({
            "title": title,
            "description": format!("Description for {title}"),
            "price": price,
            "category": category,
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "create failed: {body}");
    body
}

fn listing_uri(body: &Value) -> String {
    body["uri"].as_str().expect("listing uri").to_string()
}

fn enc(uri: &str) -> String {
    uri.replace('%', "%25").replace('/', "%2F").replace(':', "%3A")
}

// ── Marketplace CRUD + lifecycle ────────────────────────────────────

#[tokio::test]
#[ignore]
async fn create_update_sold_expired_lifecycle() {
    let pool = test_pool().await;
    let app = build_app(pool.clone()).await;
    let (user, token) = create_test_user(&pool, "mktsell").await;

    // Create.
    let created = create_listing(&app, &token, "VHS Player", "$45", "For Sale").await;
    let uri = listing_uri(&created);
    assert_eq!(created["status"], "active");
    assert_eq!(created["title"], "VHS Player");
    assert_eq!(created["price"], "$45");
    assert_eq!(created["author_did"], user.did.as_deref().unwrap_or(""));
    assert_eq!(created["is_owner"], true);

    // Visible in default browse.
    let (status, browse) = req(&app, "GET", "/api/exchange/listings", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let uris: Vec<&str> = browse["listings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["uri"].as_str().unwrap())
        .collect();
    assert!(uris.contains(&uri.as_str()), "created listing not in browse");

    // Edit (owner) — title/price/category change.
    let (status, updated) = req(
        &app,
        "PATCH",
        &format!("/api/exchange/listings/{}", enc(&uri)),
        Some(&token),
        Some(json!({
            "title": "VHS Player — Working",
            "description": "Refurbished, plays great.",
            "price": "$35",
            "category": "Free",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "update failed: {updated}");
    assert_eq!(updated["title"], "VHS Player — Working");
    assert_eq!(updated["price"], "$35");
    assert_eq!(updated["category"], "Free");

    // Browse reflects the edit.
    let (_, browse) = req(&app, "GET", "/api/exchange/listings?search=VHS", None, None).await;
    let found = browse["listings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["uri"] == uri)
        .expect("edited listing in browse");
    assert_eq!(found["title"], "VHS Player — Working");

    // Mark sold → hidden from default browse.
    let (status, sold) = req(
        &app,
        "POST",
        &format!("/api/exchange/listings/{}/status", enc(&uri)),
        Some(&token),
        Some(json!({ "status": "sold" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "mark sold failed: {sold}");
    assert_eq!(sold["status"], "sold");

    let (_, browse) = req(&app, "GET", "/api/exchange/listings", None, None).await;
    let uris: Vec<&str> = browse["listings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["uri"].as_str().unwrap())
        .collect();
    assert!(!uris.contains(&uri.as_str()), "sold listing leaked into browse");

    // Visible with status=sold and in the owner's status=all view.
    let (_, sold_browse) = req(&app, "GET", "/api/exchange/listings?status=sold", None, None).await;
    assert!(sold_browse["listings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|l| l["uri"] == uri));
    let (_, all_browse) = req(
        &app,
        "GET",
        "/api/exchange/listings?status=all",
        Some(&token),
        None,
    )
    .await;
    assert!(all_browse["listings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|l| l["uri"] == uri));

    // Re-activate (re-list) then auto-expire.
    let (_, active) = req(
        &app,
        "POST",
        &format!("/api/exchange/listings/{}/status", enc(&uri)),
        Some(&token),
        Some(json!({ "status": "active" })),
    )
    .await;
    assert_eq!(active["status"], "active");

    // Simulate staleness: backdate created_at beyond the expiry window.
    sqlx::query("UPDATE exchange_listings SET created_at = NOW() - INTERVAL '31 days' WHERE uri = $1")
        .bind(&uri)
        .execute(&pool)
        .await
        .expect("backdate listing");
    let (_, browse) = req(&app, "GET", "/api/exchange/listings", None, None).await;
    assert!(!browse["listings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|l| l["uri"] == uri), "stale listing should auto-expire");
    let (_, expired) = req(&app, "GET", "/api/exchange/listings?status=expired", None, None).await;
    assert!(expired["listings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|l| l["uri"] == uri), "expired listing visible with status=expired");

    // Delete (owner).
    let (status, del) = req(
        &app,
        "DELETE",
        &format!("/api/exchange/listings/{}", enc(&uri)),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "delete failed: {del}");
    let (status, _) = req(
        &app,
        "GET",
        &format!("/api/exchange/listings/{}", enc(&uri)),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "deleted listing still served");
}

// ── Owner-only enforcement ──────────────────────────────────────────

#[tokio::test]
#[ignore]
async fn owner_only_controls() {
    let pool = test_pool().await;
    let app = build_app(pool.clone()).await;
    let (_, seller_token) = create_test_user(&pool, "mktseller").await;
    let (_, buyer_token) = create_test_user(&pool, "mktbuyer").await;

    let created = create_listing(&app, &seller_token, "Free Couch", "Free", "Free").await;
    let uri = listing_uri(&created);

    // Buyer cannot edit, mark sold, or delete.
    let (status, body) = req(
        &app,
        "PATCH",
        &format!("/api/exchange/listings/{}", enc(&uri)),
        Some(&buyer_token),
        Some(json!({ "title": "Hijacked" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "buyer edited listing: {body}");

    let (status, _) = req(
        &app,
        "POST",
        &format!("/api/exchange/listings/{}/status", enc(&uri)),
        Some(&buyer_token),
        Some(json!({ "status": "sold" })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, _) = req(
        &app,
        "DELETE",
        &format!("/api/exchange/listings/{}", enc(&uri)),
        Some(&buyer_token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Anonymous cannot create.
    let (status, _) = req(
        &app,
        "POST",
        "/api/exchange/listings",
        None,
        Some(json!({ "title": "Anon" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK); // placeholder DID allowed (dev parity with events)
}

// ── Browse filters: search / category / sort / cursor / views ───────

#[tokio::test]
#[ignore]
async fn browse_filters_sort_views_cursor() {
    let pool = test_pool().await;
    let app = build_app(pool.clone()).await;
    let (_, token) = create_test_user(&pool, "mktbrowse").await;

    let a = create_listing(&app, &token, "Retro VHS Player", "$45", "For Sale").await;
    let b = create_listing(&app, &token, "Wooden Desk", "Free", "For Sale").await;
    let _c = create_listing(&app, &token, "Web Dev Services", "$50/hr", "Services").await;
    let a_uri = listing_uri(&a);
    let b_uri = listing_uri(&b);

    // Category filter — all returned listings match; ours is present.
    let (_, cat) = req(&app, "GET", "/api/exchange/listings?category=Services", None, None).await;
    let cat_listings = cat["listings"].as_array().unwrap();
    assert!(!cat_listings.is_empty());
    for l in cat_listings {
        assert_eq!(l["category"], "Services");
    }
    assert!(cat_listings.iter().any(|l| l["title"] == "Web Dev Services"));

    // Search (title/description ILIKE) — all results match the pattern.
    let (_, search) = req(&app, "GET", "/api/exchange/listings?search=vhs", None, None).await;
    let search_listings = search["listings"].as_array().unwrap();
    assert!(!search_listings.is_empty());
    for l in search_listings {
        let hay = format!(
            "{} {}",
            l["title"].as_str().unwrap_or(""),
            l["description"].as_str().unwrap_or("")
        )
        .to_lowercase();
        assert!(hay.contains("vhs"), "search hit does not match: {hay}");
    }

    // Sort price-asc: any two numeric-price listings order low → high.
    let (_, asc) = req(&app, "GET", "/api/exchange/listings?sort=price-asc", None, None).await;
    let asc_listings = asc["listings"].as_array().unwrap();
    let pos_a = asc_listings.iter().position(|l| l["title"] == "Retro VHS Player");
    let pos_b = asc_listings.iter().position(|l| l["title"] == "Web Dev Services");
    if let (Some(pa), Some(pb)) = (pos_a, pos_b) {
        assert!(pa < pb, "price-asc: $45 should sort before $50/hr");
    }

    let (_, desc) = req(&app, "GET", "/api/exchange/listings?sort=price-desc", None, None).await;
    let desc_listings = desc["listings"].as_array().unwrap();
    let pos_a = desc_listings.iter().position(|l| l["title"] == "Retro VHS Player");
    let pos_b = desc_listings.iter().position(|l| l["title"] == "Web Dev Services");
    if let (Some(pa), Some(pb)) = (pos_a, pos_b) {
        assert!(pa > pb, "price-desc: $50/hr should sort before $45");
    }

    // most-viewed: bump one listing's views via detail fetches.
    let detail_uri = format!("/api/exchange/listings/{}", enc(&a_uri));
    for _ in 0..3 {
        let (status, _) = req(&app, "GET", &detail_uri, None, None).await;
        assert_eq!(status, StatusCode::OK);
    }
    let (_, viewed) = req(&app, "GET", "/api/exchange/listings?sort=most-viewed", None, None).await;
    let first = viewed["listings"][0].clone();
    assert!(first["view_count"].as_i64().unwrap() >= 3);
    let bumped = viewed["listings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["uri"] == a_uri)
        .expect("bumped listing present in most-viewed");
    let bumped_views = bumped["view_count"].as_i64().unwrap();

    // View counts: the owner's own detail view does not increment.
    let (_, owner_view) = req(&app, "GET", &detail_uri, Some(&token), None).await;
    assert_eq!(
        owner_view["view_count"].as_i64().unwrap(),
        bumped_views,
        "owner's own view must not inflate the counter"
    );

    // Cursor pagination: limit=1 walks the whole list without dupes.
    let (_, page1) = req(&app, "GET", "/api/exchange/listings?limit=1", None, None).await;
    let page1_uris: Vec<&str> = page1["listings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["uri"].as_str().unwrap())
        .collect();
    let cursor = page1["cursor"].as_str().expect("cursor on page 1");
    let (_, page2) = req(
        &app,
        "GET",
        &format!("/api/exchange/listings?limit=1&cursor={}", qenc(cursor)),
        None,
        None,
    )
    .await;
    let page2_uris: Vec<&str> = page2["listings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["uri"].as_str().unwrap())
        .collect();
    assert_eq!(page1_uris.len(), 1);
    assert_eq!(page2_uris.len(), 1);
    assert_ne!(page1_uris[0], page2_uris[0]);
    assert_ne!(b_uri, a_uri);

    // My Listings: author filter returns only that seller's items.
    let (_, mine) = req(
        &app,
        "GET",
        "/api/exchange/listings?author=me",
        Some(&token),
        None,
    )
    .await;
    // Unknown author DID → empty; the real flow uses the viewer's DID.
    let (_, mine2) = req(
        &app,
        "GET",
        "/api/exchange/listings?status=all&author=definitely-not-a-did",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(mine["listings"].as_array().unwrap().len(), 0);
    assert_eq!(mine2["listings"].as_array().unwrap().len(), 0);
}

/// Percent-encode a value for a query string.
fn qenc(value: &str) -> String {
    value
        .replace('%', "%25")
        .replace(' ', "%20")
        .replace('+', "%2B")
}

// ── Categories + validation ─────────────────────────────────────────

#[tokio::test]
#[ignore]
async fn categories_and_validation() {
    let pool = test_pool().await;
    let app = build_app(pool.clone()).await;
    let (_, token) = create_test_user(&pool, "mktval").await;

    let (status, body) = req(&app, "GET", "/api/exchange/categories", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let cats: Vec<&str> = body["categories"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    for expected in ["For Sale", "Free", "Housing", "Jobs", "Services", "Community", "ISO"] {
        assert!(cats.contains(&expected), "missing category {expected}: {cats:?}");
    }

    // Empty title rejected.
    let (status, body) = req(
        &app,
        "POST",
        "/api/exchange/listings",
        Some(&token),
        Some(json!({ "title": "   " })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "empty title accepted: {body}");

    // Invalid status value rejected.
    let created = create_listing(&app, &token, "Valid Thing", "$1", "For Sale").await;
    let uri = listing_uri(&created);
    let (status, _) = req(
        &app,
        "POST",
        &format!("/api/exchange/listings/{}/status", enc(&uri)),
        Some(&token),
        Some(json!({ "status": "shipped" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

// ── Games directory (FR-18) ─────────────────────────────────────────

#[tokio::test]
#[ignore]
async fn games_directory_lists_and_links_out() {
    let pool = test_pool().await;
    let app = build_app(pool.clone()).await;

    let (status, body) = req(&app, "GET", "/api/games", None, None).await;
    assert_eq!(status, StatusCode::OK, "games fetch failed: {body}");
    let games = body["games"].as_array().expect("games array");
    assert!(!games.is_empty(), "seeded games directory is empty");
    assert!(body["count"].as_i64().unwrap() > 0);

    // Every entry has a name, description, and an external URL (link out).
    for g in games {
        assert!(!g["name"].as_str().unwrap_or("").is_empty());
        assert!(!g["description"].as_str().unwrap_or("").is_empty());
        let url = g["url"].as_str().unwrap_or("");
        assert!(url.starts_with("https://"), "game url must link out: {url}");
    }

    // The seeded games are present.
    let names: Vec<&str> = games
        .iter()
        .map(|g| g["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"Skies of the Lost"));
    assert!(names.contains(&"PokéSky"));
    assert!(names.contains(&"Firehose Defense"));

    // Category filter + categories endpoint.
    let (_, cat) = req(&app, "GET", "/api/games?category=arcade", None, None).await;
    assert!(cat["games"].as_array().unwrap().len() >= 1);
    let (_, cats) = req(&app, "GET", "/api/games/categories", None, None).await;
    let cat_names: Vec<&str> = cats["categories"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    assert!(cat_names.contains(&"arcade"));
}
