//! AP S2S outbound suite (Phase D) — one test per `[[capability.case]]`
//! mounted under `test_module = "capabilities_ap_outbound_tests"`.
//!
//! Drives the real delivery worker end-to-end: a seeded `Create` activity is
//! claimed by `process_due`, signed with the local actor's key, and captured
//! at the `DeliverySender` seam. Assertions prove the outbound contract —
//! verbatim payload, host/path derivation, digest coverage, and a Signature
//! header that verifies under the actor's *published* key. Remote acceptance
//! of that key is NOT proven here (offline crypto proof only — see
//! `docs/limitations.md`).

use axum::http::{HeaderMap, HeaderValue};
use chrono::Utc;
use serde_json::{json, Value};

use crate::ap::http_sig::{digest_header, prepare_verify, verify_signature};
use crate::ap::testutil::{make_local_actor, unique};
use crate::capabilities::harness::{cleanup, deliver_one, harness};

#[tokio::test]
async fn case_ap_outbound_delivery_signed() {
    let Some(pool) = harness().await else {
        return;
    };

    let actor = make_local_actor(&pool, "parity.test").await;
    let suffix = unique();
    let inbox = format!("https://remote.test/inbox/x/{suffix}");
    let activity_id = format!("{}/activities/x/{suffix}", actor.actor_id);
    let payload = json!({
        "id": activity_id.clone(),
        "type": "Create",
        "actor": actor.actor_id.clone(),
        "object": { "type": "Note", "content": "parity outbound body" },
    });

    let posts = deliver_one(
        &pool,
        "parity-test",
        &suffix,
        &inbox,
        &actor.actor_id,
        payload.clone(),
    )
    .await;

    let (status,): (String,) =
        sqlx::query_as("SELECT status FROM ap_delivery_queue WHERE activity_id = $1")
            .bind(&activity_id)
            .fetch_one(&pool)
            .await
            .expect("queue row survives for audit");
    cleanup(&pool, &suffix).await;

    assert_eq!(
        status, "delivered",
        "a recorded (captured) send counts as delivered in the queue"
    );
    assert_eq!(posts.len(), 1, "exactly one outbound post per queued row");
    let post = &posts[0];

    // Addressing derives from the inbox URL.
    assert_eq!(post.inbox_url, inbox, "post targets the queued inbox");
    assert_eq!(post.host, "remote.test", "host header is the inbox host");
    assert_eq!(
        post.path_and_query,
        format!("/inbox/x/{suffix}"),
        "request-target is the inbox path"
    );

    // Payload ships verbatim — the worker serializes the stored activity.
    let body: Value = serde_json::from_slice(&post.body).expect("outbound body is JSON");
    assert_eq!(body, payload, "the queued payload is delivered byte-identical");
    assert_eq!(body["type"], "Create", "activity type: spec expects Create");
    assert_eq!(body["actor"], actor.actor_id, "activity actor is the local actor");
    assert_eq!(
        body["object"]["type"], "Note",
        "spec: outbound Create carries a Note object"
    );

    // Digest covers the exact body.
    assert_eq!(
        post.digest,
        digest_header(&post.body),
        "Digest header covers the transmitted body"
    );

    // Signature header verifies under the actor's PUBLISHED key (local crypto
    // proof; remote servers accepting this key is unproven — limitations doc).
    let mut headers = HeaderMap::new();
    headers.insert("host", HeaderValue::from_str(&post.host).expect("host hv"));
    headers.insert("date", HeaderValue::from_str(&post.date).expect("date hv"));
    headers.insert(
        "digest",
        HeaderValue::from_str(&post.digest).expect("digest hv"),
    );
    headers.insert(
        "signature",
        HeaderValue::from_str(&post.signature).expect("signature hv"),
    );
    let prepared = prepare_verify("POST", &post.path_and_query, &headers, &post.body, Utc::now())
        .expect("prepare_verify accepts the recorded headers");
    assert_eq!(
        prepared.key_id,
        format!("{}#main-key", actor.actor_id),
        "Signature keyId is the actor's main key"
    );
    // `TestLocalActor.user` predates `set_ap_actor`, so re-fetch the row to
    // read the PUBLISHED key (`find_by_ap_actor_id` requires `ap_enabled`).
    let actor_row = crate::db::users::UserRow::find_by_ap_actor_id(&pool, &actor.actor_id)
        .await
        .expect("actor row query")
        .expect("the AP-enabled actor row exists");
    verify_signature(
        &prepared.signing_string,
        &prepared.signature,
        actor_row
            .ap_public_key_pem
            .as_deref()
            .expect("local actor has a published public key"),
    )
    .expect("the outbound signature verifies under the actor's published key");
}
