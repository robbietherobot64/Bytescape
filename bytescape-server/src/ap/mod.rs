//! ActivityPub actor issuance & federation (Phase A).
//!
//! Every Bytescape account is a dual-protocol citizen: an AT Protocol identity
//! (did:web / did:plc, Ed25519) **and** an ActivityPub actor (RSA, for
//! HTTP-signatures), cross-linked via `alsoKnownAs`.
//!
//! Phase A scope (behind `AP_ACTORS_ENABLED`):
//! - [`keys`]: per-user RSA keypair generation + at-rest encryption
//! - [`webfinger`]: `/.well-known/webfinger` discovery
//! - [`actor`]: actor documents + canonical/alias id reconciliation (reclaim)
//!
//! This module is **additive**: nothing here is called by the AT surface. With
//! the flag off, no AP route is registered and the shipped app is unchanged.

pub mod actor;
pub mod backfill;
pub mod follow_feed;
pub mod http_sig;
pub mod ingest;
pub mod issue;
pub mod keys;
pub mod webfinger;

use axum::{routing::get, Router};

use crate::AppState;

/// Mount the AP routes. Registration is unconditional at the router level (so
/// paths are defined), but every handler checks `AP_ACTORS_ENABLED` and returns
/// 404 when disabled — the shipped app behaves exactly as before when the flag
/// is off. This keeps the bail seam simple: one flag, no route-patching.
pub fn routes() -> Router<AppState> {
    Router::new()
        // Canonical actor document + alias reconciliation (reclaim).
        .route("/@{username}", get(actor::actor_document))
        .route("/users/{username}", get(actor::alias_redirect))
        .route("/actors/{username}", get(actor::alias_redirect))
        // Discovery.
        .route("/.well-known/webfinger", get(webfinger::webfinger))
        .route("/.well-known/nodeinfo", get(webfinger::nodeinfo_pointer))
        .route("/nodeinfo/2.0", get(webfinger::nodeinfo))
        // Self-serve issuance (signed-in user mints/reclaims their own actor).
        .route("/api/ap/issue", get(issue::issue_self).post(issue::issue_self))
}

/// Is the AP actor surface enabled? Reads the feature flag from the
/// environment. `AP_ACTORS_ENABLED=true` turns issuance/serving on.
pub fn ap_actors_enabled() -> bool {
    std::env::var("AP_ACTORS_ENABLED").map(|v| v.eq_ignore_ascii_case("true")) == Ok(true)
}

/// Is AP feed ingestion enabled? Reads the feature flag from the
/// environment. `AP_INGEST_ENABLED=true` turns the Note/Story → `appview_*`
/// mappers on; with the flag off every ingest entry point is a no-op and the
/// shipped AT feed is unchanged.
pub fn ap_ingest_enabled() -> bool {
    std::env::var("AP_INGEST_ENABLED").map(|v| v.eq_ignore_ascii_case("true")) == Ok(true)
}
