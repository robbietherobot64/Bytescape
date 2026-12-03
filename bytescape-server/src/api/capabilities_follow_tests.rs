//! FOLLOW-001 parity suite — Phase C capability-parity testing.
//!
//! Exercises the three `FOLLOW-001` cases in `capabilities.toml` through the
//! real `POST /api/feed/follow` route (`feed/mod.rs:648` → `feed_follow`
//! `:6311` → `api::follow::follow`):
//!
//! * AT target WITHOUT a Bluesky link → hard `NotFound` ("No Bluesky account
//!   linked", `select_adapter` `follow.rs:107`) — never a silent minted
//!   substitute;
//! * AP target WITHOUT a Mastodon link → `ApMinted` (`follow.rs:109`) — the
//!   minted AP actor performs the follow and the Follow is enqueued;
//! * AP target WITH a Mastodon link → `ApHomeRest` (`follow.rs:108`) — the
//!   home-REST follow runs against the linked instance (loopback stub).
//!
//! The linked-Bluesky sub-case (`AtCreateRecord`, `follow.rs:106`) dispatches
//! through `oauth::bluesky::resolve_handle` (identity resolve) and
//! `repo_write` (createRecord). Both are served by loopback stubs offline:
//! `resolve_handle` reads its base from the `BYTESCAPE_BLUESKY_RESOLVE_BASE`
//! seam (production default unchanged: `https://api.bsky.app`), and the PDS
//! base comes from the linked account's `metadata.pds_url`. Assertions encode
//! the manifest `expectation` — HTTP 200 + a `bluesky_import` row carrying the
//! caller's DID as identity — never observed behavior.

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use axum::Router;
use serde_json::json;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::ap::testutil::{
    connect_pool, enable_ap_flags, make_local_actor, make_signer, seed_remote_actor, unique,
};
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
/// Env seam read by `oauth::bluesky::resolve_handle` (production default
/// `https://api.bsky.app`, unchanged when unset). The linked-Bluesky case
/// points it at a loopback stub for the duration of one request — deterministic
/// offline, no external network, no `HTTPS_PROXY` client-build race.
const RESOLVE_BASE_ENV: &str = "BYTESCAPE_BLUESKY_RESOLVE_BASE";

/// Panic harness — a missing DATABASE_URL / incomplete config is a broken
/// test environment, never a silent skip (Phase C directive: no Option-None
/// returns).
async fn follow_harness() -> (PgPool, AppState) {
    // Adapter gates (ui_follow bookkeeping) read the process-global AP flags;
    // flipping to "true" is idempotent across parallel tests.
    enable_ap_flags();
    let Some(pool) = connect_pool().await else {
        panic!(
            "FOLLOW-001 parity suite requires DATABASE_URL to a live Postgres — \
             refusing to skip (no silent green)"
        );
    };
    let Ok(mut config) = crate::config::AppConfig::from_env() else {
        panic!(
            "FOLLOW-001 parity suite requires a complete AppConfig \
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

/// POST /api/feed/follow through the real route; returns (status, body).
async fn post_follow(
    state: &AppState,
    token: &str,
    body: &serde_json::Value,
) -> (StatusCode, String) {
    let app = Router::new()
        .merge(crate::api::feed::routes())
        .with_state(state.clone());
    let request = Request::builder()
        .method("POST")
        .uri("/api/feed/follow")
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(body).unwrap()))
        .expect("follow request");
    let response = ServiceExt::oneshot(app, request)
        .await
        .expect("follow response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("follow body");
    (status, String::from_utf8_lossy(&bytes).to_string())
}

async fn cleanup_user(pool: &PgPool, user_id: Uuid) {
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
}

async fn cleanup_remote_actor(pool: &PgPool, actor_id: &str) {
    let _ = sqlx::query("DELETE FROM ap_remote_actors WHERE actor_id = $1")
        .bind(actor_id)
        .execute(pool)
        .await;
}

// ---------------------------------------------------------------------------
// Case (at-origin × at, no link): select_adapter (follow.rs:107) returns a
// hard NotFound — the honest error, never a minted substitute.
// GREEN: spec-expected 404 matches current behavior.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn follow_case_at_target_without_bluesky_link_404s() {
    let (pool, state) = follow_harness().await;
    let u = unique();
    let username = format!("capf1_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create native user");
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

    let (status, body) = post_follow(
        &state,
        &token,
        &json!({ "handle": "alice.bsky.social", "source": "bluesky" }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "FOLLOW-001 (capabilities.toml, at-origin × at): \"without the link \
         the same request errors NotFound — never a silent minted \
         substitute\" (select_adapter follow.rs:107): {body}"
    );
    assert!(
        body.contains("No Bluesky account linked"),
        "FOLLOW-001: the 404 must name the missing link, got: {body}"
    );

    // No silent substitute of any kind: not a follows row …
    let rows = db::follows::FollowRow::list_by_user(&pool, user.id)
        .await
        .expect("follow rows");
    assert!(
        rows.is_empty(),
        "FOLLOW-001: an AT target without a Bluesky link creates no follow \
         row of any type: {rows:?}"
    );

    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Case (at-origin × at, linked-bluesky → AtCreateRecord, follow.rs:106): the
// spec expects dispatch to the external PDS follow — HTTP 200 and a
// `bluesky_import` row with the caller's DID recorded as identity.
// Both outbound hops run against loopback stubs offline: the identity resolve
// via the BYTESCAPE_BLUESKY_RESOLVE_BASE seam (production default unchanged)
// and the createRecord write via the linked account's metadata.pds_url.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn follow_case_at_linked_bluesky_dispatches_at_create_record() {
    let (pool, state) = follow_harness().await;
    let u = unique();
    let username = format!("capf2_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create native user");
    let did = format!("did:plc:capflink{u}");

    // Loopback stub serving BOTH hops, one reply per connection (the stub
    // closes each): GET resolveHandle → the subject DID, POST createRecord →
    // the follow record written into the caller's repo.
    let subject_did = format!("did:plc:capfsubj{u}");
    let follow_uri = format!("at://{did}/app.bsky.graph.follow/follow{u}");
    let (base, _seen, stub) = stub_http_seq(vec![
        StubReply::Respond(
            "HTTP/1.1 200 OK".to_string(),
            json!({ "did": subject_did }).to_string(),
        ),
        StubReply::Respond(
            "HTTP/1.1 200 OK".to_string(),
            json!({ "uri": follow_uri, "cid": "bafyfollowstub" }).to_string(),
        ),
    ]);

    // Linked Bluesky account: fresh token (now+1h ⇒ fresh_token never
    // refreshes), decodable 32-byte DPoP hex, metadata carries the stub PDS
    // url (the createRecord target).
    let dpop_hex = "11".repeat(32);
    db::accounts::LinkedAccountRow::create(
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
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

    // Point the identity-resolve seam at the stub for this request only.
    let prior = std::env::var(RESOLVE_BASE_ENV).ok();
    unsafe { std::env::set_var(RESOLVE_BASE_ENV, &base) };
    let (status, body) = post_follow(
        &state,
        &token,
        &json!({ "handle": "alice.bsky.social", "source": "bluesky" }),
    )
    .await;
    match prior {
        Some(v) => unsafe { std::env::set_var(RESOLVE_BASE_ENV, v) },
        None => unsafe { std::env::remove_var(RESOLVE_BASE_ENV) },
    }

    assert_eq!(
        status,
        StatusCode::OK,
        "FOLLOW-001 (capabilities.toml, at-origin × at, linked-bluesky): \
         \"Following an AT target with a linked Bluesky account dispatches to \
         AtCreateRecord (external PDS follow)\" — spec expects 200: {body}"
    );
    let rows = db::follows::FollowRow::list_by_user(&pool, user.id)
        .await
        .expect("follow rows");
    let imported = rows.iter().find(|r| r.follow_type == "bluesky_import")
        .unwrap_or_else(|| panic!(
            "FOLLOW-001: AtCreateRecord dispatch must record a bluesky_import \
             row, got: {rows:?}"
        ));
    assert_eq!(
        imported.source_platform.as_deref(),
        Some(did.as_str()),
        "FOLLOW-001: the bluesky_import row must carry the caller's DID as \
         identity: {imported:?}"
    );

    cleanup_user(&pool, user.id).await;
    stub.join().expect("stub thread");
}

// ---------------------------------------------------------------------------
// Case (native × ap-community → minted-ap-actor, follow.rs:109): an AP target
// without any linked account dispatches ApMinted — the minted AP actor sends
// the Follow (enqueued for delivery) and the row records the minted identity.
// GREEN: spec-expected behavior matches current dispatch (route-level
// assertion of the follow.tests.rs:115 direct-call precedent).
// ---------------------------------------------------------------------------
#[tokio::test]
async fn follow_case_ap_without_link_dispatches_minted_actor() {
    let (pool, state) = follow_harness().await;
    let domain = state.config.domain.clone();
    let caller = make_local_actor(&pool, &domain).await;
    let token = auth::create_token(
        caller.user.id,
        &caller.username,
        &state.config.jwt_secret,
    )
    .expect("token");

    let s = unique();
    let signer = make_signer(&format!("https://probe.ap.test/users/u{s}"));
    seed_remote_actor(&pool, &signer, &format!("{}/inbox", signer.actor_id), None).await;

    let (status, body) = post_follow(
        &state,
        &token,
        &json!({ "handle": format!("u{s}@probe.ap.test"), "source": "mastodon" }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "FOLLOW-001 (capabilities.toml, native × ap-community): \"Following \
         an AP target without a linked Mastodon account dispatches to \
         ApMinted (minted AP actor performs the follow)\" \
         (select_adapter follow.rs:109): {body}"
    );
    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON follow response");
    assert_eq!(
        doc["network"], json!("activitypub"),
        "FOLLOW-001: ApMinted dispatch reports the activitypub network: {doc}"
    );
    assert_eq!(
        doc["actor"], json!(signer.actor_id),
        "FOLLOW-001: the canonical target id is the remote actor: {doc}"
    );
    assert!(
        doc["identity_used"]
            .as_str()
            .is_some_and(|v| v.contains(&domain)),
        "FOLLOW-001: identity_used must be the minted local actor URL: {doc}"
    );

    // The minted Follow must actually be enqueued for delivery — a queued row
    // is the observable that the minted actor performed the follow
    // (follow.tests.rs:169 regression guard, route-level).
    let _delivery_guard = crate::ap::testutil::due_rows_lock().lock().await;
    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ap_delivery_queue q \
         JOIN ap_activities a ON a.id = q.activity_id \
         WHERE a.actor_id = $1 AND a.object_id = $2 AND a.activity_type = 'Follow'",
    )
    .bind(doc["identity_used"].as_str().unwrap_or(""))
    .bind(&signer.actor_id)
    .fetch_one(&pool)
    .await
    .expect("queue count");
    assert!(
        queued >= 1,
        "FOLLOW-001: the minted AP Follow is enqueued for delivery to the \
         remote inbox, got {queued}"
    );
    drop(_delivery_guard);

    cleanup_remote_actor(&pool, &signer.actor_id).await;
    cleanup_user(&pool, caller.user.id).await;
}

// ---------------------------------------------------------------------------
// Case (ap-origin × ap-social → Mastodon/HomeRest, follow.rs:108): an AP
// target with a linked Mastodon account dispatches ApHomeRest — lookup +
// follow run against the linked home instance (loopback stub, precedent
// follow.tests.rs:201), and the row mirrors the home-graph shape.
// GREEN: spec-expected behavior matches current dispatch.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn follow_case_ap_with_mastodon_link_dispatches_home_rest() {
    let (pool, state) = follow_harness().await;
    let domain = state.config.domain.clone();
    let caller = make_local_actor(&pool, &domain).await;
    let token = auth::create_token(
        caller.user.id,
        &caller.username,
        &state.config.jwt_secret,
    )
    .expect("token");

    // Mock home instance on loopback: answers lookup + follow with one
    // relationship JSON. `rest_base` passes http:// URLs through.
    let (base, heads, thread) = crate::oauth::mastodon::stub_http(
        "HTTP/1.1 200 OK",
        r#"{"id":"7","username":"a","following":true,"requested":false}"#,
        2,
    );
    db::accounts::LinkedAccountRow::create(
        &pool,
        caller.user.id,
        "mastodon",
        &format!("testacct_{}", unique()),
        "testacct",
        "tok",
        Some("refresh"),
        Some(chrono::Utc::now() + chrono::Duration::hours(1)),
        None,
        Some("read write:follows write:favourites"),
        &json!({ "instance": base }),
    )
    .await
    .expect("link home account");

    let s = unique();
    let signer = make_signer(&format!("https://probe.ap.test/users/h{s}"));
    seed_remote_actor(&pool, &signer, &format!("{}/inbox", signer.actor_id), None).await;

    let (status, body) = post_follow(
        &state,
        &token,
        &json!({ "handle": format!("h{s}@probe.ap.test"), "source": "mastodon" }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "FOLLOW-001 (capabilities.toml, ap-origin × ap-social): \"Following \
         an AP target with a linked Mastodon account dispatches to ApHomeRest \
         (home-REST follow against the linked instance)\" \
         (select_adapter follow.rs:108): {body}"
    );
    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON follow response");
    assert_eq!(
        doc["network"], json!("activitypub"),
        "FOLLOW-001: ApHomeRest dispatch reports the activitypub network: {doc}"
    );
    assert_eq!(
        doc["identity_used"], json!("testacct"),
        "FOLLOW-001: identity_used is the home-instance account: {doc}"
    );
    assert_eq!(
        doc["actor"], json!(signer.actor_id),
        "FOLLOW-001: the canonical target id resolves to the remote actor: {doc}"
    );

    let head = heads.lock().clone();
    assert!(
        head.contains("GET /api/v1/accounts/lookup?acct="),
        "FOLLOW-001: home-REST dispatch looks the target up on the home \
         instance first: {head}"
    );
    assert!(
        head.contains("POST /api/v1/accounts/7/follow"),
        "FOLLOW-001: home-REST dispatch posts the follow to the home \
         instance: {head}"
    );
    let _ = thread.join();

    let rows = db::follows::FollowRow::list_by_user(&pool, caller.user.id)
        .await
        .expect("follow rows");
    assert!(
        rows
            .iter()
            .any(|r| r.follow_type == "mastodon_import"
                && r.followed_actor == signer.actor_id),
        "FOLLOW-001: the row mirrors the home-graph shape \
         (mastodon_import → canonical actor id): {rows:?}"
    );

    cleanup_remote_actor(&pool, &signer.actor_id).await;
    cleanup_user(&pool, caller.user.id).await;
}

// ---------------------------------------------------------------------------
// Drift guard: FOLLOW-001's cases are bound to this suite in the manifest,
// carry no residual skip, and the capability stays indexed in
// docs/CAPABILITIES.md. Hand-rolled line parser — no TOML dev-dependency
// (workspace lock never checked `name = "toml"`), same convention as the
// VOTE-001 suite.
// ---------------------------------------------------------------------------
#[test]
fn capabilities_follow_manifest_binding() {
    let mut lines = MANIFEST.lines();
    let block: Vec<&str> = lines
        .by_ref()
        .skip_while(|l| l.trim() != "id = \"FOLLOW-001\"")
        .skip(1) // consume the id line itself — take_while must not see it
        .take_while(|l| !l.trim().starts_with("id = \""))
        .collect();
    assert!(
        !block.is_empty(),
        "manifest yields the FOLLOW-001 capability block"
    );
    assert!(
        block
            .iter()
            .any(|l| l.trim() == "test_module = \"capabilities_follow_tests\""),
        "FOLLOW-001 cases name capabilities_follow_tests as their test_module"
    );
    assert!(
        block.iter().all(|l| {
            !l.trim().starts_with("skip_reason = \"") || l.trim() == "skip_reason = \"\""
        }),
        "FOLLOW-001 has no residual skip_reason once its suite exists"
    );
    assert!(
        DOC.contains("FOLLOW-001"),
        "docs/CAPABILITIES.md must index capability FOLLOW-001 (authoritative index, DECISIONS.md:434)"
    );
}
