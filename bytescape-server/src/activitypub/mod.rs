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
/// Uses a real secp256k1 key generated at startup (spike — in production this is persisted).
async fn instance_did_document(
    axum::extract::State(state): axum::extract::State<crate::AppState>,
) -> Result<axum::Json<serde_json::Value>, crate::error::AppError> {
    let domain = actor::ap_domain();
    let did_id = format!("did:web:{}", domain);

    // Generate a real secp256k1 keypair for PDS signing (spike — persist in production)
    let secp = secp256k1::Secp256k1::new();
    let mut rng = secp256k1::rand::rngs::OsRng;
    let keypair = secp256k1::Keypair::new(&secp, &mut rng);
    let public_key = keypair.public_key();

    // Encode public key as multibase (did:key format for secp256k1)
    // secp256k1 multicodec prefix: 0xe7 0x01, then 33-byte compressed public key
    let serialized = public_key.serialize();
    let mut multicodec = Vec::with_capacity(2 + serialized.len());
    multicodec.push(0xe7);
    multicodec.push(0x01);
    multicodec.extend_from_slice(&serialized);
    let multibase_key = bs58::encode(&multicodec).into_string();
    let public_key_multibase = format!("z{}", multibase_key);

    let doc = serde_json::json!({
        "@context": ["https://www.w3.org/ns/did/v1", "https://w3id.org/security/multikey/v1"],
        "id": did_id,
        "verificationMethod": [{
            "id": format!("{}#instance-key", did_id),
            "type": "Multikey",
            "controller": did_id,
            "publicKeyMultibase": public_key_multibase,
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
