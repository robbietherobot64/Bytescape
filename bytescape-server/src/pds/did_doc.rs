//! DID document hosting — instance + per-user.
//! Also serves /.well-known/atproto-did for AT Protocol handle resolution.

use axum::{
    extract::{Path, State},
    Json,
};
use axum::response::IntoResponse;
use serde_json::{json, Value};
use std::sync::Arc;

use crate::AppState;
use crate::pds::account::{PdsAccount, encode_public_key_multibase};

/// Instance DID document at /.well-known/did.json
/// Uses a persisted instance signing key (stored in pds_accounts with reserved handle "_instance").
/// On wildcard subdomains, serves the per-user DID document based on Host header.
pub async fn instance_did_document(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<Json<Value>, crate::error::AppError> {
    let domain = state.config.domain.clone();

    // Check Host header for subdomain
    let host = headers.get("host").and_then(|h| h.to_str().ok()).unwrap_or(&domain);
    let host = host.split(':').next().unwrap_or(host); // strip port

    // If on a subdomain, serve the user's DID document
    if host != domain {
        let handle = host
            .strip_suffix(&format!(".{}", domain))
            .unwrap_or(host);

        if let Ok(Some(account)) = PdsAccount::load_by_handle(&state.db, handle).await {
            let did_id = account.did.clone();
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
            return Ok(Json(doc));
        }
        // Fall through to instance if user not found
    }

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

/// GET /.well-known/atproto-did — AT Protocol handle resolution.
/// Reads the Host header to determine which handle is being resolved.
/// On main domain: returns instance DID.
/// On wildcard subdomain (e.g. lovingisliving.bytescape.social): returns that user's DID.
pub async fn atproto_did_instance(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Result<axum::response::Response, crate::error::AppError> {
    let domain = state.config.domain.clone();

    // Check Host header for subdomain
    let host = headers.get("host").and_then(|h| h.to_str().ok()).unwrap_or(&domain);
    let host = host.split(':').next().unwrap_or(host); // strip port

    if host == domain {
        // Main domain — return instance DID
        let did = format!("did:web:{}", domain);
        return Ok(axum::response::Response::builder()
            .header("content-type", "text/plain")
            .body(axum::body::Body::from(did))
            .unwrap());
    }

    // Subdomain — extract handle
    let handle = host
        .strip_suffix(&format!(".{}", domain))
        .unwrap_or(host);

    match PdsAccount::load_by_handle(&state.db, handle).await {
        Ok(Some(account)) => Ok(axum::response::Response::builder()
            .header("content-type", "text/plain")
            .body(axum::body::Body::from(account.did))
            .unwrap()),
        Ok(None) => Err(crate::error::AppError::NotFound("Handle not found".into())),
        Err(e) => Err(crate::error::AppError::Internal(format!("Failed to load account: {e}"))),
    }
}

/// GET /{handle}/.well-known/atproto-did — AT Protocol handle resolution (subdomain).
/// Returns the DID for the given handle.
pub async fn atproto_did(
    State(state): State<AppState>,
    Path(path): Path<String>,
) -> Result<axum::response::Response, crate::error::AppError> {
    let domain = state.config.domain.clone();

    // If the path is the main domain, return instance DID
    if path == domain {
        let did = format!("did:web:{}", domain);
        return Ok(axum::response::Response::builder()
            .header("content-type", "text/plain")
            .body(axum::body::Body::from(did))
            .unwrap());
    }

    // Extract handle from subdomain path (e.g. "lovingisliving.bytescape.social" → "lovingisliving")
    let handle = path
        .strip_suffix(&format!(".{}", domain))
        .unwrap_or(&path);

    // Verify the account exists
    match PdsAccount::load_by_handle(&state.db, handle).await {
        Ok(Some(account)) => Ok(axum::response::Response::builder()
            .header("content-type", "text/plain")
            .body(axum::body::Body::from(account.did))
            .unwrap()),
        Ok(None) => Err(crate::error::AppError::NotFound("Handle not found".into())),
        Err(e) => Err(crate::error::AppError::Internal(format!("Failed to load account: {e}"))),
    }
}