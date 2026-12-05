//! AT outbound suite (Phase D) — one test per `[[capability.case]]`
//! mounted under `test_module = "capabilities_at_outbound_tests"`.
//!
//! Two outbound seams, both fully local (no live PDS/relay):
//! - crawl ping: `request_crawl_to` pointed at `stub_http` — no production
//!   seam needed (the relay base is an argument);
//! - linked-AT write: `BlueskyApiClient::new(..., pds_url)` pointed at
//!   `stub_http_seq` — the injectable `pds_url` is the seam, asserted as the
//!   real XRPC request (path, DPoP auth, body shape).

use crate::oauth::bluesky::BlueskyApiClient;
use crate::pds::account::request_crawl_to;
use crate::pds::test_support::{stub_http, stub_http_seq, StubReply};

/// POST-001 native seam: the crawl ping reaches the relay with the local
/// hostname. Pure seam test — no DB, so it runs in every environment.
#[tokio::test]
async fn case_at_outbound_crawl_ping() {
    let (base, captured, thread) = stub_http("HTTP/1.1 200 OK", "{}", 1);
    let status = request_crawl_to(&base, "parity.test")
        .await
        .expect("requestCrawl reaches the relay");
    assert_eq!(status, 200, "spec: the relay answers the crawl ping");
    drop(thread);
    let cap = captured.lock().clone();
    assert!(
        cap.starts_with("POST /xrpc/com.atproto.sync.requestCrawl"),
        "crawl ping request line: {cap:?}"
    );
    assert!(cap.contains("hostname"), "crawl ping body names the host: {cap:?}");
    assert!(cap.contains("parity.test"), "crawl ping body carries the hostname: {cap:?}");
}

/// POST-001 at-origin seam: a linked AT identity writes through the external
/// PDS via `create_record` — asserted as the concrete outbound XRPC request
/// against the stubbed PDS (`pds_url` injection, no production seam).
#[tokio::test]
async fn case_at_outbound_linked_create_record() {
    let (base, captured, thread) = stub_http_seq(vec![StubReply::Respond(
        "HTTP/1.1 200 OK".to_string(),
        r#"{"uri":"at://did:plc:parity/app.bsky.feed.post/3kq"}"#.to_string(),
    )]);

    let mut seed = [0u8; 32];
    seed[0] = 7;
    let client = BlueskyApiClient::new("parity-at-jwt", &seed, &base).expect("linked client");

    let uri = client
        .create_record("did:plc:parity", "parity outbound post", &[], None)
        .await
        .expect("create_record");
    assert_eq!(
        uri, "at://did:plc:parity/app.bsky.feed.post/3kq",
        "the external PDS's AT URI is returned to the caller"
    );

    drop(thread);
    let cap = captured.lock().clone();
    let lower = cap.to_lowercase();
    assert!(
        cap.contains("POST /xrpc/com.atproto.repo.createRecord"),
        "linked write goes through createRecord: {cap:?}"
    );
    assert!(
        lower.contains("authorization: dpop "),
        "the linked write is DPoP-bound: {cap:?}"
    );
    assert!(
        lower.contains("\r\ndpop: "),
        "a DPoP proof header accompanies the request: {cap:?}"
    );
    assert!(cap.contains(r#""repo":"did:plc:parity""#), "repo is the linked DID: {cap:?}");
    assert!(
        cap.contains(r#""collection":"app.bsky.feed.post""#),
        "collection is the post collection: {cap:?}"
    );
    assert!(cap.contains("parity outbound post"), "record text ships: {cap:?}");
}
