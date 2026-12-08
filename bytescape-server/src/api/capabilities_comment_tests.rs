//! COMMENT-001 parity suite — Phase C capability-parity testing.
//!
//! Exercises the single `COMMENT-001` case in `capabilities.toml`
//! (multi-identity × bytescape) through the real `POST /api/feed/comments`
//! route (`feed/mod.rs:644-645` → `create_reply` `feed/mod.rs:5375`):
//!
//! * AP target (`post_id` starts with `https://`) → `provision_ap_actor` +
//!   `bridge::ui_comment` (`feed/mod.rs:5547-5564`) — a federated `Create(Note)`
//!   queued through the same proven delivery path as `ui_like` — HTTP 200
//!   `{"ok":true,"source":"ap","uri":…}`. Offline-deterministic: the remote
//!   object fetch (`remote::object_author_actor` `remote.rs:413`) falls back
//!   to the local author hint on failure, and with no known remote inboxes
//!   `enqueue_audience` enqueues nothing (bridge.rs:495-498) — no delivery.
//! * AT story target (`post_id` starts with `at://`) → local reply record:
//!   `stories::write_record` + appview self-index + story bump
//!   (`feed/mod.rs:5381-5447`) — DB-local for a native PDS identity, zero AP
//!   rows (local replies never federate, spec: local replies).
//! * `source="bluesky"` with NO linked Bluesky account → hard `NotFound`
//!   ("No Bluesky account linked", `feed/mod.rs:5468-5469`) — the honest
//!   error, never a silent minted substitute (same contract as FOLLOW-001).
//! * Unsupported source → `BadRequest` "Unsupported source: X"
//!   (`feed/mod.rs:5562-5565`).
//!
//! Identity-selection semantics for replies track the POST-001 contract (the
//! manifest `expectation`): the dispatch seam is asserted here, per-context
//! identity internals are governed by `docs/CAPABILITIES.md`.

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use axum::Router;
use serde_json::json;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::ap::testutil::{connect_pool, enable_ap_flags, make_local_actor, unique};
use crate::auth;
use crate::db;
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
async fn comment_harness() -> (PgPool, AppState) {
    // actor_for_user (bridge.rs:810) and provision_ap_actor (feed/mod.rs:6028)
    // read the process-global AP flags; flipping to "true" is idempotent
    // across parallel tests.
    enable_ap_flags();
    let Some(pool) = connect_pool().await else {
        panic!(
            "COMMENT-001 parity suite requires DATABASE_URL to a live Postgres — \
             refusing to skip (no silent green)"
        );
    };
    let Ok(mut config) = crate::config::AppConfig::from_env() else {
        panic!(
            "COMMENT-001 parity suite requires a complete AppConfig \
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

/// POST /api/feed/comments through the real route; returns (status, body).
async fn post_comment(
    state: &AppState,
    token: &str,
    body: &serde_json::Value,
) -> (StatusCode, String) {
    let app = Router::new()
        .merge(crate::api::feed::routes())
        .with_state(state.clone());
    let request = Request::builder()
        .method("POST")
        .uri("/api/feed/comments")
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(body).unwrap()))
        .expect("comment request");
    let response = ServiceExt::oneshot(app, request)
        .await
        .expect("comment response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("comment body");
    (status, String::from_utf8_lossy(&bytes).to_string())
}

async fn cleanup_user(pool: &PgPool, user_id: Uuid) {
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
}

/// Seed `pds_accounts` directly (REACT exemplar convention): minting a real
/// did:plc is a network write; these cases exercise dispatch, not minting.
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

// ---------------------------------------------------------------------------
// Case (multi-identity × bytescape, AP target): https:// post_id dispatches
// provision_ap_actor + bridge::ui_comment (feed/mod.rs:5547-5564) — a
// federated Create(Note) through the same proven delivery path as ui_like.
// Spec-expected: HTTP 200 {"ok":true,"source":"ap","uri":<activity id>}.
// GREEN: the Create is stored and the local comment_count bump lands.
// Delivery stays empty by fixture design — the target has no known remote
// inbox (bridge.rs:495-498 enqueue_audience short-circuits on empty). The
// remote object fetch (best-effort author resolution) targets a private
// address that remote.rs guard_url refuses before any DNS or socket (SSRF
// gate) and the handler falls back to the local author hint
// (remote.rs:421-424) — so the outcome is identical online and offline:
// no external network either way.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn comment_case_ap_target_dispatches_create_note() {
    let (pool, state) = comment_harness().await;
    let domain = state.config.domain.clone();
    let caller = make_local_actor(&pool, &domain).await;
    let token = auth::create_token(caller.user.id, &caller.username, &state.config.jwt_secret)
        .expect("token");

    let u = unique();
    // Private-address target: `remote::guard_url` refuses it (SSRF gate,
    // remote.rs) before any DNS or socket — the object fetch can never leave
    // the machine, and the handler falls back to the local author hint.
    let target = format!("https://127.0.0.1/posts/{u}");
    let _ = sqlx::query(
        "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at) \
         VALUES ($1, $1, 'did:plc:capcmtauthor', 'author.remote.test', 'target post', now())",
    )
    .bind(&target)
    .execute(&pool)
    .await
    .expect("seed target post");

    let (status, body) = post_comment(
        &state,
        &token,
        &json!({
            "post_id": target,
            "source": "ap",
            "content": "cap comment via AP",
            "parent_reply_id": null,
        }),
    )
    .await;

    assert_eq!(
        status,
        StatusCode::OK,
        "COMMENT-001 (capabilities.toml, multi-identity × bytescape): an \
         https:// target dispatches ui_comment — \"Reply creation dispatches \
         through create_reply\" (feed/mod.rs:5375), spec expects 200 \
         with ok=true, source=ap: {body}"
    );
    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON comment response");
    assert_eq!(doc["ok"], json!(true), "COMMENT-001: ok flag: {doc}");
    assert_eq!(
        doc["source"], json!("ap"),
        "COMMENT-001: the response reports the ap dispatch path: {doc}"
    );
    assert!(
        doc["uri"].as_str().is_some_and(|s| !s.is_empty()),
        "COMMENT-001: the Create activity id is returned: {doc}"
    );

    // The Create(Note) is stored — the federated side of the reply.
    let creates: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ap_activities WHERE user_id = $1 AND activity_type = 'Create'",
    )
    .bind(caller.user.id)
    .fetch_one(&pool)
    .await
    .expect("create count");
    assert!(
        creates >= 1,
        "COMMENT-001: ui_comment stores the Create activity \
         (bridge.rs store_and_index), got {creates}"
    );

    // Local bump: the reply is real the moment it is queued (bridge.rs:1108-1113).
    let comments: i32 =
        sqlx::query_scalar("SELECT comment_count FROM appview_posts WHERE uri = $1")
            .bind(&target)
            .fetch_one(&pool)
            .await
            .expect("comment_count");
    assert_eq!(
        comments, 1,
        "COMMENT-001: the target's comment_count is bumped by the reply"
    );

    let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
        .bind(&target)
        .execute(&pool)
        .await;
    cleanup_user(&pool, caller.user.id).await;
}

// ---------------------------------------------------------------------------
// Case (multi-identity × bytescape, AT story target): at:// post_id writes a
// LOCAL reply record — stories::write_record (DB-local create_record_internal
// for a native PDS identity, stories.rs:943-960), appview self-index, story
// bump, reply notification (feed/mod.rs:5381-5447). Spec-expected: HTTP 200
// {"ok":true,"source":"story","uri":"at://…/app.bsky.feed.post/<rkey>"} and
// ZERO AP rows — local replies never federate (spec: local replies).
// GREEN: DB-local, fully offline.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn comment_case_at_story_target_writes_local_reply_without_federation() {
    let (pool, state) = comment_harness().await;
    let u = unique();
    let username = format!("capc2_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create native user");
    let did = format!("did:plc:capcstory{u}");
    // Native Bytescape PDS identity (no linked Bluesky account): at_identity_for
    // resolves AtId::Native → write_record stays DB-local (stories.rs:950-966).
    seed_pds_account(&pool, user.id, &did, &format!("{u}.bsky.social")).await;
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

    let parent = format!("at://{did}/app.bsky.feed.post/{u}");
    let (status, body) = post_comment(
        &state,
        &token,
        &json!({
            "post_id": parent,
            "source": "story",
            "content": "local story reply",
            "parent_reply_id": null,
        }),
    )
    .await;

    assert_eq!(
        status,
        StatusCode::OK,
        "COMMENT-001 (capabilities.toml, multi-identity × bytescape): an at:// \
         target writes the local reply record — \"Reply creation dispatches \
         through create_reply\" (feed/mod.rs:5375), story branch \
         feed/mod.rs:5381-5447, spec expects 200: {body}"
    );
    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON comment response");
    assert_eq!(doc["ok"], json!(true), "COMMENT-001: ok flag: {doc}");
    assert_eq!(
        doc["source"], json!("story"),
        "COMMENT-001: the response reports the local story dispatch: {doc}"
    );
    let uri = doc["uri"]
        .as_str()
        .filter(|s| s.starts_with("at://"))
        .expect("at:// reply uri")
        .to_string();
    assert!(
        uri.contains(&format!("{did}/app.bsky.feed.post/")),
        "COMMENT-001: the reply record lives under the caller's DID: {uri}"
    );

    // Self-indexed: the reply is visible in appview with the parent threaded.
    let indexed: Option<(String,)> =
        sqlx::query_as("SELECT reply_parent FROM appview_posts WHERE uri = $1")
            .bind(&uri)
            .fetch_optional(&pool)
            .await
            .expect("indexed reply");
    assert_eq!(
        indexed.as_ref().map(|r| r.0.as_str()),
        Some(parent.as_str()),
        "COMMENT-001: the local reply self-indexes with parent = story root"
    );

    // Zero AP rows: a local reply never federates (spec: local replies).
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ap_activities WHERE user_id = $1")
            .bind(user.id)
            .fetch_one(&pool)
            .await
            .expect("ap count");
    assert_eq!(
        n, 0,
        "COMMENT-001: local story replies are local — no AP activity row of any kind"
    );

    let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
        .bind(&uri)
        .execute(&pool)
        .await;
    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Case (multi-identity × bytescape, bluesky unlinked): source="bluesky" with
// NO linked Bluesky account → hard NotFound "No Bluesky account linked"
// (feed/mod.rs:5468-5469) — the honest error, never a silent substitute
// (same contract as FOLLOW-001's linked-bluesky requirement). Fails before
// any network (DPoP gate precedes dispatch), fully offline.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn comment_case_bluesky_unlinked_404s() {
    let (pool, state) = comment_harness().await;
    let u = unique();
    let username = format!("capc3_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create native user");
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

    let (status, body) = post_comment(
        &state,
        &token,
        &json!({
            "post_id": format!("bluesky:at://did:plc:capcbluesky/app.bsky.feed.post/{u}"),
            "source": "bluesky",
            "content": "want to crosspost",
            "parent_reply_id": null,
        }),
    )
    .await;

    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "COMMENT-001 (capabilities.toml, multi-identity × bytescape): an \
         unlinked Bluesky account reports the missing link honestly — \"Reply \
         creation dispatches through create_reply\" (feed/mod.rs:5375), bluesky \
         branch feed/mod.rs:5468-5469, spec expects 404: {body}"
    );
    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON error response");
    assert!(
        doc["message"]
            .as_str()
            .is_some_and(|m| m.contains("No Bluesky account linked")),
        "COMMENT-001: the exact honest error is reported: {doc}"
    );

    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Case (multi-identity × bytescape, unsupported source): a non-atproto /
// non-bluesky source on a non-at:// target hits the default arm →
// BadRequest "Unsupported source: <source>" (feed/mod.rs:5562-5565). Fully
// offline: rejected before any dispatch or network.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn comment_case_unsupported_source_400s() {
    let (pool, state) = comment_harness().await;
    let u = unique();
    let username = format!("capc4_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create native user");
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

    let (status, body) = post_comment(
        &state,
        &token,
        &json!({
            "post_id": "not-a-uri",
            "source": "lemmy",
            "content": "wrong network",
            "parent_reply_id": null,
        }),
    )
    .await;

    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "COMMENT-001 (capabilities.toml, multi-identity × bytescape): a \
         non-atproto/non-bluesky source is rejected honestly — \"Reply creation \
         dispatches through create_reply\" (feed/mod.rs:5375), default arm \
         feed/mod.rs:5562-5565, spec expects 400: {body}"
    );
    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON error response");
    assert!(
        doc["message"]
            .as_str()
            .is_some_and(|m| m.contains("Unsupported source: lemmy")),
        "COMMENT-001: the exact honest error names the offending source: {doc}"
    );

    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Drift guard: COMMENT-001's case is bound to this suite in the manifest,
// carries no residual skip, and the capability stays indexed in
// docs/CAPABILITIES.md. Hand-rolled line parser — no TOML dev-dependency
// (workspace lock never checked `name = "toml"`), same convention as the
// VOTE-001 / FOLLOW-001 suites.
// ---------------------------------------------------------------------------
#[test]
fn capabilities_comment_manifest_binding() {
    let mut lines = MANIFEST.lines();
    let block: Vec<&str> = lines
        .by_ref()
        .skip_while(|l| l.trim() != "id = \"COMMENT-001\"")
        .skip(1) // consume the id line itself — take_while must not see it
        .take_while(|l| !l.trim().starts_with("id = \""))
        .collect();
    assert!(
        !block.is_empty(),
        "manifest yields the COMMENT-001 capability block"
    );
    assert!(
        block
            .iter()
            .any(|l| l.trim() == "test_module = \"capabilities_comment_tests\""),
        "COMMENT-001's case names capabilities_comment_tests as its test_module"
    );
    assert!(
        block.iter().all(|l| {
            !l.trim().starts_with("skip_reason = \"") || l.trim() == "skip_reason = \"\""
        }),
        "COMMENT-001 has no residual skip_reason once its suite exists"
    );
    assert!(
        DOC.contains("COMMENT-001"),
        "docs/CAPABILITIES.md must index capability COMMENT-001 (authoritative index, DECISIONS.md:434)"
    );
}
