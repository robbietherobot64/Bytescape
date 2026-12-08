//! Provider contract suite (Phase D) — Mastodon home-REST outbound seam,
//! mounted under `test_module = "capabilities_provider_contract_tests"`.
//!
//! The production functions (`favourite_status`, `lookup_status_id`,
//! `resolve_status_id`) are exercised against `crate::pds::test_support`'s
//! local stub HTTP server (the `oauth::mastodon` module's own `stub_http_seq`
//! is private to its `mod tests`), and the CAPTURED wire requests are the
//! contract: method+path, Bearer auth, host, and response sequencing —
//! mirroring `mastodon.rs`'s own precedent
//! (`assert!(head.contains("POST /api/v1/statuses/1/favourite"))`).

use crate::oauth::mastodon::{favourite_status, lookup_status_id, resolve_status_id};
use crate::pds::test_support::{stub_http_seq, StubReply};

/// RESP-001 favourite contract: the outbound home-REST call is exactly
/// `POST /api/v1/statuses/{id}/favourite` with `Authorization: Bearer` to the
/// instance host.
#[tokio::test]
async fn case_mastodon_favourite_contract() {
    let (base, captured, thread) = stub_http_seq(vec![StubReply::Respond(
        "HTTP/1.1 200 OK".to_string(),
        r#"{"id":"42","favourited":true}"#.to_string(),
    )]);

    let client = reqwest::Client::new();
    let status = favourite_status(&client, &base, "parity-token", "42")
        .await
        .expect("favourite succeeds");
    assert_eq!(
        status["favourited"], true,
        "spec: the home instance reports the favourite"
    );

    drop(thread);
    let cap = captured.lock().clone();
    assert!(
        cap.starts_with("POST /api/v1/statuses/42/favourite"),
        "favourite request line: {cap:?}"
    );
    assert!(
        cap.contains("authorization: Bearer parity-token"),
        "favourite is Bearer-authenticated: {cap:?}"
    );
    // reqwest uses origin-form: the instance host rides in `host:`, not the
    // request line.
    let host = base.trim_start_matches("http://");
    assert!(
        cap.contains(&format!("\r\nhost: {host}")),
        "favourite targets the instance host: {cap:?}"
    );
}

/// RESP-001 lookup contract: `GET /api/v1/statuses/lookup?uri=…` with Bearer
/// auth resolves the URI to the home-local id.
#[tokio::test]
async fn case_mastodon_lookup_contract() {
    let (base, captured, thread) = stub_http_seq(vec![StubReply::Respond(
        "HTTP/1.1 200 OK".to_string(),
        r#"{"id":"42"}"#.to_string(),
    )]);

    let client = reqwest::Client::new();
    let id = lookup_status_id(&client, &base, "parity-token", "https://origin.test/@u/9")
        .await
        .expect("lookup succeeds");
    assert_eq!(id, "42", "spec: the lookup returns the home-local status id");

    drop(thread);
    let cap = captured.lock().clone();
    assert!(
        cap.starts_with("GET /api/v1/statuses/lookup?uri="),
        "lookup request line: {cap:?}"
    );
    assert!(
        cap.contains("origin.test%2F%40u%2F9"),
        "the remote URI is query-encoded: {cap:?}"
    );
    assert!(
        cap.contains("authorization: Bearer parity-token"),
        "lookup is Bearer-authenticated: {cap:?}"
    );
}

/// RESP-001 resolve contract: lookup first, search fallback when lookup is
/// gone (404) — exactly two calls consumed, in order, and the searched id is
/// the one returned (no loose-match guessing: the stub echoes the URI).
#[tokio::test]
async fn case_mastodon_resolve_contract() {
    let (base, captured, thread) = stub_http_seq(vec![
        StubReply::Respond(
            "HTTP/1.1 404 Not Found".to_string(),
            "{}".to_string(),
        ),
        StubReply::Respond(
            "HTTP/1.1 200 OK".to_string(),
            r#"{"statuses":[{"uri":"https://origin.test/@u/9","id":"43"}]}"#.to_string(),
        ),
    ]);

    let client = reqwest::Client::new();
    let id = resolve_status_id(&client, &base, "parity-token", "https://origin.test/@u/9")
        .await
        .expect("resolve succeeds via search fallback");
    assert_eq!(id, "43", "spec: the fallback path returns the search-resolved id");

    drop(thread);
    let cap = captured.lock().clone();
    let lookup_pos = cap
        .find("GET /api/v1/statuses/lookup?uri=")
        .expect("first attempt is the lookup endpoint");
    let search_pos = cap
        .find("GET /api/v2/search?q=")
        .expect("404 lookup falls back to search");
    assert!(lookup_pos < search_pos, "sequencing: lookup before search: {cap:?}");
    assert!(
        cap[search_pos..].contains("resolve=true"),
        "search resolves the remote status: {cap:?}"
    );
}
