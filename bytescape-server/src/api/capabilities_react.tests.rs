//! REACT-001 exemplar suite — Phase B capability-parity testing.
//!
//! One test per `[[capability.case]]` entry of `REACT-001` in
//! `capabilities.toml`, asserting spec-expected *semantic state* (reaction
//! rows, metadata identity stamps, `ap_activities`/`ap_delivery_queue`
//! structure, PDS firehose commits) — never adapter success responses alone.
//! Assertions follow the manifest's `expectation`; when current behavior
//! diverges, the failing assert names the spec so the output is a confirmed
//! parity gap, not a weakened check.
//!
//! Identity contexts covered: `native`, `at-origin`, `ap-origin`,
//! `multi-identity`. Target groups: `bytescape`, `at`, `ap-social`.

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use axum::Router;
use serde_json::json;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::ap::testutil::{connect_pool, enable_ap_flags, make_signer, seed_remote_actor, unique};
use crate::auth;
use crate::db;
use crate::pds::test_support::{stub_http_seq, StubReply};
use crate::AppState;

/// Machine-parseable capability manifest (crate-local so tests can embed it).
const MANIFEST: &str = include_str!("../../capabilities.toml");
/// Authoritative capability index (`DECISIONS.md:434`) — repo-root `docs/`.
const DOC: &str = include_str!("../../../docs/CAPABILITIES.md");

/// Closed-port PLC directory: minting is an irreversible write to the PUBLIC
/// directory and must never happen in tests (same convention as
/// `feed::reactions_require_and_use_a_real_at_identity`).
const CLOSED_PLC: &str = "http://127.0.0.1:9";
/// Unreachable instance host: connection refused fast, deterministically —
/// any wrongly-attempted home-REST / remote fetch surfaces as a non-200.
const CLOSED_HOST: &str = "http://127.0.0.1:1";

async fn react_harness() -> Option<(PgPool, AppState)> {
    let pool = connect_pool().await?;
    let Ok(mut config) = crate::config::AppConfig::from_env() else {
        eprintln!("config incomplete — skipping REACT-001 case");
        return None;
    };
    config.plc_directory = CLOSED_PLC.to_string();
    let state = AppState {
        config: std::sync::Arc::new(config),
        db: pool.clone(),
        og_cache: Default::default(),
    };
    Some((pool, state))
}

/// Seed `pds_accounts` directly (case-1 convention): minting a real did:plc
/// is a network write; these cases exercise the firehose/commit path, which
/// `pds::account`'s own tests cover offline.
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

/// POST /api/feed/reaction through the real route; returns (status, body).
async fn post_react(state: &AppState, token: &str, body: &serde_json::Value) -> (StatusCode, String) {
    let app = Router::new()
        .merge(crate::api::feed::routes())
        .with_state(state.clone());
    let request = Request::builder()
        .method("POST")
        .uri("/api/feed/reaction")
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(body).unwrap()))
        .expect("reaction request");
    let response = ServiceExt::oneshot(app, request)
        .await
        .expect("reaction response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("reaction body");
    (status, String::from_utf8_lossy(&bytes).to_string())
}

async fn ap_row_count(pool: &PgPool, user_id: Uuid) -> i64 {
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ap_activities WHERE user_id = $1")
        .bind(user_id)
        .fetch_one(pool)
        .await
        .expect("ap row count");
    n
}

async fn queue_row_count(pool: &PgPool, user_id: Uuid) -> i64 {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ap_delivery_queue q \
         JOIN ap_activities a ON a.id = q.activity_id WHERE a.user_id = $1",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
    .expect("queue row count");
    n
}

async fn cleanup_user(pool: &PgPool, user_id: Uuid) {
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
}

// ---------------------------------------------------------------------------
// Case 1: native-bytescape-at (identity: native, target: at, adapter: pds-create-record)
// ---------------------------------------------------------------------------
#[tokio::test]
async fn react_case_native_bytescape_at() {
    let Some((pool, state)) = react_harness().await else { return };
    let u = unique();
    let username = format!("capr1_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create native user");
    let did = format!("did:plc:testnative{u}");
    seed_pds_account(&pool, user.id, &did, &username).await;
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

    let subject = format!("at://did:plc:example/app.bsky.feed.post/{u}");
    let (status, body) = post_react(
        &state,
        &token,
        &json!({
            "post_id": subject,
            "source": "bluesky",
            "reaction": "❤️",
            "cid": "bafyreidqwopsxprkicjbrkk7kqz6xrp2cnit6qm5wu37hpxsl55hv4qaoi",
            "seen_user_reaction": ""
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "like-on landed: {body}");

    // Spec: the Like must land on the Bytescape PDS via create_record —
    // observable as a firehose like commit (no consumer runs in tests, so
    // `pds_indexed_records` is never populated; assert the seq feed).
    let like_commit: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM pds_firehose_seq WHERE did = $1 AND ops::text LIKE '%app.bsky.feed.like/%')",
    )
    .bind(&did)
    .fetch_one(&pool)
    .await
    .expect("firehose check");
    assert!(
        like_commit,
        "native-bytescape-at (capabilities.toml): Like must land on the Bytescape PDS via minted DID + create_record"
    );

    let row = db::reactions::ReactionRow::find(&pool, &subject, user.id)
        .await
        .expect("reaction row")
        .expect("standing reaction");
    assert_eq!(
        row.metadata["like_identity"],
        json!("native"),
        "native-bytescape-at (capabilities.toml): reactions metadata must stamp like_identity=\"native\""
    );
    let rkey = row.metadata["bluesky_like_rkey"].as_str().unwrap_or("");
    assert!(!rkey.is_empty(), "native-bytescape-at: bluesky_like_rkey persisted alongside the identity stamp");

    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    assert_eq!(doc["user_reaction"], json!("❤️"), "server truth: standing");

    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Case 2: native-bytescape-ap (identity: native, target: ap-social, adapter: minted-ap-actor)
// ---------------------------------------------------------------------------
#[tokio::test]
async fn react_case_native_bytescape_ap() {
    // Provision + after_write gates are process-global env vars; set once.
    enable_ap_flags();
    let Some((pool, state)) = react_harness().await else { return };
    let u = unique();
    let username = format!("capr2_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create native user");
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

    // https AP target on a closed port: author dereference fails fast and
    // deterministically (hint fallback). Seeding `ap_remote_actors` makes
    // audience resolution offline-complete: author inbox known, no fetch.
    let object_uri = format!("https://127.0.0.1:1/objects/{u}");
    let signer = make_signer(&object_uri);
    seed_remote_actor(&pool, &signer, "https://remote.test/inbox", None).await;

    let (status, body) = post_react(
        &state,
        &token,
        &json!({
            "post_id": object_uri,
            "source": "bluesky",
            "reaction": "❤️",
            "seen_user_reaction": ""
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "like-on landed: {body}");

    let row = db::reactions::ReactionRow::find(&pool, &object_uri, user.id)
        .await
        .expect("reaction row")
        .expect("standing reaction");
    assert_eq!(
        row.metadata["like_identity"],
        json!("ap"),
        "native-bytescape-ap (capabilities.toml): reactions metadata must stamp like_identity=\"ap\""
    );
    let rkey = row.metadata["bluesky_like_rkey"].as_str().unwrap_or("");
    assert!(!rkey.is_empty(), "native-bytescape-ap: federated like rkey persisted");

    let ap_rows = ap_row_count(&pool, user.id).await;
    assert_eq!(
        ap_rows, 1,
        "native-bytescape-ap (capabilities.toml): exactly one outbound Like recorded in ap_activities"
    );
    let (activity_type, direction, object_id): (String, String, String) = sqlx::query_as(
        "SELECT activity_type, direction, object_id FROM ap_activities WHERE user_id = $1",
    )
    .bind(user.id)
    .fetch_one(&pool)
    .await
    .expect("ap activity row");
    assert_eq!(activity_type, "Like", "activity type");
    assert_eq!(direction, "out", "outbound federation");
    assert_eq!(object_id, object_uri, "object is the AP target");

    // Spec: an ap_activities row AND a queued delivery row are recorded.
    // Seeding the author's inbox makes the queue row deterministic offline
    // (audience = [author, as:Public, {actor}/followers]; only the author
    // inbox resolves without network).
    let queue_rows = queue_row_count(&pool, user.id).await;
    assert_eq!(
        queue_rows, 1,
        "native-bytescape-ap (capabilities.toml): one queued delivery row (author inbox)"
    );
    let inbox: String = sqlx::query_scalar(
        "SELECT q.inbox_url FROM ap_delivery_queue q \
         JOIN ap_activities a ON a.id = q.activity_id WHERE a.user_id = $1",
    )
    .bind(user.id)
    .fetch_one(&pool)
    .await
    .expect("queue inbox");
    assert_eq!(inbox, "https://remote.test/inbox", "queued for the author's seeded inbox");

    let me = db::users::UserRow::find_by_id(&pool, user.id)
        .await
        .expect("reload")
        .expect("row");
    assert!(me.ap_actor_id.is_some(), "native-bytescape-ap: provision_ap_actor issued the AP actor");

    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Case 3: at-origin-linked (identity: at-origin, target: at, adapter: linked-bluesky)
// Spec: MUST NOT silently fall back to minted under a real linked identity.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn react_case_at_origin_linked() {
    let Some((pool, state)) = react_harness().await else { return };
    let u = unique();
    let username = format!("capr3_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create user");
    // Minted fallback needs a PDS row; seeded directly (case-1 convention) so
    // the fallback leg itself stays offline-deterministic.
    let did = format!("did:plc:testnative{u}");
    seed_pds_account(&pool, user.id, &did, &username).await;
    db::accounts::LinkedAccountRow::create(
        &pool,
        user.id,
        "bluesky",
        // Per-run unique: this case panics on the confirmed parity gap below,
        // skipping cleanup — a fixed external_id would collide (23505) with
        // uq_linked_accounts_provider_external_id on every rerun.
        &format!("did:plc:linked{u}"),
        "linked.example",
        "tok-abc",
        None,
        Some(chrono::Utc::now() + chrono::Duration::hours(1)),
        // Valid 32-byte secp256k1 raw hex for the DPoP key.
        Some(&"ab".repeat(32)),
        None,
        &json!({ "pds_url": CLOSED_HOST }),
    )
    .await
    .expect("link bluesky");
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

    let subject = format!("at://did:plc:example/app.bsky.feed.post/{u}");
    let (status, body) = post_react(
        &state,
        &token,
        &json!({
            "post_id": subject,
            "source": "bluesky",
            "reaction": "❤️",
            // `baf…` prefix: canonical_cid short-circuits CID resolution —
            // no AppView HTTP, fully offline.
            "cid": "bafyreidqwopsxprkicjbrkk7kqz6xrp2cnit6qm5wu37hpxsl55hv4qaoi",
            "seen_user_reaction": ""
        }),
    )
    .await;
    // The reaction itself must land (200) before the identity assertion, so
    // a failure pinpoints the parity gap rather than dispatch.
    assert_eq!(status, StatusCode::OK, "like-on landed: {body}");

    let row = db::reactions::ReactionRow::find(&pool, &subject, user.id)
        .await
        .expect("reaction row")
        .expect("standing reaction");
    // CONFIRMED PARITY GAP (do not weaken): spec/manifest require the Like to
    // go through the real linked identity; current code logs a warn and
    // stamps the minted identity instead (feed/mod.rs:6131-6137).
    assert_eq!(
        row.metadata["like_identity"],
        json!("linked"),
        "at-origin-linked (capabilities.toml, REACT-001 spec): a Like under a real linked Bluesky \
         identity MUST NOT silently fall back to minted — feed/mod.rs:6131-6137 warns and stamps \
         the minted identity instead; actual like_identity = {:?}",
        row.metadata["like_identity"]
    );

    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Case 4: ap-origin-home-rest (identity: ap-origin, target: ap-social, adapter: Mastodon)
// ---------------------------------------------------------------------------
#[tokio::test]
async fn react_case_ap_origin_home_rest() {
    let Some((pool, state)) = react_harness().await else { return };
    // Scripted local home instance: lookup resolves the URI to "42", then the
    // favourite is dispatched as the real home actor — one reply per
    // connection, so two steps = lookup + favourite (exactly two connections:
    // stub replies close, and the token is fresh so no refresh call).
    let (base, seen, stub) = stub_http_seq(vec![
        StubReply::Respond("HTTP/1.1 200 OK".to_string(), r#"{"id":"42"}"#.to_string()),
        StubReply::Respond(
            "HTTP/1.1 200 OK".to_string(),
            r#"{"id":"42","favourited":true}"#.to_string(),
        ),
    ]);

    let u = unique();
    let username = format!("capr4_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create user");
    db::accounts::LinkedAccountRow::create(
        &pool,
        user.id,
        "mastodon",
        &format!("{username}@home.test"),
        &username,
        "tok-abc",
        None,
        Some(chrono::Utc::now() + chrono::Duration::hours(1)),
        None,
        Some("read write:favourites"),
        &json!({
            "instance": base.clone(),
            "actor_url": format!("https://home.test/@{username}"),
        }),
    )
    .await
    .expect("link mastodon");
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

    // Same-host numeric target: resolve_status_id's deterministic local
    // fallback would mask a broken lookup, so the stubmed lookup must serve
    // the id — asserted below via the captured request heads.
    let target = format!("{base}/users/z/statuses/42");
    let (status, body) = post_react(
        &state,
        &token,
        &json!({
            "post_id": target,
            "source": "mastodon",
            "reaction": "❤️",
            "seen_user_reaction": ""
        }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "like-on landed: {body}");

    let row = db::reactions::ReactionRow::find(&pool, &target, user.id)
        .await
        .expect("reaction row")
        .expect("standing reaction");
    assert_eq!(
        row.metadata["like_identity"],
        json!("home-rest"),
        "ap-origin-home-rest (capabilities.toml): reactions metadata must stamp like_identity=\"home-rest\""
    );
    assert_eq!(
        row.metadata["bluesky_like_rkey"],
        json!("42"),
        "ap-origin-home-rest: resolved home status id recorded in the record-id slot"
    );
    assert_eq!(
        row.metadata["home_status_id"],
        json!("42"),
        "ap-origin-home-rest (capabilities.toml): the resolved status id is stored as home_status_id"
    );
    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    assert_eq!(doc["user_reaction"], json!("❤️"), "server truth: standing");

    // Both connections consumed before the response returned; join the stub
    // thread and inspect the captured heads (head+body concatenated per step).
    let _ = stub.join();
    let cap = seen.lock().clone();
    let lookup_at = cap
        .find("GET /api/v1/statuses/lookup?uri=")
        .unwrap_or_else(|| panic!("lookup dispatched first: {cap:?}"));
    let fav_at = cap
        .find("POST /api/v1/statuses/42/favourite")
        .unwrap_or_else(|| panic!("favourite dispatched: {cap:?}"));
    assert!(lookup_at < fav_at, "resolve before favourite: {cap:?}");
    let fav_head = &cap[fav_at..];
    assert!(
        fav_head.to_lowercase().contains("authorization: bearer tok-abc"),
        "the home token signs the favourite: {fav_head:?}"
    );

    // Clean cutover: the home-REST cohort writes zero AP rows and mints no
    // second identity (case 4 has a linked Mastodon → the AP-target react
    // path returns home-REST before provision_ap_actor, so no mint runs).
    assert_eq!(ap_row_count(&pool, user.id).await, 0, "zero ap_activities rows for this cohort");
    assert_eq!(queue_row_count(&pool, user.id).await, 0, "nothing queued for this cohort");
    let me = db::users::UserRow::find_by_id(&pool, user.id)
        .await
        .expect("reload")
        .expect("row");
    assert!(me.ap_actor_id.is_none(), "no second fediverse identity was minted");

    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Case 5: negative-local-only (identity: multi-identity, target: bytescape)
// Tripwire: BOTH linked accounts point at a closed port — if the negative
// emoji wrongly dispatched a platform call, the connection would be refused
// and the response would be non-200, failing the first assert.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn react_case_negative_local_only() {
    let Some((pool, state)) = react_harness().await else { return };
    let u = unique();
    let username = format!("capr5_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create user");
    db::accounts::LinkedAccountRow::create(
        &pool,
        user.id,
        "mastodon",
        &format!("{username}@closed.test"),
        &username,
        "tok-abc",
        None,
        Some(chrono::Utc::now() + chrono::Duration::hours(1)),
        None,
        Some("read write:favourites"),
        &json!({ "instance": CLOSED_HOST, "actor_url": "https://closed.test/@x" }),
    )
    .await
    .expect("link mastodon");
    db::accounts::LinkedAccountRow::create(
        &pool,
        user.id,
        "bluesky",
        // Per-run unique: uq_linked_accounts_provider_external_id is global,
        // and case 3's panicking run leaves its own row behind.
        &format!("did:plc:linkedneg{u}"),
        "linked.example",
        "tok-abc",
        None,
        Some(chrono::Utc::now() + chrono::Duration::hours(1)),
        Some(&"ab".repeat(32)),
        None,
        &json!({ "pds_url": CLOSED_HOST }),
    )
    .await
    .expect("link bluesky");
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");

    let target = "https://127.0.0.1:1/statuses/9";
    let (status, body) = post_react(
        &state,
        &token,
        &json!({
            "post_id": target,
            "source": "mastodon",
            // NEGATIVE_REACTIONS[0] — local-only by spec.
            "reaction": "😢",
            "seen_user_reaction": ""
        }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "negative reaction must succeed without any platform call (a call would hit the closed port): {body}"
    );

    let row = db::reactions::ReactionRow::find(&pool, target, user.id)
        .await
        .expect("reaction row")
        .expect("the local reaction row itself stands");
    assert_eq!(row.emoji, "😢", "negative-local-only: row stands with the emoji");
    assert!(
        row.metadata.get("like_identity").is_none(),
        "negative-local-only (capabilities.toml): no metadata identity stamp for a local-only reaction"
    );

    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    assert_eq!(doc["user_reaction"], json!("😢"), "server truth: standing");
    assert!(doc["undo_queued"].is_null(), "no federated undo on like-on");

    assert_eq!(ap_row_count(&pool, user.id).await, 0, "no ap_activities row");
    assert_eq!(queue_row_count(&pool, user.id).await, 0, "no queued delivery");
    let me = db::users::UserRow::find_by_id(&pool, user.id)
        .await
        .expect("reload")
        .expect("row");
    assert!(me.ap_actor_id.is_none(), "no identity minted for a local-only reaction");

    cleanup_user(&pool, user.id).await;
}

// ---------------------------------------------------------------------------
// Drift guard: every manifest capability ID is indexed in docs/CAPABILITIES.md,
// and REACT-001's five cases name this suite. Hand-rolled line parser — no TOML
// dev-dependency (workspace lock never checked `name = "toml"`).
// ---------------------------------------------------------------------------
#[test]
fn capabilities_manifest_matches_doc_index() {
    let mut ids: Vec<String> = Vec::new();
    let mut react_keys: Vec<String> = Vec::new();
    let mut react_modules = 0usize;
    let mut in_react = false;

    for line in MANIFEST.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(rest) = t.strip_prefix("id = \"") {
            let id = rest.trim_end_matches('"');
            in_react = id == "REACT-001";
            ids.push(id.to_string());
            continue;
        }
        if !in_react {
            continue;
        }
        if let Some(rest) = t.strip_prefix("key = \"") {
            react_keys.push(rest.trim_end_matches('"').to_string());
        }
        if t.starts_with("test_module = \"capabilities_react_tests\"") {
            react_modules += 1;
        }
    }

    assert!(!ids.is_empty(), "manifest yields capability IDs");
    for id in &ids {
        assert!(
            DOC.contains(id.as_str()),
            "docs/CAPABILITIES.md must index capability {id} (authoritative index, DECISIONS.md:434)"
        );
    }

    let mut expected = vec![
        "negative-local-only",
        "native-bytescape-ap",
        "native-bytescape-at",
        "ap-origin-home-rest",
        "at-origin-linked",
    ];
    let mut got = react_keys.clone();
    expected.sort();
    got.sort();
    assert_eq!(got, expected, "REACT-001 case keys match the exemplar suite");
    assert_eq!(
        react_modules, 5,
        "all five REACT-001 cases name capabilities_react_tests as their test_module"
    );
}
