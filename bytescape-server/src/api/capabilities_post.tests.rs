//! POST-001 parity suite — Phase C capability-parity testing.
//!
//! Exercises the three `POST-001` cases in `capabilities.toml` through the
//! real `POST /api/posts/create` route (`posts/mod.rs:25` →
//! `create::create_post_handler` `create.rs:46`):
//!
//! * native × at (`pds-create-record`): a `pds_accounts` row means the post
//!   lands as a PDS record — `create_record_internal` succeeds and the
//!   `posts.ap_object_id` association is written (`create.rs:138-145`);
//!   no silent local-only fallback;
//! * at-origin × at (`linked-bluesky`): a linked AT identity dispatches the
//!   external PDS write through the linked account's OAuth+DPoP token
//!   (`create.rs:189-197`) against a loopback stub PDS, and the Bytescape
//!   PDS write is skipped (`posts.ap_object_id` stays NULL);
//! * native × bytescape (no `pds_accounts` row): the post is stored locally
//!   with a warn and is **never reported as federated** — empty
//!   `cross_posts`/`errors`, no record association (`create.rs:153-160`).
//!
//! Convention reference: FOLLOW suite head (`capabilities_follow_tests.rs`
//! lines 1-90) — panic harness (no Option-None returns), oneshot routing,
//! hand-rolled manifest line parser. POST stubs are loopback-only (no env
//! mutation), so this suite never races FOLLOW's `HTTPS_PROXY` flip under
//! threaded `cargo test`.

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use axum::Router;
use serde_json::json;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::ap::testutil::{connect_pool, unique};
use crate::auth;
use crate::db;
use crate::pds::test_support::{stub_http_seq, StubReply};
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
async fn post_harness() -> (PgPool, AppState) {
    let Some(pool) = connect_pool().await else {
        panic!(
            "POST-001 parity suite requires DATABASE_URL to a live Postgres — \
             refusing to skip (no silent green)"
        );
    };
    let Ok(mut config) = crate::config::AppConfig::from_env() else {
        panic!(
            "POST-001 parity suite requires a complete AppConfig \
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

/// Seed `pds_accounts` directly (REACT exemplar convention, react :59-67):
/// minting a real did:plc is a network write; the composer path only reads
/// the row (`SELECT did FROM pds_accounts`, create.rs:120-126).
async fn seed_pds_account(pool: &PgPool, user_id: Uuid, did: &str, handle: &str) {
    // Must be a loadable 32-byte secp256k1 secret — `PdsAccount::load_*`
    // parses it with `SecretKey::from_slice`.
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

/// POST /api/posts/create through the real route; returns (status, body).
async fn post_create(
    state: &AppState,
    token: &str,
    body: &serde_json::Value,
) -> (StatusCode, String) {
    let app = Router::new()
        .merge(crate::api::posts::routes())
        .with_state(state.clone());
    let request = Request::builder()
        .method("POST")
        .uri("/api/posts/create")
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(body).unwrap()))
        .expect("create-post request");
    let response = ServiceExt::oneshot(app, request)
        .await
        .expect("create-post response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("create-post body");
    (status, String::from_utf8_lossy(&bytes).to_string())
}

/// Read back the `posts.ap_object_id` association (None = no PDS record
/// association was written).
async fn ap_object_id(pool: &PgPool, post_id: &str) -> Option<String> {
    sqlx::query_scalar::<_, Option<String>>(
        "SELECT ap_object_id FROM posts WHERE id = $1::uuid",
    )
    .bind(post_id)
    .fetch_optional(pool)
    .await
    .expect("post row")
    .flatten()
}

async fn cleanup_user(pool: &PgPool, user_id: Uuid) {
    // Child rows first so cleanup holds whether or not FKs cascade.
    let _ = sqlx::query("DELETE FROM posting_identities WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM linked_accounts WHERE user_id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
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
// Case (native × at, pds-create-record): a `pds_accounts` row means the
// public post lands as a PDS record — `create_record_internal` writes the
// repo record in-process (`pds/mod.rs:311`, no HTTP), the posts row is
// associated with the `at://` URI (`create.rs:138-145`), and no silent
// local-only fallback occurs. GREEN offline: the PDS write never leaves
// the database.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn post_case_native_at_pds_create_record() {
    let (pool, state) = post_harness().await;
    let u = unique();
    let username = format!("capp1_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create native user");
    let did = format!("did:plc:capp1{u}");
    seed_pds_account(&pool, user.id, &did, &format!("{u}.bsky.social")).await;
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

    let (status, body) = post_create(
        &state,
        &token,
        &json!({
            "content": format!("native PDS write {u}"),
            "visibility": "public",
            "platforms": [],
            "media_urls": [],
            "link_url": null
        }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "POST-001 (capabilities.toml, native × at, pds-create-record): the \
         composer accepts a public native post: {body}"
    );
    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON create response");
    assert_eq!(
        doc["ok"], json!(true),
        "POST-001: the create reports ok:true: {doc}"
    );
    assert!(
        doc["errors"].as_array().map(|v| v.is_empty()).unwrap_or(false),
        "POST-001: no cross-platform errors are reported for a pure local \
         PDS write: {doc}"
    );
    assert!(
        doc["cross_posts"].as_array().map(|v| v.is_empty()).unwrap_or(false),
        "POST-001: no cross-posts for an unrequested platform: {doc}"
    );

    // The PDS record association proves the post landed as a PDS record
    // (createRecord), not a silent local-only fallback.
    let post_id = doc["post"]["id"].as_str().expect("post id").to_string();
    let object_id = ap_object_id(&pool, &post_id)
        .await
        .unwrap_or_else(|| panic!(
            "POST-001 (native × at, pds-create-record): \"the post lands as a \
             PDS record (createRecord) and no silent local-only fallback \
             occurs\" — posts.ap_object_id must carry the at:// record URI \
             (create.rs:138-145): {body}"
        ));
    assert!(
        object_id.starts_with(&format!("at://{did}/app.bsky.feed.post/")),
        "POST-001: ap_object_id must point at the record the local PDS \
         created for {did}, got: {object_id}"
    );

    // AP subtraction: no AP rows from create.
    let (ap,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ap_activities WHERE user_id = $1",
    )
    .bind(user.id)
    .fetch_one(&pool)
    .await
    .expect("ap_activity count");
    assert_eq!(
        ap, 0,
        "POST-001: AP federation delivery was removed from create \
         (Sprint 1) — zero ap_activities rows"
    );

    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Case (at-origin × at, linked-bluesky): the linked identity dispatches the
// external PDS write through the account's OAuth+DPoP token
// (create.rs:189-197, branch) — exercised against a loopback stub PDS seeded
// via metadata.pds_url (get_pds_url reads it first, bluesky.rs:2402-2405),
// with a non-empty DPoP hex key (repo_write/bluesky.rs:1765-1775 hard-fails
// an empty key) and a token fresh past now+60s (fresh_token :1793-1806 skips
// the refresh network call). The Bytescape PDS write is skipped — the posts
// row keeps ap_object_id NULL. GREEN offline: DPoP proof signing is local,
// both the linked branch and the cross-post tail (platforms contains
// "bluesky") hit the same stub, so the stub expects exactly two
// createRecord requests.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn post_case_at_origin_linked_bluesky_external_pds_write() {
    let (pool, state) = post_harness().await;
    let u = unique();
    let username = format!("capp2_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create native user");
    let did = format!("did:plc:capp2{u}");

    // Loopback stub PDS: two createRecord responses (linked branch call +
    // cross-post tail call — both run for platforms=["bluesky"]).
    let record_uri = format!("at://{did}/app.bsky.feed.post/3stub{u}");
    let reply = || {
        StubReply::Respond(
            "HTTP/1.1 200 OK".to_string(),
            json!({ "uri": record_uri, "cid": "bafystub" }).to_string(),
        )
    };
    let (base, seen, stub) = stub_http_seq(vec![reply(), reply()]);

    // Linked Bluesky account: fresh token (now+1h > now+60s ⇒ no refresh),
    // non-empty decodable DPoP hex, metadata carries the stub PDS url.
    let dpop_hex = "11".repeat(32);
    let acct = db::accounts::LinkedAccountRow::create(
        &pool,
        user.id,
        "bluesky",
        &did,
        &format!("{u}.bsky.social"),
        "tok",
        None,
        Some(chrono::Utc::now() + chrono::Duration::hours(1)),
        Some(&dpop_hex),
        None,
        &json!({ "pds_url": base, "did": did }),
    )
    .await
    .expect("link bluesky account");
    // Linked AT identity ⇒ at_is_bytescape=false ⇒ the linked branch
    // (create.rs:189-197) owns the external PDS write.
    db::posting_identities::PostingIdentityRow::upsert(
        &pool,
        user.id,
        "atproto",
        "linked",
        Some(acct.id),
    )
    .await
    .expect("upsert linked atproto identity");
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

    let (status, body) = post_create(
        &state,
        &token,
        &json!({
            "content": format!("linked Bluesky write {u}"),
            "visibility": "public",
            "platforms": ["bluesky"],
            "media_urls": [],
            "link_url": null
        }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "POST-001 (capabilities.toml, at-origin × at, linked-bluesky): \
         \"the post is written to the external PDS via the linked account's \
         OAuth+DPoP token\" — spec expects 200: {body}"
    );
    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON create response");
    assert_eq!(
        doc["ok"], json!(true),
        "POST-001: the create reports ok:true: {doc}"
    );
    assert!(
        doc["errors"].as_array().map(|v| v.is_empty()).unwrap_or(false),
        "POST-001: both external writes succeeded — no errors reported: {doc}"
    );

    // Exactly two createRecord requests were consumed (linked branch +
    // cross-post tail) — assert before joining so a short-fail can never
    // hang the test on a blocked accept().
    // The stub records head+body concatenated per step into one String;
    // count request-line occurrences.
    let captured = seen.lock().clone();
    let request_count = captured
        .matches("POST /xrpc/com.atproto.repo.createRecord")
        .count();
    assert_eq!(
        request_count,
        2,
        "POST-001: linked branch (create.rs:189-197) and cross-post tail \
         (create.rs:284+) each dispatch one createRecord to the linked PDS — \
         two stub requests consumed, got {request_count}: {captured:?}"
    );

    let cross = doc["cross_posts"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert!(
        cross.iter().any(|c| {
            c["platform"] == json!("bluesky")
                && c["ok"] == json!(true)
                && c["url"].as_str().map(|v| v.starts_with(&format!("at://{did}/"))).unwrap_or(false)
        }),
        "POST-001 (linked-bluesky): the cross-post result reports ok:true \
         with the external at:// URI: {doc}"
    );

    // Bytescape PDS write skipped: the posts row never gains a local repo
    // record association (only the native at_is_bytescape branch writes it,
    // create.rs:138-145).
    let post_id = doc["post"]["id"].as_str().expect("post id");
    let object_id = ap_object_id(&pool, post_id).await;
    assert_eq!(
        object_id, None,
        "POST-001 (linked-bluesky): \"the Bytescape PDS write is skipped\" — \
         posts.ap_object_id must stay NULL: {object_id:?}"
    );

    // External write recorded: at least one cross_posts row for the post.
    let (rows,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM cross_posts WHERE post_id = $1::uuid",
    )
    .bind(post_id)
    .fetch_one(&pool)
    .await
    .expect("cross_posts count");
    assert!(
        rows >= 1,
        "POST-001 (linked-bluesky): the external PDS write is recorded as a \
         cross_posts row (platform=bluesky), got {rows}"
    );

    // All assertions passed ⇒ both requests were consumed; safe to join.
    let _ = stub.join();

    // AP subtraction: zero AP rows.
    let (ap,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ap_activities WHERE user_id = $1",
    )
    .bind(user.id)
    .fetch_one(&pool)
    .await
    .expect("ap_activity count");
    assert_eq!(
        ap, 0,
        "POST-001: AP federation delivery was removed from create — zero \
         ap_activities rows"
    );

    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Case (native × bytescape, no pds row): with no `pds_accounts` row the
// public post is stored locally and the caller is warned server-side
// (tracing::warn, create.rs:153-160) — never reported as federated: no PDS
// record association, no cross_posts entries, no errors claiming a platform
// post. GREEN offline: this branch never reaches the network.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn post_case_native_bytescape_no_pds_row_stored_locally() {
    let (pool, state) = post_harness().await;
    let u = unique();
    let username = format!("capp3_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create native user");
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

    let (status, body) = post_create(
        &state,
        &token,
        &json!({
            "content": format!("local-only post {u}"),
            "visibility": "public",
            "platforms": [],
            "media_urls": [],
            "link_url": null
        }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "POST-001 (capabilities.toml, native × bytescape, no-pds-row): with \
         no pds_accounts row the post is stored locally — spec expects 200: \
         {body}"
    );
    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON create response");
    assert_eq!(
        doc["ok"], json!(true),
        "POST-001: the create reports ok:true: {doc}"
    );

    // Stored locally: the posts row exists.
    let post_id = doc["post"]["id"].as_str().expect("post id").to_string();
    let stored: Option<(String,)> = sqlx::query_as(
        "SELECT id::text FROM posts WHERE id = $1::uuid",
    )
    .bind(&post_id)
    .fetch_optional(&pool)
    .await
    .expect("post row");
    assert!(
        stored.is_some(),
        "POST-001 (no-pds-row): the post is stored locally: {doc}"
    );

    // Never reported as federated: no PDS record association …
    let object_id = ap_object_id(&pool, &post_id).await;
    assert_eq!(
        object_id, None,
        "POST-001 (no-pds-row): no PDS record was written — posts.ap_object_id \
         must stay NULL (create.rs:153-160): {object_id:?}"
    );
    // … no cross_posts entries and no errors claiming a platform post …
    assert!(
        doc["cross_posts"].as_array().map(|v| v.is_empty()).unwrap_or(false),
        "POST-001 (no-pds-row): \"never reported as federated\" — cross_posts \
         must stay empty: {doc}"
    );
    assert!(
        doc["errors"].as_array().map(|v| v.is_empty()).unwrap_or(false),
        "POST-001 (no-pds-row): no cross-platform errors — the local write \
         succeeded: {doc}"
    );
    // … and no external cross_post rows either.
    let (xrows,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM cross_posts WHERE post_id = $1::uuid",
    )
    .bind(&post_id)
    .fetch_one(&pool)
    .await
    .expect("cross_posts count");
    assert_eq!(
        xrows, 0,
        "POST-001 (no-pds-row): zero cross_posts rows — never reported as \
         federated"
    );

    // AP subtraction: zero AP rows.
    let (ap,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ap_activities WHERE user_id = $1",
    )
    .bind(user.id)
    .fetch_one(&pool)
    .await
    .expect("ap_activity count");
    assert_eq!(
        ap, 0,
        "POST-001: AP federation delivery was removed from create — zero \
         ap_activities rows"
    );

    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Drift guard: POST-001's cases are bound to this suite in the manifest,
// carry no residual skip, and the capability stays indexed in
// docs/CAPABILITIES.md. Hand-rolled line parser — no TOML dev-dependency
// (workspace lock never checked `name = "toml"`), same convention as the
// FOLLOW/VOTE suites.
// ---------------------------------------------------------------------------
#[test]
fn capabilities_post_manifest_binding() {
    let mut lines = MANIFEST.lines();
    let block: Vec<&str> = lines
        .by_ref()
        .skip_while(|l| l.trim() != "id = \"POST-001\"")
        .skip(1) // consume the id line itself — take_while must not see it
        .take_while(|l| !l.trim().starts_with("id = \""))
        .collect();
    assert!(
        !block.is_empty(),
        "manifest yields the POST-001 capability block"
    );
    assert!(
        block
            .iter()
            .any(|l| l.trim() == "test_module = \"capabilities_post_tests\""),
        "POST-001 cases name capabilities_post_tests as their test_module"
    );
    assert!(
        block.iter().all(|l| {
            !l.trim().starts_with("skip_reason = \"") || l.trim() == "skip_reason = \"\""
        }),
        "POST-001 has no residual skip_reason once its suite exists"
    );
    assert!(
        DOC.contains("POST-001"),
        "docs/CAPABILITIES.md must index capability POST-001 (authoritative index, DECISIONS.md:434)"
    );
}
