//! REPOST-001 parity suite — Phase C capability-parity testing.
//!
//! Exercises the `REPOST-001` case in `capabilities.toml` through the real
//! `POST /api/posts/repost` route (`posts/mod.rs:26` →
//! `repost::repost_handler` `posts/repost.rs:114`):
//!
//! * `at://` story target → quote-post reshare: `message = "Story reshared"`,
//!   a new local AT record + `appview_posts` row embedding the original, and
//!   the original's `repost_count` bumped — all under the user's **native**
//!   AT identity (`at_identity_for` → `pds_accounts.did`);
//! * `https://` feed target → `reshare_appview_original`:
//!   `message = "Reshared"`, a new local quote record + appview row, bumped
//!   original repost count;
//! * neither branch performs AP federation: **zero** `ap_activities` /
//!   `ap_delivery_queue` rows — v2 reshares have no Announce/Boost outbound
//!   seam (`posts/repost.rs` contains no AP dispatch; product gap, stated in
//!   `docs/CAPABILITIES.md`, not a parity assertion against a dispatch that
//!   exists).
//!
//! Fully offline: seeding uses direct row inserts (did:plc minting and PDS
//! network writes are never exercised), no `HTTPS_PROXY` mutation (races
//! FOLLOW's proxy flip under threaded `cargo test`).
//!
//! Convention reference: COMMENT suite head
//! (`capabilities_comment_tests.rs` lines 27-120) — panic harness (no
//! Option-None returns), oneshot routing, hand-rolled manifest line parser.

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use axum::Router;
use serde_json::json;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::ap::testutil::{connect_pool, enable_ap_flags, make_local_actor, unique};
use crate::auth;
use crate::AppState;

/// Machine-parseable capability manifest (crate-local so tests can embed it).
const MANIFEST: &str = include_str!("../../capabilities.toml");
/// Authoritative capability index (`DECISIONS.md:434`) — repo-root `docs/`.
const DOC: &str = include_str!("../../../docs/CAPABILITIES.md");
/// Closed-port PLC directory: actor minting is an irreversible write to the
/// PUBLIC directory and must never happen in tests (REACT exemplar
/// convention).
const CLOSED_PLC: &str = "http://127.0.0.1:9";

/// Panic harness — a missing DATABASE_URL / incomplete config is a broken
/// test environment, never a silent skip (Phase C directive: no Option-None
/// returns).
async fn repost_harness() -> (PgPool, AppState) {
    // AP bridge flags are process-global; set them here so this suite behaves
    // identically standalone and inside the full `capabilities_` run (the
    // bridge's after_write gates on `ap_actors_enabled()`).
    enable_ap_flags();
    let Some(pool) = connect_pool().await else {
        panic!(
            "REPOST-001 parity suite requires DATABASE_URL to a live Postgres — \
             refusing to skip (no silent green)"
        );
    };
    let Ok(mut config) = crate::config::AppConfig::from_env() else {
        panic!(
            "REPOST-001 parity suite requires a complete AppConfig \
             (DATABASE_URL, JWT_SECRET) — refusing to skip"
        );
    };
    config.plc_directory = CLOSED_PLC.to_string();
    let state = AppState {
        config: std::sync::Arc::new(config),
        db: pool.clone(),
        og_cache: Default::default(),
    };
    (pool, state)
}

/// Seed `pds_accounts` directly (COMMENT/POST suite convention): minting a
/// real did:plc is a network write; `at_identity_for` (stories.rs:815-828)
/// only reads the row.
async fn seed_pds_account(pool: &PgPool, user_id: Uuid, did: &str, handle: &str) {
    let signing_key_private = [0x11u8; 32];
    sqlx::query(
        "INSERT INTO pds_accounts (did, handle, signing_key_private, signing_key_public, status, user_id) \
         VALUES ($1, $2, $3, 'test-pub', 'active', $4)",
    )
    .bind(did)
    .bind(handle)
    .bind(&signing_key_private[..])
    .bind(user_id)
    .execute(pool)
    .await
    .expect("seed native pds account");
}

/// POST /api/posts/repost through the real route; returns (status, body).
async fn post_repost(
    state: &AppState,
    token: &str,
    body: &serde_json::Value,
) -> (StatusCode, String) {
    let app = Router::new()
        .merge(crate::api::posts::routes())
        .with_state(state.clone());
    let request = Request::builder()
        .method("POST")
        .uri("/api/posts/repost")
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(body).unwrap()))
        .expect("repost request");
    let response = ServiceExt::oneshot(app, request)
        .await
        .expect("repost response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("repost body");
    (status, String::from_utf8_lossy(&bytes).to_string())
}

/// Reshares never federate: spec expects zero AP rows for the resharing user;
/// dump the offending rows on failure for diagnosis.
async fn assert_no_ap_rows(pool: &PgPool, user_id: Uuid) {
    let activities: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ap_activities WHERE user_id = $1")
            .bind(user_id)
            .fetch_one(pool)
            .await
            .expect("ap_activities count");
    if activities != 0 {
        let rows: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
            "SELECT actor_id, activity_type, direction, object_id \
             FROM ap_activities WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await
        .expect("ap_activities rows");
        panic!(
            "REPOST-001: a v2 reshare performs no AP federation — zero \
             ap_activities rows (no Announce seam exists in posts/repost.rs); \
             found {activities}, rows: {rows:?}"
        );
    }
    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ap_delivery_queue q \
         JOIN ap_activities a ON a.id = q.activity_id \
         WHERE a.user_id = $1",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .expect("ap_delivery_queue count");
    assert_eq!(
        queued, 0,
        "REPOST-001: a v2 reshare enqueues nothing — zero ap_delivery_queue \
         rows"
    );
}

async fn cleanup_user(pool: &PgPool, user_id: Uuid) {
    let _ = sqlx::query("DELETE FROM pds_accounts WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM posts WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
}

// ---------------------------------------------------------------------------
// Case (story reshare): an at:// story target produces a quote-post record
// with message "Story reshared", a local appview row for the new post, the
// original's repost_count bumped, and zero AP federation rows.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn repost_case_story_reshare_writes_local_record_without_federation() {
    let (pool, state) = repost_harness().await;
    let domain = state.config.domain.clone();
    let caller = make_local_actor(&pool, &domain).await;
    let token = auth::create_token(caller.user.id, &caller.username, &state.config.jwt_secret)
        .expect("token");

    let u = unique();
    let did = format!("did:plc:capcrepost{u}");
    seed_pds_account(&pool, caller.user.id, &did, &format!("{u}.bsky.social")).await;

    let story_uri = format!("at://{did}/com.bytescape.story/{u}");
    sqlx::query(
        "INSERT INTO appview_stories (uri, cid, author_did, created_at, text) \
         VALUES ($1, $2, $3, now(), 'story body')",
    )
    .bind(&story_uri)
    .bind(format!("bafyreic{u}"))
    .bind(&did)
    .execute(&pool)
    .await
    .expect("seed story");

    let (status, body) = post_repost(
        &state,
        &token,
        &json!({"post_id": story_uri, "source": "story"}),
    )
    .await;

    assert_eq!(
        status,
        StatusCode::OK,
        "REPOST-001 (capabilities.toml): an at:// story reshare succeeds — \
         dispatch seam repost_handler (posts/repost.rs:114): {body}"
    );
    let doc: serde_json::Value =
        serde_json::from_str(&body).expect("JSON RepostResponse");
    assert_eq!(
        doc["message"], json!("Story reshared"),
        "REPOST-001: story reshares report \"Story reshared\": {doc}"
    );
    assert_eq!(doc["ok"], json!(true), "REPOST-001: ok flag: {doc}");
    let new_uri = doc["post_id"].as_str().expect("post_id present").to_string();
    assert!(
        new_uri.starts_with(&format!("at://{did}/app.bsky.feed.post/")),
        "REPOST-001: the reshare is a local AT feed post under the user's \
         native identity, got {new_uri}"
    );
    assert_ne!(new_uri, story_uri, "reshare gets its own rkey");

    // Local appview row for the reshare (observable record materialization).
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM appview_posts WHERE uri = $1",
    )
    .bind(&new_uri)
    .fetch_one(&pool)
    .await
    .expect("reshare appview row");
    assert_eq!(rows, 1, "REPOST-001: the reshare lands as an appview_posts row");

    // Original's repost count bumped by the reshare.
    let reposts: i64 = sqlx::query_scalar(
        "SELECT repost_count FROM appview_stories WHERE uri = $1",
    )
    .bind(&story_uri)
    .fetch_one(&pool)
    .await
    .expect("story repost_count");
    assert!(
        reposts >= 1,
        "REPOST-001: the original story's repost_count is bumped, got {reposts}"
    );

    assert_no_ap_rows(&pool, caller.user.id).await;

    let _ = sqlx::query("DELETE FROM appview_stories WHERE uri = $1")
        .bind(&story_uri)
        .execute(&pool)
        .await;
    let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
        .bind(&new_uri)
        .execute(&pool)
        .await;
    cleanup_user(&pool, caller.user.id).await;
}

// ---------------------------------------------------------------------------
// Case (feed/group reshare): a https:// appview target goes through
// reshare_appview_original — message "Reshared", a new local quote record,
// bumped original repost_count, zero AP federation rows.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn repost_case_feed_reshare_dispatches_local_quote_without_federation() {
    let (pool, state) = repost_harness().await;
    let domain = state.config.domain.clone();
    let caller = make_local_actor(&pool, &domain).await;
    let token = auth::create_token(caller.user.id, &caller.username, &state.config.jwt_secret)
        .expect("token");

    let u = unique();
    let did = format!("did:plc:capcrepost{u}");
    seed_pds_account(&pool, caller.user.id, &did, &format!("{u}.bsky.social")).await;

    let original_uri = format!("https://group.example/posts/{u}");
    sqlx::query(
        "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at) \
         VALUES ($1, $2, 'did:plc:capcgroupauthor', 'group.author.test', 'original group post', now())",
    )
    .bind(&original_uri)
    .bind(format!("bafyrei{u}"))
    .execute(&pool)
    .await
    .expect("seed original appview post");

    let (status, body) = post_repost(
        &state,
        &token,
        &json!({"post_id": original_uri, "source": "bytescape"}),
    )
    .await;

    assert_eq!(
        status,
        StatusCode::OK,
        "REPOST-001 (capabilities.toml): a https:// feed reshare succeeds — \
         reshare_appview_original (posts/repost.rs:37): {body}"
    );
    let doc: serde_json::Value =
        serde_json::from_str(&body).expect("JSON RepostResponse");
    assert_eq!(
        doc["message"], json!("Reshared"),
        "REPOST-001: feed reshares report \"Reshared\": {doc}"
    );
    assert_eq!(doc["ok"], json!(true), "REPOST-001: ok flag: {doc}");
    let new_uri = doc["post_id"].as_str().expect("post_id present").to_string();
    assert!(
        new_uri.starts_with(&format!("at://{did}/app.bsky.feed.post/")),
        "REPOST-001: the reshare is a local AT quote post under the user's \
         native identity, got {new_uri}"
    );

    // Local appview row quoting the original.
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM appview_posts WHERE uri = $1",
    )
    .bind(&new_uri)
    .fetch_one(&pool)
    .await
    .expect("reshare appview row");
    assert_eq!(rows, 1, "REPOST-001: the reshare lands as an appview_posts row");

    // Original's repost count bumped (appview_posts.repost_count is INT4).
    let reposts: i32 = sqlx::query_scalar(
        "SELECT repost_count FROM appview_posts WHERE uri = $1",
    )
    .bind(&original_uri)
    .fetch_one(&pool)
    .await
    .expect("original repost_count");
    assert!(
        reposts >= 1,
        "REPOST-001: the original's repost_count is bumped, got {reposts}"
    );

    assert_no_ap_rows(&pool, caller.user.id).await;

    let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
        .bind(&original_uri)
        .execute(&pool)
        .await;
    let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
        .bind(&new_uri)
        .execute(&pool)
        .await;
    cleanup_user(&pool, caller.user.id).await;
}

// ---------------------------------------------------------------------------
// Drift guard: REPOST-001's case is bound to this suite in the manifest,
// carries no residual skip, and the capability stays indexed in
// docs/CAPABILITIES.md. Hand-rolled line parser — no TOML dev-dependency,
// same convention as the FOLLOW/VOTE suites.
// ---------------------------------------------------------------------------
#[test]
fn capabilities_repost_manifest_binding() {
    let mut lines = MANIFEST.lines();
    let block: Vec<&str> = lines
        .by_ref()
        .skip_while(|l| l.trim() != "id = \"REPOST-001\"")
        .skip(1) // consume the id line itself — take_while must not see it
        .take_while(|l| !l.trim().starts_with("id = \""))
        .collect();
    assert!(
        !block.is_empty(),
        "manifest yields the REPOST-001 capability block"
    );
    assert!(
        block
            .iter()
            .any(|l| l.trim() == "test_module = \"capabilities_repost_tests\""),
        "REPOST-001 cases name capabilities_repost_tests as their test_module"
    );
    assert!(
        block.iter().all(|l| {
            !l.trim().starts_with("skip_reason = \"") || l.trim() == "skip_reason = \"\""
        }),
        "REPOST-001 has no residual skip_reason once its suite exists"
    );
    assert!(
        DOC.contains("REPOST-001"),
        "docs/CAPABILITIES.md must index capability REPOST-001 (authoritative index, DECISIONS.md:434)"
    );
}
