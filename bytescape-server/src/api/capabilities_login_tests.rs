//! LOGIN-001 parity suite — Phase C capability-parity testing.
//!
//! Exercises the five LOGIN-001 cases in `capabilities.toml`: Matrix JWT
//! login, email login, invite-gated signup, Mastodon OAuth start, and
//! Bluesky OAuth signup — against spec-expected status/error-code behavior
//! (`error.rs` OAuth mapping: `token`/`expired` -> 401, `instance`/`Invalid`
//! -> 400, else -> 502 `oauth_upstream_error`).
//!
//! The Bluesky PAR hop is pointed at a closed loopback port via the
//! `BYTESCAPE_BLUESKY_PAR_BASE` env seam (`oauth/bluesky.rs:225`) so the
//! unreachable-PAR case is deterministic offline — no external network.
//! Likewise the Mastodon app-registration hop via
//! `BYTESCAPE_MASTODON_APPS_BASE` (`oauth/mastodon.rs:113`), which also
//! points the failure-handling stubs (429 / 5xx / coarse-scope fallback).

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use axum::Router;
use serde_json::json;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::ap::testutil::{connect_pool, enable_ap_flags, unique};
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
/// returns). The invite gate is forced ON so every signup case exercises the
/// LOGIN-001 contract deterministically, independent of the ambient env.
async fn login_harness() -> (PgPool, AppState) {
    enable_ap_flags();
    let Some(pool) = connect_pool().await else {
        panic!(
            "LOGIN-001 parity suite requires DATABASE_URL to a live Postgres — \
             refusing to skip (no silent green)"
        );
    };
    let Ok(mut config) = crate::config::AppConfig::from_env() else {
        panic!(
            "LOGIN-001 parity suite requires a complete AppConfig \
             (DATABASE_URL, JWT_SECRET) — refusing to skip"
        );
    };
    config.plc_directory = CLOSED_PLC.to_string();
    config.require_invite_code = true;
    let state = AppState {
        config: std::sync::Arc::new(config),
        db: pool.clone(),
        og_cache: Default::default(),
    };
    (pool, state)
}

/// Real routes for every LOGIN-001 surface, Matrix nested exactly as
/// `main.rs:288` does (`/_matrix/client/v3/login`).
fn login_app(state: &AppState) -> Router {
    Router::new()
        .nest("/_matrix", crate::api::matrix::routes())
        .merge(crate::api::auth::routes())
        .merge(crate::api::oauth::routes())
        .with_state(state.clone())
}

/// Send `body` (JSON) to `uri` through the real routes; returns
/// (status, parsed body). Empty `body` sends no content-type/body.
async fn call(state: &AppState, method: &str, uri: &str, body: Option<serde_json::Value>) -> (StatusCode, serde_json::Value) {
    let request = {
        let mut builder = Request::builder().method(method).uri(uri);
        let payload = body.unwrap_or_else(|| json!({}));
        builder = builder.header("content-type", "application/json");
        builder.body(Body::from(serde_json::to_vec(&payload).unwrap())).expect("request")
    };
    let response = ServiceExt::oneshot(login_app(state), request)
        .await
        .expect("response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.expect("body");
    let text = String::from_utf8_lossy(&bytes).to_string();
    let value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "_raw": text }));
    (status, value)
}

async fn cleanup_user(pool: &PgPool, user_id: Uuid) {
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
}

async fn cleanup_invite(pool: &PgPool, code: &str) {
    let _ = sqlx::query("DELETE FROM invite_codes WHERE code = $1")
        .bind(code)
        .execute(pool)
        .await;
}

async fn cleanup_user_by_email(pool: &PgPool, email: &str) {
    let _ = sqlx::query("DELETE FROM users WHERE email = $1")
        .bind(email)
        .execute(pool)
        .await;
}

// ---------------------------------------------------------------------------
// Case 1 — matrix_login: `/_matrix/client/v3/login` accepts a valid Bytescape
// JWT (spec: Matrix clients reuse the Bytescape session token), rejects a
// non-JWT login type with 400 and a missing/invalid token with 401.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn case_matrix_login() {
    let (pool, state) = login_harness().await;
    let suffix = unique();
    let username = format!("capml_{suffix}");
    let email = format!("capml_{suffix}@bytescape.test");
    let user = db::users::UserRow::create_active(
        &pool, &username, &email, "x", &"0".repeat(64),
    )
    .await
    .expect("seed user");
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret)
        .expect("jwt");

    // Valid JWT -> 200, echo token as access_token, Matrix user_id shape.
    let (status, body) = call(&state, "POST", "/_matrix/client/v3/login", Some(json!({
        "type": "org.matrix.login.jwt",
        "token": token,
    }))).await;
    assert_eq!(status, StatusCode::OK, "valid JWT logs in: {body}");
    assert_eq!(body["access_token"], json!(token));
    assert_eq!(body["device_id"], json!("bytescape_web"));
    assert_eq!(body["home_server"], json!(state.config.domain));
    assert_eq!(
        body["user_id"],
        json!(format!("@{}:{}", user.id, state.config.domain))
    );

    // Wrong login type -> 400.
    let (status, body) = call(&state, "POST", "/_matrix/client/v3/login", Some(json!({
        "type": "m.login.password",
        "token": token,
    }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "non-JWT type rejected: {body}");

    // Missing token -> 401; invalid token -> 401.
    let (status, body) = call(&state, "POST", "/_matrix/client/v3/login", Some(json!({
        "type": "org.matrix.login.jwt",
    }))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "missing token rejected: {body}");
    let (status, body) = call(&state, "POST", "/_matrix/client/v3/login", Some(json!({
        "type": "org.matrix.login.jwt",
        "token": "not-a-jwt",
    }))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "invalid token rejected: {body}");

    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Case 2 — email_login: `POST /api/auth/login` returns tokens for correct
// credentials and 401 for a wrong password or unknown email.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn case_email_login() {
    let (pool, state) = login_harness().await;
    let suffix = unique();
    let username = format!("capei_{suffix}");
    let email = format!("capei_{suffix}@bytescape.test");
    let password = format!("pw_{suffix}");
    let hash = auth::hash_password(&password).expect("hash");
    let user = db::users::UserRow::create_active(
        &pool, &username, &email, &hash, &"0".repeat(64),
    )
    .await
    .expect("seed user");

    // Correct credentials -> 200 with the documented token shape.
    let (status, body) = call(&state, "POST", "/api/auth/login", Some(json!({
        "email": email,
        "password": password,
    }))).await;
    assert_eq!(status, StatusCode::OK, "correct credentials log in: {body}");
    assert_eq!(body["token_type"], json!("Bearer"));
    assert_eq!(body["expires_in"], json!(900));
    assert_eq!(body["username"], json!(username));
    assert!(body["access_token"].as_str().is_some(), "access_token: {body}");
    assert!(body["refresh_token"].as_str().is_some(), "refresh_token: {body}");
    assert!(body["actor_url"].as_str().is_some(), "actor_url: {body}");

    // Wrong password -> 401 auth_error.
    let (status, body) = call(&state, "POST", "/api/auth/login", Some(json!({
        "email": email,
        "password": "wrong-password",
    }))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "wrong password rejected: {body}");
    assert_eq!(body["error"], json!("auth_error"));

    // Unknown email -> 401 auth_error.
    let (status, body) = call(&state, "POST", "/api/auth/login", Some(json!({
        "email": format!("nobody_{suffix}@bytescape.test"),
        "password": password,
    }))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "unknown email rejected: {body}");
    assert_eq!(body["error"], json!("auth_error"));

    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Case 3 — signup_invite_gate: with `require_invite_code` on, signup is
// gated (empty/invalid code -> 400) and a valid code activates immediately
// (invite-only path skips email verification and returns tokens).
// ---------------------------------------------------------------------------
#[tokio::test]
async fn case_signup_invite_gate() {
    let (pool, state) = login_harness().await;
    let suffix = unique();
    let username = format!("capsi_{suffix}");
    let email = format!("capsi_{suffix}@bytescape.test");

    let base = || json!({
        "username": username,
        "email": email,
        "password": format!("pw_{suffix}"),
        "public_key": "0".repeat(64),
        "invite_code": "",
    });

    // Empty invite code -> 400 "Invite code required".
    let (status, body) = call(&state, "POST", "/api/auth/signup", Some(base())).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "missing invite rejected: {body}");
    assert_eq!(body["message"], json!("Invite code required"));

    // Invalid invite code -> 400 "Invalid or expired invite code".
    let mut invalid = base();
    invalid["invite_code"] = json!(format!("nope_{suffix}"));
    let (status, body) = call(&state, "POST", "/api/auth/signup", Some(invalid)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "invalid invite rejected: {body}");
    assert_eq!(body["message"], json!("Invalid or expired invite code"));

    // Valid invite code -> 200 with status active + tokens (invite-only path).
    let code = db::invite_codes::InviteCodeRow::create(&pool, None, 1)
        .await
        .expect("invite code");
    let mut valid = base();
    valid["invite_code"] = json!(code.clone());
    let (status, body) = call(&state, "POST", "/api/auth/signup", Some(valid)).await;
    assert_eq!(status, StatusCode::OK, "valid invite signs up: {body}");
    assert_eq!(body["status"], json!("active"));
    assert_eq!(body["token_type"], json!("Bearer"));
    assert_eq!(body["expires_in"], json!(900));
    assert_eq!(body["username"], json!(username));
    assert!(body["access_token"].as_str().is_some(), "access_token: {body}");
    assert!(body["refresh_token"].as_str().is_some(), "refresh_token: {body}");
    let user_id: Uuid = body["user_id"].as_str().expect("user_id").parse().expect("uuid");

    cleanup_user(&pool, user_id).await;
    cleanup_invite(&pool, &code).await;
}

// ---------------------------------------------------------------------------
// Case 4 — mastodon_start: `POST /api/auth/mastodon/start` rejects a
// malformed instance host with 400 (`normalize_instance`), and upstream
// app-registration failures map to 502 `oauth_upstream_error` with a clean,
// actionable message: no request internals (`error sending request` /
// `for url (`), none of the OAuth mapping keywords (so it cannot misroute
// to 400/401), transient send errors retried (resilient registration), and
// 429 rate limiting answered with a wait-a-minute message instead of a raw
// `error_for_status` leak. The seam side (`BYTESCAPE_MASTODON_APPS_BASE`)
// mirrors the Bluesky `BYTESCAPE_BLUESKY_PAR_BASE` convention: offline
// deterministic closed-port transport, local-stub 429, local-stub 5xx-final,
// local-stub coarse-scope fallback.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn case_mastodon_start() {
    let (_pool, state) = login_harness().await;

    // No-dot host -> 400 bad_request from normalize_instance.
    let (status, body) = call(&state, "POST", "/api/auth/mastodon/start", Some(json!({
        "instance": "nodots",
        "username_hint": "",
    }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "malformed instance rejected: {body}");
    assert_eq!(body["error"], json!("bad_request"));
    assert!(
        body["message"].as_str().unwrap_or_default().contains("invalid instance host"),
        "normalize_instance message: {body}"
    );

    // `.test` reserved-TLD host: normalize passes, outbound POST to
    // https://bytescape.test/api/v1/apps fails (NXDOMAIN, fails fast —
    // measured locally) -> AppError::OAuth -> 502 oauth_upstream_error.
    // The message must be clean: no raw request internals, none of the
    // OAuth mapping keywords (misroute guard — see error.rs).
    let (status, body) = call(&state, "POST", "/api/auth/mastodon/start", Some(json!({
        "instance": "bytescape.test",
        "username_hint": "",
    }))).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "offline instance surfaces as upstream error: {body}");
    assert_eq!(body["error"], json!("oauth_upstream_error"));
    let msg = body["message"].as_str().unwrap_or_default();
    assert!(msg.contains("could not reach bytescape.test"), "clean transport message: {body}");
    assert!(!msg.contains("error sending request"), "request internals leaked: {body}");
    assert!(!msg.contains("for url ("), "URL leaked: {body}");
    assert!(!msg.contains("token") && !msg.contains("expired")
        && !msg.contains("instance") && !msg.contains("Invalid"),
        "message carries an OAuth mapping keyword and would misroute status: {body}");

    // Resilient registration (seam side): closed loopback port -> transport
    // failure retried 3 attempts (300ms/1s) -> same clean 502. Seam read per
    // call; set only around this request (other cases run in parallel).
    unsafe { std::env::set_var("BYTESCAPE_MASTODON_APPS_BASE", CLOSED_PLC); }
    let (status, body) = call(&state, "POST", "/api/auth/mastodon/start", Some(json!({
        "instance": "mastodon.test",
        "username_hint": "",
    }))).await;
    unsafe { std::env::remove_var("BYTESCAPE_MASTODON_APPS_BASE"); }
    assert_eq!(status, StatusCode::BAD_GATEWAY, "closed-port registration fails fast: {body}");
    assert_eq!(body["error"], json!("oauth_upstream_error"));
    assert!(body["message"].as_str().unwrap_or_default().contains("could not reach"),
        "clean transport message after retries: {body}");

    // Rate limiting (the live owner-visible mode: x-ratelimit-limit 5/min):
    // stub serves one 429 -> fail fast, no raw error_for_status phrasing,
    // actionable wait-a-minute message, still 502 oauth_upstream_error.
    // Host keying: seam base holds the port, the host key holds the message,
    // so both normalize to the same `mastodon.test` key.
    let (stub_base, heads, thread) = crate::oauth::mastodon::stub_http(
        "HTTP/1.1 429 Too Many Requests",
        r#"{"error":"rate_limit_exceeded"}"#,
        1,
    );
    unsafe { std::env::set_var("BYTESCAPE_MASTODON_APPS_BASE", &stub_base); }
    let (status, body) = call(&state, "POST", "/api/auth/mastodon/start", Some(json!({
        "instance": "mastodon.test",
        "username_hint": "",
    }))).await;
    unsafe { std::env::remove_var("BYTESCAPE_MASTODON_APPS_BASE"); }
    let head = heads.lock().clone();
    let _ = thread.join();
    assert!(head.contains("POST /api/v1/apps"), "registration reached the stub: {head}");
    assert_eq!(status, StatusCode::BAD_GATEWAY, "429 maps to upstream error: {body}");
    assert_eq!(body["error"], json!("oauth_upstream_error"));
    let msg = body["message"].as_str().unwrap_or_default();
    assert!(msg.contains("Wait about a minute"), "actionable rate-limit message: {body}");
    assert!(!msg.contains("Too Many Requests") && !msg.contains("error_for_status"),
        "raw status internals leaked: {body}");
    assert!(!msg.contains("token") && !msg.contains("expired")
        && !msg.contains("instance") && !msg.contains("Invalid"),
        "429 message carries a mapping keyword: {body}");

    // Exhausted 5xx retries (stub always serves 503): classified final
    // message names the HTTP status with no request internals.
    let (stub_base, heads, thread) = crate::oauth::mastodon::stub_http(
        "HTTP/1.1 503 Service Unavailable",
        r#"{"error":"unavailable"}"#,
        3,
    );
    unsafe { std::env::set_var("BYTESCAPE_MASTODON_APPS_BASE", &stub_base); }
    let (status, body) = call(&state, "POST", "/api/auth/mastodon/start", Some(json!({
        "instance": "mastodon.test",
        "username_hint": "",
    }))).await;
    unsafe { std::env::remove_var("BYTESCAPE_MASTODON_APPS_BASE"); }
    let head = heads.lock().clone();
    let _ = thread.join();
    let calls = head.matches("POST /api/v1/apps").count();
    assert_eq!(calls, 3, "5xx retried 3 attempts: {head}");
    assert_eq!(status, StatusCode::BAD_GATEWAY, "exhausted 5xx maps to upstream error: {body}");
    assert_eq!(body["error"], json!("oauth_upstream_error"));
    let msg = body["message"].as_str().unwrap_or_default();
    assert!(msg.contains("HTTP 503"), "final message names the status: {body}");
    assert!(!msg.contains("for url (") && !msg.contains("error_for_status"),
        "request internals leaked: {body}");

    // Coarse-scope fallback preserved: 200 without client_id (granular
    // scope rejected) -> one retry with OAUTH_SCOPE_FALLBACK, second 200
    // without client_id -> classified parse error. Two POSTs, second body
    // carries `"scopes":"read write"`.
    let (stub_base, heads, thread) = crate::oauth::mastodon::stub_http(
        "HTTP/1.1 200 OK",
        r#"{"error":"unsupported scope"}"#,
        2,
    );
    unsafe { std::env::set_var("BYTESCAPE_MASTODON_APPS_BASE", &stub_base); }
    let (status, body) = call(&state, "POST", "/api/auth/mastodon/start", Some(json!({
        "instance": "mastodon.test",
        "username_hint": "",
    }))).await;
    unsafe { std::env::remove_var("BYTESCAPE_MASTODON_APPS_BASE"); }
    let head = heads.lock().clone();
    let _ = thread.join();
    let calls = head.matches("POST /api/v1/apps").count();
    assert_eq!(calls, 2, "granular then coarse registration: {head}");
    assert!(head.contains(r#""scopes":"read write""#), "fallback used coarse scope: {head}");
    assert_eq!(status, StatusCode::BAD_GATEWAY, "missing client_id maps to upstream error: {body}");
    assert_eq!(body["error"], json!("oauth_upstream_error"));
}

// ---------------------------------------------------------------------------
// Case 5 — bluesky_oauth_signup: invite gate at the door (400s), and with a
// valid invite the PAR hop is pointed at a closed loopback port via
// `BYTESCAPE_BLUESKY_PAR_BASE` (`oauth/bluesky.rs:225`), so an unreachable
// PAR fails deterministically offline with 502 `oauth_upstream_error`.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn case_bluesky_oauth_signup() {
    let (pool, state) = login_harness().await;
    let suffix = unique();

    // Invite gate matches email signup: missing / invalid -> 400.
    let (status, body) = call(&state, "POST", "/api/auth/oauth-signup/bluesky", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "missing invite rejected: {body}");
    assert_eq!(body["message"], json!("Invite code required"));

    let uri = format!("/api/auth/oauth-signup/bluesky?invite_code=nope_{suffix}");
    let (status, body) = call(&state, "POST", &uri, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "invalid invite rejected: {body}");
    assert_eq!(body["message"], json!("Invalid or expired invite code"));

    // Valid invite + closed-loopback PAR base -> 502 oauth_upstream_error.
    let code = db::invite_codes::InviteCodeRow::create(&pool, None, 1)
        .await
        .expect("invite code");
    // Env seam read per call — safe to set here; no other test depends on it.
    unsafe { std::env::set_var("BYTESCAPE_BLUESKY_PAR_BASE", CLOSED_PLC); }
    let uri = format!("/api/auth/oauth-signup/bluesky?invite_code={code}");
    let (status, body) = call(&state, "POST", &uri, None).await;
    unsafe { std::env::remove_var("BYTESCAPE_BLUESKY_PAR_BASE"); }
    assert_eq!(status, StatusCode::BAD_GATEWAY, "unreachable PAR surfaces as upstream error: {body}");
    assert_eq!(body["error"], json!("oauth_upstream_error"));
    assert!(
        body["message"].as_str().unwrap_or_default().contains("Bluesky PAR failed"),
        "PAR failure message: {body}"
    );

    // The invite was validated but never consumed (no account created) —
    // delete it along with any temp-user residue.
    cleanup_invite(&pool, &code).await;
    cleanup_user_by_email(&pool, &format!("bls_{suffix}@bytescape.test")).await;
}

// ---------------------------------------------------------------------------
// Drift guard: LOGIN-001's cases are bound to this suite in the manifest,
// carry no residual skip, and the capability stays indexed in
// docs/CAPABILITIES.md. Hand-rolled line parser — no TOML dev-dependency
// (workspace lock never checked `name = "toml"`), same convention as the
// VOTE/REACT exemplars.
// ---------------------------------------------------------------------------
#[test]
fn capabilities_login_manifest_binding() {
    let mut lines = MANIFEST.lines();
    let block: Vec<&str> = lines
        .by_ref()
        .skip_while(|l| l.trim() != "id = \"LOGIN-001\"")
        .skip(1) // consume the id line itself — take_while must not see it
        .take_while(|l| !l.trim().starts_with("id = \""))
        .collect();
    assert!(
        !block.is_empty(),
        "manifest yields the LOGIN-001 capability block"
    );
    assert!(
        block
            .iter()
            .any(|l| l.trim() == "test_module = \"capabilities_login_tests\""),
        "LOGIN-001 cases name capabilities_login_tests as their test_module"
    );
    assert!(
        block.iter().all(|l| {
            !l.trim().starts_with("skip_reason = \"") || l.trim() == "skip_reason = \"\""
        }),
        "LOGIN-001 has no residual skip_reason once its suite exists"
    );
    assert!(
        DOC.contains("LOGIN-001"),
        "docs/CAPABILITIES.md must index capability LOGIN-001 (authoritative index, DECISIONS.md:434)"
    );
}
