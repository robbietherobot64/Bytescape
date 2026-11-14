//! DID document hosting — instance + per-user.
//! Also serves /.well-known/atproto-did for AT Protocol handle resolution.

use axum::{
    extract::{Path, State},
    Json,
};
use serde_json::{json, Value};

use crate::AppState;
use crate::pds::account::{PdsAccount, encode_public_key_multibase};

/// The DID document for a stored PDS account: `id` is the account's STORED DID
/// (a minted `did:plc` since 5.4; pre-existing `did:web` rows keep resolving),
/// never a derived `did:web` — the document must describe the identity the mint
/// actually created. `host` is the resolvable handle host (`{user}.{domain}`),
/// mirrored into `alsoKnownAs` as `at://{host}` (bidirectional with our
/// well-known handle resolution).
pub fn account_did_doc(account: &PdsAccount, host: &str, domain: &str) -> Value {
    let did_id = account.did.clone();
    let public_key_multibase = encode_public_key_multibase(&account.keypair);
    json!({
        "@context": ["https://www.w3.org/ns/did/v1", "https://w3id.org/security/multikey/v1"],
        "id": did_id,
        "alsoKnownAs": [format!("at://{}", host)],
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
            }
        ]
    })
}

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
            // Retired `did:web` identity (pds::reidentify supersession): this
            // host resolves `did:web:{handle}.{domain}` but the account now
            // lives on a `did:plc` — serving its doc here would be a
            // mismatched-DID doc (the "imperfect resolution" class the
            // AppView drops events for). Same honest AT tombstone as a
            // deleted account: 404. Handle resolution stays live via
            // /{handle}/.well-known/atproto-did.
            if !account.did.starts_with("did:web:") {
                return Err(crate::error::AppError::NotFound("identity retired".into()));
            }
            return Ok(Json(account_did_doc(&account, &host, &domain)));
        }
        // Unknown subdomain handle → honest AT tombstone: 404 (RepoNotFound/
        // HandleNotFound class), never the instance doc. A wildcard subdomain
        // must not serve the instance DID for a dead/never-existed handle
        // (add-identity-realignment: the did.json of a deleted account must
        // stop resolving).
        return Err(crate::error::AppError::NotFound("no such handle".into()));
    }

    let did_id = format!("did:web:{}", domain);

    // Load or create the instance account (persists the signing key)
    let account = match PdsAccount::load_by_handle(&state.db, "_instance").await {
        Ok(Some(a)) => a,
        Ok(None) => {
            PdsAccount::create_instance(&state.db, &domain)
                .await
                .map_err(|e| crate::error::AppError::Internal(format!("Failed to create instance account: {e}")))?
        }
        Err(e) => return Err(crate::error::AppError::Internal(format!("Failed to load instance account: {e}"))),
    };

    let public_key_multibase = encode_public_key_multibase(&account.keypair);

    let doc = json!({
        "@context": ["https://www.w3.org/ns/did/v1", "https://w3id.org/security/multikey/v1"],
        "id": did_id,
        "alsoKnownAs": [format!("at://{}", domain)],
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

    // Extract handle from the path (e.g. "alice.bytescape.social" → "alice")
    let handle = path
        .strip_suffix(&format!(".{}", domain))
        .unwrap_or(&path);

    let account = PdsAccount::load_by_handle(&state.db, handle)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Failed to load account: {e}")))?
        .ok_or_else(|| crate::error::AppError::NotFound("Account not found".into()))?;

    // Retired `did:web` identity: this URL resolves `did:web:{path}`, but the
    // account now lives on a `did:plc` (pds::reidentify supersession). A doc
    // whose `id` doesn't match the requested DID is exactly the "imperfect
    // resolution" the AppView drops events for (bluesky-social/atproto#4379),
    // so retire the old identity with the same honest AT tombstone a deleted
    // account gets — 404, never a mismatched doc. Handle → DID resolution
    // (/.well-known/atproto-did) keeps working and returns the live DID.
    if !account.did.starts_with("did:web:") {
        return Err(crate::error::AppError::NotFound("identity retired".into()));
    }

    let doc = account_did_doc(&account, &path, &domain);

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

#[cfg(test)]
mod tests {
    use super::*;
    use secp256k1::{Keypair, Secp256k1};
    use secp256k1::rand::rngs::OsRng;

    /// The document describes the STORED identity — `id` is the stored did
    /// (did:plc since 5.4, did:web for pre-existing rows), never a derived
    /// `did:web:{user}.{domain}`, and `alsoKnownAs` claims the resolvable
    /// handle host.
    #[test]
    fn account_did_doc_serves_the_stored_identity() {
        let secp = Secp256k1::new();
        let keypair = Keypair::new(&secp, &mut OsRng);
        let account = PdsAccount {
            did: "did:plc:storedidentity".to_string(),
            handle: "alice".to_string(),
            keypair,
            status: "active".to_string(),
        };
        let doc = account_did_doc(&account, "alice.bytescape.test", "bytescape.test");
        assert_eq!(doc["id"], json!("did:plc:storedidentity"));
        assert_eq!(doc["alsoKnownAs"], json!(["at://alice.bytescape.test"]));
        assert_eq!(doc["verificationMethod"][0]["controller"], json!("did:plc:storedidentity"));
        assert_eq!(
            doc["verificationMethod"][0]["publicKeyMultibase"],
            json!(encode_public_key_multibase(&account.keypair)),
            "the document carries the account's REAL signing key"
        );
        assert_eq!(doc["service"][0]["id"], json!("did:plc:storedidentity#atproto_pds"));
    }

    /// Retired `did:web` identity (reidentify supersession): the doc routes
    /// must 404 rather than serve a doc whose `id` mismatches the requested
    /// `did:web:{host}` DID — a mismatched doc is the "imperfect resolution"
    /// class the AppView drops events for (bluesky-social/atproto#4379).
    #[tokio::test]
    async fn retired_did_web_doc_routes_tombstone_rather_than_serve_mismatched_doc() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        let suffix = crate::ap::testutil::unique();
        let username = format!("retired_{suffix}");
        let user = crate::db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create fixture user");
        let signing_key_private = [0x33u8; 32];
        sqlx::query(
            "INSERT INTO pds_accounts (did, handle, signing_key_private, signing_key_public, status, user_id) \
             VALUES ($1, $2, $3, 'test-pub', 'active', $4)",
        )
        .bind(format!("did:plc:reidentified{suffix}"))
        .bind(&username)
        .bind(&signing_key_private[..])
        .bind(user.id)
        .execute(&pool)
        .await
        .expect("seed re-identified pds account");

        let mut config = crate::config::AppConfig::from_env().expect("test config");
        config.domain = "test.bytescape.social".to_string();
        let state = crate::AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };

        // Per-user route: /{handle}.{domain}/.well-known/did.json
        let res = user_did_document(
            axum::extract::State(state.clone()),
            axum::extract::Path(format!("{username}.test.bytescape.social")),
        )
        .await;
        assert!(
            matches!(res, Err(crate::error::AppError::NotFound(_))),
            "retired did:web doc must tombstone, got {res:?}"
        );

        // Wildcard-subdomain route: Host = {handle}.{domain}
        let mut headers = axum::http::HeaderMap::new();
        headers.insert("host", format!("{username}.test.bytescape.social").parse().unwrap());
        let res = instance_did_document(axum::extract::State(state), headers).await;
        assert!(
            matches!(res, Err(crate::error::AppError::NotFound(_))),
            "retired did:web wildcard doc must tombstone, got {res:?}"
        );
    }
}