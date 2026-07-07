//! DID document hosting — instance + per-user.

use axum::{
    extract::{Path, State},
    Json,
};
use serde_json::{json, Value};
use std::sync::Arc;

use crate::AppState;
use crate::pds::account::{PdsAccount, encode_public_key_multibase};

/// Instance DID document at /.well-known/did.json
/// Uses a persisted instance signing key (stored in pds_accounts with reserved handle "_instance").
pub async fn instance_did_document(
    State(state): State<AppState>,
) -> Result<Json<Value>, crate::error::AppError> {
    let domain = state.config.domain.clone();
    let did_id = format!("did:web:{}", domain);

    // Load or create the instance account (persists the signing key)
    let account = match PdsAccount::load_by_handle(&state.db, "_instance").await {
        Ok(Some(a)) => a,
        Ok(None) => {
            PdsAccount::create(&state.db, "_instance", &domain)
                .await
                .map_err(|e| crate::error::AppError::Internal(format!("Failed to create instance account: {e}")))?
        }
        Err(e) => return Err(crate::error::AppError::Internal(format!("Failed to load instance account: {e}"))),
    };

    let public_key_multibase = encode_public_key_multibase(&account.keypair);

    let doc = json!({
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

    Ok(Json(doc))
}

/// Per-user DID document at /{handle}.{domain}/.well-known/did.json
pub async fn user_did_document(
    State(state): State<AppState>,
    Path(path): Path<String>,
) -> Result<Json<Value>, crate::error::AppError> {
    let domain = state.config.domain.clone();
    let did_id = format!("did:web:{}", path);

    // Extract handle from the path (e.g. "alice.bytescape.social" → "alice")
    let handle = path
        .strip_suffix(&format!(".{}", domain))
        .unwrap_or(&path);

    let account = PdsAccount::load_by_handle(&state.db, handle)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Failed to load account: {e}")))?
        .ok_or_else(|| crate::error::AppError::NotFound("Account not found".into()))?;

    let public_key_multibase = encode_public_key_multibase(&account.keypair);

    let doc = json!({
        "@context": ["https://www.w3.org/ns/did/v1", "https://w3id.org/security/multikey/v1"],
        "id": did_id,
        "verificationMethod": [{
            "id": format!("{}#signing-key", did_id),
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

    Ok(Json(doc))
}