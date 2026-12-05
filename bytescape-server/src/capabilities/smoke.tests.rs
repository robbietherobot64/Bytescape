//! Env-gated external smoke suite (Phase D) — mounted under
//! `test_module = "capabilities_smoke_tests"`.
//!
//! Contract:
//! - every case is `#[ignore]` — a plain `cargo test` NEVER touches the
//!   network and these never render as passing;
//! - run with `--ignored`, an absent env var prints a `SMOKE <key>: NOT-RUN`
//!   line and returns early — never a silent pass;
//! - a reachable, contract-conforming endpoint prints the
//!   `SMOKE <key>: PASS` sentinel that `parity_report --smoke-log` consumes
//!   (anything else stays NOT-RUN/FAIL in the report, never pass).
//!
//! Live calls are designed, NOT exercised in Phase D (see
//! `docs/limitations.md`).

/// Smoke: the Mastodon home instance answers its instance endpoint.
#[tokio::test]
#[ignore = "external smoke; needs BYTESCAPE_SMOKE_MASTODON_BASE"]
async fn case_smoke_mastodon_instance() {
    const KEY: &str = "smoke_mastodon_instance";
    let Some(base) = std::env::var("BYTESCAPE_SMOKE_MASTODON_BASE")
        .ok()
        .filter(|v| !v.is_empty())
    else {
        println!("SMOKE {KEY}: NOT-RUN (BYTESCAPE_SMOKE_MASTODON_BASE absent)");
        return;
    };
    let url = format!("{}/api/v2/instance", base.trim_end_matches('/'));
    let body = reqwest::get(&url).await.expect("instance endpoint reachable").text().await.expect("instance body");
    let v: serde_json::Value = serde_json::from_str(&body).expect("instance endpoint returns JSON");
    assert!(v.get("version").is_some(), "spec: instance endpoint reports a version");
    println!("SMOKE {KEY}: PASS");
}

/// Smoke: the Bluesky/AT PDS answers `com.atproto.server.describeServer`.
#[tokio::test]
#[ignore = "external smoke; needs BYTESCAPE_SMOKE_BSKY_PDS"]
async fn case_smoke_bluesky_describe_server() {
    const KEY: &str = "smoke_bluesky_describe_server";
    let Some(base) = std::env::var("BYTESCAPE_SMOKE_BSKY_PDS")
        .ok()
        .filter(|v| !v.is_empty())
    else {
        println!("SMOKE {KEY}: NOT-RUN (BYTESCAPE_SMOKE_BSKY_PDS absent)");
        return;
    };
    let url = format!("{}/xrpc/com.atproto.server.describeServer", base.trim_end_matches('/'));
    let body = reqwest::get(&url).await.expect("describeServer reachable").text().await.expect("describeServer body");
    let v: serde_json::Value =
        serde_json::from_str(&body).expect("describeServer returns JSON");
    assert!(v.is_object(), "spec: describeServer returns a server description object");
    println!("SMOKE {KEY}: PASS");
}

/// Smoke: a federated AP actor document is fetchable with the activity
/// Accept header.
#[tokio::test]
#[ignore = "external smoke; needs BYTESCAPE_SMOKE_AP_ACTOR_URL"]
async fn case_smoke_ap_actor_document() {
    const KEY: &str = "smoke_ap_actor_document";
    let Some(url) = std::env::var("BYTESCAPE_SMOKE_AP_ACTOR_URL")
        .ok()
        .filter(|v| !v.is_empty())
    else {
        println!("SMOKE {KEY}: NOT-RUN (BYTESCAPE_SMOKE_AP_ACTOR_URL absent)");
        return;
    };
    let resp = reqwest::Client::new()
        .get(&url)
        .header(
            "Accept",
            "application/activity+json, application/ld+json",
        )
        .send()
        .await
        .expect("actor document reachable");
    assert!(
        resp.status().is_success(),
        "spec: the actor document fetches with 2xx"
    );
    let v: serde_json::Value = resp.json().await.expect("actor document is JSON");
    assert!(v.get("id").is_some(), "spec: the actor document carries an id");
    println!("SMOKE {KEY}: PASS");
}
