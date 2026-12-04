//! VOTE-001 parity suite — Phase C capability-parity testing.
//!
//! Exercises `POST /api/groups/vote` (the one `VOTE-001` case in
//! `capabilities.toml`: `multi-identity` × `ap-community`, adapter Mastodon)
//! against spec-expected behavior: any identity context voting in an AP group
//! gets an AP actor provisioned (gate permitting), the vote federates as that
//! identity, and count stamps + idempotency follow the vote state machine.
//!
//! Assertions encode the manifest `expectation` — never observed behavior:
//! `provision_ap_actor` mints unconditionally (VOTE-001), so the
//! Mastodon-linked context gets a local AP actor at vote time and its Like
//! federates under that verifiable local identity — never the home actor,
//! whose emission path is undeliverable (`bec3c3f7`, 91 stuck deliveries).
//! `ui_vote_state` (`ap/bridge.rs`) keys standing votes on the minted actor
//! (home-actor fallback only for pre-provision legacy rows), so `my_vote`
//! lights for every identity context.

use axum::body::{to_bytes, Body};
use axum::http::{HeaderMap, HeaderValue, Request, StatusCode};
use axum::Router;
use chrono::Utc;
use serde_json::json;
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::ap::http_sig::{digest_header, prepare_verify, verify_signature};
use crate::ap::store::AS_PUBLIC;
use crate::ap::testutil::{
    connect_pool, due_rows_lock, enable_ap_flags, make_signer, seed_remote_actor, unique,
};
use crate::auth;
use crate::capabilities::harness::RecordingSender;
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
async fn vote_harness() -> (PgPool, AppState) {
    // Provision gate is a process-global env var; set once, idempotent.
    enable_ap_flags();
    let Some(pool) = connect_pool().await else {
        panic!(
            "VOTE-001 parity suite requires DATABASE_URL to a live Postgres — \
             refusing to skip (no silent green)"
        );
    };
    let Ok(mut config) = crate::config::AppConfig::from_env() else {
        panic!(
            "VOTE-001 parity suite requires a complete AppConfig \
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

/// POST /api/groups/vote through the real route; returns (status, body).
async fn post_vote(
    state: &AppState,
    token: &str,
    body: &serde_json::Value,
) -> (StatusCode, String) {
    let app = Router::new()
        .merge(crate::api::groups::routes())
        .with_state(state.clone());
    let request = Request::builder()
        .method("POST")
        .uri("/api/groups/vote")
        .header("Authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(body).unwrap()))
        .expect("vote request");
    let response = ServiceExt::oneshot(app, request)
        .await
        .expect("vote response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("vote body");
    (status, String::from_utf8_lossy(&bytes).to_string())
}

/// Seed an AP group (`ap_groups`, migration 097) and one of its posts
/// (`appview_posts.group_actor_id`) so the vote's count transition lands on a
/// real row and the audience includes the community — mirrors the
/// `groups.rs:1490` / `feed/mod.rs:6645` test precedent. Per-run unique.
async fn seed_group_post(pool: &PgPool, u: &str) -> (String, String) {
    let group = format!("https://lemmy.test/c/capg{u}");
    sqlx::query("INSERT INTO ap_groups (actor_id, name, instance) VALUES ($1, $2, 'lemmy.test')")
        .bind(&group)
        .bind(format!("g{u}"))
        .execute(pool)
        .await
        .expect("seed ap_groups row");
    let post = format!("https://lemmy.test/post/capg{u}");
    sqlx::query(
        "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at, \
           group_actor_id, upvote_count, downvote_count) \
         VALUES ($1, $1, 'did:plc:capauthor', 'author.lemmy.test', 'capvoted post', now(), $2, 0, 0)",
    )
    .bind(&post)
    .bind(&group)
    .execute(pool)
    .await
    .expect("seed appview_posts row");
    (group, post)
}

async fn like_row_count(pool: &PgPool, object_uri: &str) -> i64 {
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ap_activities \
         WHERE activity_type = 'Like' AND object_id = $1 AND undone_at IS NULL",
    )
    .bind(object_uri)
    .fetch_one(pool)
    .await
    .expect("like row count");
    n
}

async fn cleanup_user(pool: &PgPool, user_id: Uuid) {
    let _ = sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(pool)
        .await;
}

async fn cleanup_group_post(pool: &PgPool, group: &str, post: &str) {
    let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
        .bind(post)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM ap_groups WHERE actor_id = $1")
        .bind(group)
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM ap_activities WHERE object_id = $1")
        .bind(post)
        .execute(pool)
        .await;
}

// ---------------------------------------------------------------------------
// Case (native identity context): AP-enabled native user votes on an AP group
// post — provisioned actor, federated Like, count stamp + idempotent repeat.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn vote_case_native_ap_community() {
    let (pool, state) = vote_harness().await;
    let u = unique();
    let username = format!("capv1_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create native user");
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");
    let (_group, post) = seed_group_post(&pool, &u).await;

    let (status, body) = post_vote(
        &state,
        &token,
        &json!({ "post_uri": post, "vote": "up" }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "VOTE-001 (capabilities.toml): an AP-enabled identity voting in an AP \
         group must be provisioned and land the vote — spec expects 200: {body}"
    );

    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON vote response");
    assert_eq!(
        doc["my_vote"], json!("up"),
        "VOTE-001: standing vote reported back (vote state machine)"
    );
    assert_eq!(
        doc["federated"], json!(true),
        "VOTE-001: a fresh upvote dispatches the Like (federated=true)"
    );
    assert_eq!(
        doc["upvotes"], json!(1),
        "VOTE-001 (capabilities.toml): count stamp — fresh up raises upvote_count 0 -> 1"
    );
    assert_eq!(doc["downvotes"], json!(0), "downvotes untouched");

    // Observable federation evidence: a standing Like activity on this object.
    assert_eq!(
        like_row_count(&pool, &post).await,
        1,
        "VOTE-001: exactly one non-undone Like stored for the object"
    );

    // Idempotency: re-sending the standing vote must not re-dispatch or
    // inflate counts — the response reports standing state with
    // federated=false (groups.rs vote state machine).
    let (status2, body2) = post_vote(
        &state,
        &token,
        &json!({ "post_uri": post, "vote": "up" }),
    )
    .await;
    assert_eq!(status2, StatusCode::OK, "idempotent repeat: {body2}");
    let doc2: serde_json::Value = serde_json::from_str(&body2).expect("JSON vote response");
    assert_eq!(doc2["my_vote"], json!("up"), "standing vote still reported");
    assert_eq!(
        doc2["federated"], json!(false),
        "VOTE-001: re-sending the standing vote is a no-op — no re-dispatch"
    );
    assert_eq!(
        doc2["upvotes"], json!(1),
        "VOTE-001: idempotent repeat must not inflate upvote_count"
    );
    assert_eq!(
        like_row_count(&pool, &post).await,
        1,
        "VOTE-001: no duplicate Like activity on the repeat"
    );

    cleanup_user(&pool, user.id).await;
    cleanup_group_post(&pool, &_group, &post).await;
}

// ---------------------------------------------------------------------------
// Case (Mastodon-linked identity context, adapter Mastodon — the manifest's
// multi-identity × ap-community case): the spec expects the same 200 + my_vote
// for EVERY identity context ("any identity context votes as the AP
// identity"), and VOTE-001's provision is unconditional — so the vote mints a
// local AP actor for the Mastodon-linked user and the stored Like must carry
// that verifiable local actor, never the home-instance actor (whose emission
// is undeliverable: bec3c3f7's 91 stuck deliveries). RED→GREEN: this case
// failed pre-fix (home-actor keying); it now pins the mint + local keying.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn vote_case_mastodon_linked_identity() {
    let (pool, state) = vote_harness().await;
    let u = unique();
    let username = format!("capv2_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create native user");
    db::accounts::LinkedAccountRow::create(
        &pool,
        user.id,
        "mastodon",
        &format!("capv2{u}@mastodon.test"),
        &format!("capv2_{u}"),
        "tok-abc",
        None,
        None,
        None,
        None,
        &json!({ "instance": "mastodon.test" }),
    )
    .await
    .expect("link mastodon");
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");
    let (_group, post) = seed_group_post(&pool, &u).await;

    let (status, body) = post_vote(
        &state,
        &token,
        &json!({ "post_uri": post, "vote": "up" }),
    )
    .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "VOTE-001 (capabilities.toml, multi-identity × ap-community): \"any \
         user voting in an AP group has an AP actor provisioned (gate \
         permitting) and the vote federates\" — a Mastodon-linked identity \
         must vote successfully: {body}"
    );

    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON vote response");
    assert_eq!(
        doc["my_vote"], json!("up"),
        "VOTE-001 (capabilities.toml): the standing vote must be reported for \
         every identity context — ui_vote_state keys on the actor resolved \
         for the user (minted local actor post-provision)"
    );
    assert_eq!(
        doc["federated"], json!(true),
        "VOTE-001: a fresh upvote dispatches the Like (federated=true)"
    );
    assert_eq!(
        doc["upvotes"], json!(1),
        "VOTE-001: count stamp — fresh up raises upvote_count 0 -> 1"
    );
    assert_eq!(
        like_row_count(&pool, &post).await,
        1,
        "VOTE-001: exactly one non-undone Like stored for the object"
    );

    // VOTE-001's provision mints unconditionally: the Mastodon-linked user
    // gets a local AP actor at vote time, and the stored Like carries that
    // verifiable local identity — never the home-instance actor (whose
    // emission path cannot sign for our origin: bec3c3f7).
    let (ap_actor_id,): (Option<String>,) =
        sqlx::query_as("SELECT ap_actor_id FROM users WHERE id = $1")
            .bind(user.id)
            .fetch_one(&pool)
            .await
            .expect("user row");
    let ap_actor_id = ap_actor_id.unwrap_or_else(|| {
        panic!("VOTE-001: provision_ap_actor must mint a local AP actor for a Mastodon-linked voter")
    });
    let (like_actor,): (String,) = sqlx::query_as(
        "SELECT actor_id FROM ap_activities \
         WHERE activity_type = 'Like' AND object_id = $1 AND undone_at IS NULL \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind(&post)
    .fetch_one(&pool)
    .await
    .expect("stored Like actor");
    assert_eq!(
        like_actor, ap_actor_id,
        "VOTE-001: the federated Like must be authored by the minted local \
         AP actor (users.ap_actor_id), not the home-instance actor"
    );
    assert!(
        like_actor.contains(&state.config.domain),
        "VOTE-001: stored Like actor is local to this deployment (domain = \
         config.domain): {like_actor}"
    );
    assert!(
        !like_actor.contains("mastodon.test"),
        "VOTE-001: stored Like actor must NOT be the home-instance identity \
         (undeliverable emission, bec3c3f7): {like_actor}"
    );

    cleanup_user(&pool, user.id).await;
    cleanup_group_post(&pool, &_group, &post).await;
}

// ---------------------------------------------------------------------------
// Delivery-semantics harness: intercept the outbound Like for THIS vote at
// the `DeliverySender` seam ([`RecordingSender`] — every send is captured,
// zero network POSTs leave the process) and print/assert the full request
// shape: method (proven via the Signature signing string), inbox URL,
// addressing fields (to/cc), and Signature header presence + offline
// verification under the minted actor's PUBLISHED key. Drives the real
// worker (`process_due`) exactly as production does.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn vote_outbound_like_request_shape() {
    let (pool, state) = vote_harness().await;
    let u = unique();
    let username = format!("capv3_{u}");
    let user = db::users::UserRow::create_active(&pool, &username, "", "x", "x")
        .await
        .expect("create native user");
    let token = auth::create_token(user.id, &username, &state.config.jwt_secret).expect("token");
    let (group, post) = seed_group_post(&pool, &u).await;

    // Deterministic offline audience: the community resolves via the seeded
    // `ap_remote_actors` cache (no network); the post's author hint
    // (`did:plc:capauthor`) has no resolvable inbox and the Public/follower
    // collections are never delivery targets — exactly one queue row: the
    // group's inbox.
    let group_signer = make_signer(&group);
    let group_inbox = format!("https://remote.test/groups/{u}/inbox");
    seed_remote_actor(&pool, &group_signer, &group_inbox, None).await;

    // Hold the global delivery-worker lock across seed -> vote -> drain so no
    // sibling suite's `process_due` pass claims our row mid-test.
    let _lease = due_rows_lock().lock().await;

    let (status, body) = post_vote(
        &state,
        &token,
        &json!({ "post_uri": post, "vote": "up" }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "vote lands: {body}");
    let doc: serde_json::Value = serde_json::from_str(&body).expect("JSON vote response");
    assert_eq!(
        doc["federated"], json!(true),
        "VOTE-001: a fresh upvote dispatches the Like (federated=true)"
    );

    let (ap_actor_id,): (Option<String>,) =
        sqlx::query_as("SELECT ap_actor_id FROM users WHERE id = $1")
            .bind(user.id)
            .fetch_one(&pool)
            .await
            .expect("user row");
    let ap_actor_id = ap_actor_id.unwrap_or_else(|| {
        panic!("VOTE-001: provision must mint the local AP actor that signs the outbound Like")
    });

    // Drain the queue through the real worker with a recording sender — the
    // transport seam: no request leaves the process.
    let sender = RecordingSender::new();
    let processed = crate::ap::delivery::process_due(&pool, &state.config.jwt_secret, &sender)
        .await
        .expect("process_due drains");

    // Sibling suites may enqueue rows without the lock; the pass claims them
    // too — keep only the post whose body IS this vote's Like.
    let mine: Vec<_> = sender
        .take()
        .into_iter()
        .filter(|p| {
            serde_json::from_slice::<serde_json::Value>(&p.body)
                .is_ok_and(|b| b["type"] == "Like" && b["object"] == post.as_str())
        })
        .collect();
    assert_eq!(
        mine.len(),
        1,
        "harness: exactly one outbound post for this vote's Like \
         (worker pass saw {processed} due row(s))"
    );
    let outbound = &mine[0];

    // Inbox URL: exactly the seeded community inbox.
    assert_eq!(
        outbound.inbox_url, group_inbox,
        "harness: outbound Like targets the seeded community inbox"
    );
    assert_eq!(outbound.host, "remote.test", "Host header is the inbox host");
    assert_eq!(
        outbound.path_and_query,
        format!("/groups/{u}/inbox"),
        "request-target is the inbox path"
    );

    // Payload: a Like authored by the minted LOCAL AP actor (VOTE-001) over
    // the voted object, addressed to the community.
    let sent: serde_json::Value = serde_json::from_slice(&outbound.body).expect("outbound body is JSON");
    assert_eq!(sent["type"], json!("Like"), "activity type: spec expects Like");
    assert_eq!(
        sent["actor"],
        json!(ap_actor_id),
        "harness: the Like is authored by the minted local AP actor (not the home actor)"
    );
    assert_eq!(
        sent["object"],
        json!(post),
        "harness: Like targets the voted object"
    );
    let to: Vec<String> = sent["to"]
        .as_array()
        .expect("to array")
        .iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect();
    assert!(
        to.contains(&group),
        "harness: to contains the community actor — {to:?}"
    );
    let cc: Vec<&str> = sent["cc"]
        .as_array()
        .expect("cc array")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(
        cc.contains(&AS_PUBLIC),
        "harness: cc carries as:Public — {cc:?}"
    );
    assert!(
        cc.iter().any(|c| c.ends_with("/followers")),
        "harness: cc carries the follower collection — {cc:?}"
    );

    // Digest covers the exact transmitted bytes.
    assert_eq!(
        outbound.digest,
        digest_header(&outbound.body),
        "Digest covers the body"
    );

    // Signature header presence + method proof: `prepare_verify` rebuilds the
    // signing string from `(request-target) POST <path>` — verification
    // succeeds only if the worker signed a POST to this exact request-target.
    assert!(
        outbound.signature.contains("keyId="),
        "Signature header present (keyId= param)"
    );
    assert!(!outbound.date.is_empty(), "Date header present");
    let mut headers = HeaderMap::new();
    headers.insert("host", HeaderValue::from_str(&outbound.host).expect("host hv"));
    headers.insert("date", HeaderValue::from_str(&outbound.date).expect("date hv"));
    headers.insert(
        "digest",
        HeaderValue::from_str(&outbound.digest).expect("digest hv"),
    );
    headers.insert(
        "signature",
        HeaderValue::from_str(&outbound.signature).expect("signature hv"),
    );
    let prepared = prepare_verify(
        "POST",
        &outbound.path_and_query,
        &headers,
        &outbound.body,
        Utc::now(),
    )
    .expect("prepare_verify accepts the captured headers");
    assert_eq!(
        prepared.key_id,
        format!("{ap_actor_id}#main-key"),
        "Signature keyId is the minted actor's main key"
    );
    let actor_row = crate::db::users::UserRow::find_by_ap_actor_id(&pool, &ap_actor_id)
        .await
        .expect("actor row query")
        .expect("the AP-enabled actor row exists");
    verify_signature(
        &prepared.signing_string,
        &prepared.signature,
        actor_row
            .ap_public_key_pem
            .as_deref()
            .expect("minted actor has a published public key"),
    )
    .expect("the captured signature verifies under the minted actor's published key");

    // A recorded capture counts as delivered at the queue seam.
    let (qstatus,): (String,) = sqlx::query_as(
        "SELECT status FROM ap_delivery_queue WHERE activity_id IN \
         (SELECT id FROM ap_activities WHERE object_id = $1)",
    )
    .bind(&post)
    .fetch_one(&pool)
    .await
    .expect("queue row for this vote's Like");
    assert_eq!(qstatus, "delivered", "a recorded capture counts as delivered");

    // The verbatim request shape, printed for the owner-readable report.
    println!("--- intercepted outbound Like (zero network sends) ---");
    println!(
        "method:    {}",
        prepared
            .signing_string
            .lines()
            .next()
            .expect("(request-target) line")
    );
    println!("inbox_url: {}", outbound.inbox_url);
    println!("host:      {}", outbound.host);
    println!("target:    {}", outbound.path_and_query);
    println!("to:        {to:?}");
    println!("cc:        {cc:?}");
    println!("actor:     {}", sent["actor"]);
    println!("object:    {}", sent["object"]);
    println!(
        "date:      {}",
        outbound.date
    );
    println!("digest:    {}", outbound.digest);
    println!(
        "signature: {}… ({} chars)",
        &outbound.signature[..outbound.signature.len().min(48)],
        outbound.signature.len()
    );
    println!("keyId:     {}", prepared.key_id);
    println!("--- end intercepted request ---");

    cleanup_user(&pool, user.id).await;
    cleanup_group_post(&pool, &group, &post).await;
    let _ = sqlx::query("DELETE FROM ap_remote_actors WHERE actor_id = $1")
        .bind(&group)
        .execute(&pool)
        .await;
}

// ---------------------------------------------------------------------------
// Drift guard: VOTE-001's case is bound to this suite in the manifest, carries
// no residual skip, and the capability stays indexed in docs/CAPABILITIES.md.
// Hand-rolled line parser — no TOML dev-dependency (workspace lock never
// checked `name = "toml"`), same convention as the REACT exemplar.
// ---------------------------------------------------------------------------
#[test]
fn capabilities_vote_manifest_binding() {
    let mut lines = MANIFEST.lines();
    let block: Vec<&str> = lines
        .by_ref()
        .skip_while(|l| l.trim() != "id = \"VOTE-001\"")
        .skip(1) // consume the id line itself — take_while must not see it
        .take_while(|l| !l.trim().starts_with("id = \""))
        .collect();
    assert!(
        !block.is_empty(),
        "manifest yields the VOTE-001 capability block"
    );
    assert!(
        block
            .iter()
            .any(|l| l.trim() == "test_module = \"capabilities_vote_tests\""),
        "VOTE-001 cases name capabilities_vote_tests as their test_module"
    );
    assert!(
        block.iter().all(|l| {
            !l.trim().starts_with("skip_reason = \"") || l.trim() == "skip_reason = \"\""
        }),
        "VOTE-001 has no residual skip_reason once its suite exists"
    );
    assert!(
        DOC.contains("VOTE-001"),
        "docs/CAPABILITIES.md must index capability VOTE-001 (authoritative index, DECISIONS.md:434)"
    );
}
