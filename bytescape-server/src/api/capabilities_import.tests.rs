//! IMPORT-001 parity suite — Phase C capability-parity testing.
//!
//! Exercises the single `IMPORT-001` case in `capabilities.toml` through the
//! real `POST /api/import/mastodon` route (`import_mastodon.rs:1068-1070` →
//! `import_mastodon_archive` handler `import_mastodon.rs:1090`):
//!
//! * native × bytescape: an uploaded archive is re-materialized as local
//!   posts for the importing user — `posts.is_imported = true` with an
//!   `import_session_id`, the import session completes with matching counts,
//!   and the import step performs **no federation**: zero `ap_activities`
//!   and zero `ap_delivery_queue` rows for the importer (contract:
//!   identity-neutral local rows only).
//!
//! The ZIP fixture is built in-process with the production helper
//! `crate::api::import_instagram::fixtures::build_zip`
//! (`import_instagram.rs:1077`, `FixtureZip` `:1061`, `mod fixtures` is
//! `pub(crate)`) — same precedent as the module's own tests. The archive
//! carries a minimal `outbox.json` (one well-formed Create) + `actor.json`;
//! no network, no `HTTPS_PROXY` mutation (races FOLLOW's proxy flip under
//! threaded `cargo test`).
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

use crate::ap::testutil::{connect_pool, make_local_actor, unique};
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
async fn import_harness() -> (PgPool, AppState) {
    let Some(pool) = connect_pool().await else {
        panic!(
            "IMPORT-001 parity suite requires DATABASE_URL to a live Postgres — \
             refusing to skip (no silent green)"
        );
    };
    let Ok(mut config) = crate::config::AppConfig::from_env() else {
        panic!(
            "IMPORT-001 parity suite requires a complete AppConfig \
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

/// Minimal Mastodon archive: one well-formed Create + the owner actor
/// (outbox.json is required by the parser, import_mastodon.rs:732-736;
/// actor.json supplies the owner identity written to archive_identities).
fn import_fixture(name: &str) -> crate::api::import_instagram::fixtures::FixtureZip {
    let alice = "https://mastodon.example/users/alice";
    let create = json!({
        "type": "Create",
        "actor": alice,
        "published": "2025-01-10T12:00:00.000Z",
        "object": {
            "id": "https://mastodon.example/users/alice/statuses/1",
            "type": "Note",
            "content": "<p>Hello from the archive</p>",
            "published": "2025-01-10T12:00:00.000Z",
            "inReplyTo": null,
            "attachment": [],
        },
    });
    let outbox = json!([create]);
    let actor = json!({
        "id": alice,
        "type": "Person",
        "preferredUsername": "alice",
        "name": "Alice Fixture",
        "url": "https://mastodon.example/@alice",
    });
    crate::api::import_instagram::fixtures::build_zip(
        name,
        vec![
            ("outbox.json".to_string(), outbox.to_string().into_bytes()),
            ("actor.json".to_string(), actor.to_string().into_bytes()),
        ],
    )
}

/// Build a `multipart/form-data; body for POST /api/import/mastodon` with a
/// single `file` part (handler accepts exactly the field named "file",
/// import_mastodon.rs:1103).
fn multipart_body(boundary: &str, filename: &str, bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(
        format!(
            "--{}\r\nContent-Disposition: form-data; name=\"file\"; \
             filename=\"{}\"\r\nContent-Type: application/zip\r\n\r\n",
            boundary, filename
        )
        .as_bytes(),
    );
    out.extend_from_slice(bytes);
    out.extend_from_slice(b"\r\n");
    out.extend_from_slice(format!("--{}--\r\n", boundary).as_bytes());
    out
}

/// POST /api/import/mastodon through the real route; returns (status, body).
async fn post_import(
    state: &AppState,
    token: &str,
    boundary: &str,
    body: Vec<u8>,
) -> (StatusCode, String) {
    let app = Router::new()
        .merge(crate::api::import_mastodon::routes())
        .with_state(state.clone());
    let request = Request::builder()
        .method("POST")
        .uri("/api/import/mastodon")
        .header("Authorization", format!("Bearer {token}"))
        .header(
            "content-type",
            format!("multipart/form-data; boundary={}", boundary),
        )
        .body(Body::from(body))
        .expect("import request");
    let response = ServiceExt::oneshot(app, request)
        .await
        .expect("import response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("import body");
    (status, String::from_utf8_lossy(&bytes).to_string())
}

async fn cleanup_user(pool: &PgPool, user_id: Uuid) {
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
}

// ---------------------------------------------------------------------------
// Case (native × bytescape): the archive upload endpoint re-materializes the
// archive as local posts for the importing user — imported=1, no errors, a
// completed session, one is_imported row carrying the session id, the owner
// identity stored, and ZERO federation side effects (no ap_activities, no
// ap_delivery_queue rows). Fully offline: parse phase is ZIP-only
// (import_mastodon.rs:936, spec R6 "no network, ZIP only").
// ---------------------------------------------------------------------------
#[tokio::test]
async fn import_case_archive_rematerialized_as_local_posts_without_federation() {
    let (pool, state) = import_harness().await;
    let domain = state.config.domain.clone();
    let caller = make_local_actor(&pool, &domain).await;
    let token = auth::create_token(caller.user.id, &caller.username, &state.config.jwt_secret)
        .expect("token");

    let u = unique();
    let fixture = import_fixture(&u);
    let boundary = format!("----bytescapeimportboundary{}", u);
    let zip_bytes =
        std::fs::read(fixture.path()).expect("read fixture zip");
    let body_bytes = multipart_body(&boundary, "archive.zip", &zip_bytes);

    let (status, body) = post_import(&state, &token, &boundary, body_bytes).await;

    assert_eq!(
        status,
        StatusCode::OK,
        "IMPORT-001 (capabilities.toml, native × bytescape): an uploaded \
         archive is re-materialized as local posts — \"imported counted in \
         (imported, session_id, errors)\" (import_mastodon.rs:922), spec \
         expects 200: {body}"
    );
    let doc: serde_json::Value =
        serde_json::from_str(&body).expect("JSON ImportResponse");
    assert_eq!(
        doc["imported"], json!(1),
        "IMPORT-001: the single well-formed Create is imported: {doc}"
    );
    assert!(
        doc["errors"].as_array().is_some_and(|a| a.is_empty()),
        "IMPORT-001: a clean archive yields no errors: {doc}"
    );
    let session_id = doc["session_id"]
        .as_str()
        .expect("session_id present")
        .to_string();

    // The session completed with matching counts (spec R4).
    let session = db::imports::ImportRow::find_by_id(&pool, session_id.parse().unwrap())
        .await
        .expect("session query")
        .expect("session row exists");
    assert_eq!(session.source, "mastodon");
    assert_eq!(session.status, "completed");
    assert_eq!(session.total_posts, 1);
    assert_eq!(session.imported_posts, 1);

    // Local rows: exactly one imported post owned by the importer, tied to
    // the session — the semantic state the parity invariant is about.
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM posts \
         WHERE user_id = $1 AND source = 'mastodon' AND is_imported = true \
           AND import_session_id = $2",
    )
    .bind(caller.user.id)
    .bind(session.id)
    .fetch_one(&pool)
    .await
    .expect("imported post rows");
    assert_eq!(
        rows, 1,
        "IMPORT-001: exactly the importing user's local post row carries \
         the session id"
    );

    // Owner identity stored from actor.json (import_mastodon.rs:984-997).
    let owners: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM archive_identities \
         WHERE user_id = $1 AND platform = 'mastodon' AND handle = '@alice@mastodon.example'",
    )
    .bind(caller.user.id)
    .fetch_one(&pool)
    .await
    .expect("archive identity rows");
    assert!(
        owners >= 1,
        "IMPORT-001: the archive owner identity is stored for the importer, \
         got {owners}"
    );

    // Identity-neutral import: zero federation side effects (contract,
    // capabilities.toml IMPORT-001 description).
    let activities: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ap_activities WHERE user_id = $1")
            .bind(caller.user.id)
            .fetch_one(&pool)
            .await
            .expect("ap_activities count");
    assert_eq!(
        activities, 0,
        "IMPORT-001: the import step performs no federation — zero \
         ap_activities rows"
    );
    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ap_delivery_queue q \
         JOIN ap_activities a ON a.id = q.activity_id \
         WHERE a.user_id = $1",
    )
    .bind(caller.user.id)
    .fetch_one(&pool)
    .await
    .expect("ap_delivery_queue count");
    assert_eq!(
        queued, 0,
        "IMPORT-001: the import step enqueues nothing — zero \
         ap_delivery_queue rows"
    );

    let _ = sqlx::query("DELETE FROM archive_identities WHERE user_id = $1")
        .bind(caller.user.id)
        .execute(&pool)
        .await;
    cleanup_user(&pool, caller.user.id).await;
}

// ---------------------------------------------------------------------------
// Drift guard: IMPORT-001's case is bound to this suite in the manifest,
// carries no residual skip, and the capability stays indexed in
// docs/CAPABILITIES.md. Hand-rolled line parser — no TOML dev-dependency,
// same convention as the FOLLOW/VOTE suites.
// ---------------------------------------------------------------------------
#[test]
fn capabilities_import_manifest_binding() {
    let mut lines = MANIFEST.lines();
    let block: Vec<&str> = lines
        .by_ref()
        .skip_while(|l| l.trim() != "id = \"IMPORT-001\"")
        .skip(1) // consume the id line itself — take_while must not see it
        .take_while(|l| !l.trim().starts_with("id = \""))
        .collect();
    assert!(
        !block.is_empty(),
        "manifest yields the IMPORT-001 capability block"
    );
    assert!(
        block
            .iter()
            .any(|l| l.trim() == "test_module = \"capabilities_import_tests\""),
        "IMPORT-001 cases name capabilities_import_tests as their test_module"
    );
    assert!(
        block.iter().all(|l| {
            !l.trim().starts_with("skip_reason = \"") || l.trim() == "skip_reason = \"\""
        }),
        "IMPORT-001 has no residual skip_reason once its suite exists"
    );
    assert!(
        DOC.contains("IMPORT-001"),
        "docs/CAPABILITIES.md must index capability IMPORT-001 (authoritative index, DECISIONS.md:434)"
    );
}
