#![allow(dead_code)]
//! ActivityPub routes — inbox, outbox, actor document, WebFinger, followers.

use axum::{Router, routing::{get, post}};
use crate::AppState;

pub mod types;
pub mod actor;
pub mod signatures;
pub mod webfinger;
pub mod activities;
pub mod ed25519;
pub mod outbox;
pub mod follow_collections;
pub mod inbox;
pub mod delivery;
pub mod nodeinfo;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/@{username}", get(actor::actor_json))
        .route("/@{username}/inbox", post(inbox::receive))
        .route("/@{username}/outbox", get(outbox::get_outbox).post(outbox::post_outbox))
        .route("/@{username}/followers", get(follow_collections::get_followers))
        .route("/@{username}/following", get(follow_collections::get_following))
        .route("/.well-known/webfinger", get(webfinger::webfinger_handler))
        .route("/.well-known/nodeinfo", get(nodeinfo::well_known_nodeinfo))
        .route("/.well-known/did.json", get(instance_did_document))
        .route("/nodeinfo/2.0", get(nodeinfo::nodeinfo))
        .route("/inbox", post(inbox::shared_receive))
}

/// Instance DID document at /.well-known/did.json (BS-312).
/// Returns a did:web document identifying the instance for AT Protocol interop.
async fn instance_did_document(
    axum::extract::State(_state): axum::extract::State<crate::AppState>,
) -> Result<axum::Json<serde_json::Value>, crate::error::AppError> {
    let domain = actor::ap_domain();
    let did_id = format!("did:web:{}", domain);

    let doc = serde_json::json!({
        "@context": ["https://www.w3.org/ns/did/v1"],
        "id": did_id,
        "verificationMethod": [{
            "id": format!("{}#instance-key", did_id),
            "type": "Multikey",
            "controller": did_id,
            "publicKeyMultibase": "zXksExampleKeyMultibasePlaceholder",
        }],
        "service": [
            {
                "id": format!("{}#atproto_pds", did_id),
                "type": "AtprotoPersonalDataServer",
                "serviceEndpoint": format!("https://{}", domain),
            },
            {
                "id": format!("{}#ap_gateway", did_id),
                "type": "ActivityPubGateway",
                "serviceEndpoint": format!("https://{}", domain),
            }
        ]
    });

    Ok(axum::Json(doc))
}
