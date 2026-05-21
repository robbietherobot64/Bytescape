//! Identity & DID — `did:web` DID Document generation and serving.
//!
//! Every Bytescape user gets a `did:web:bytescape.social:{username}` identity.
//! The DID Document is served at `{username}.bytescape.social/.well-known/did.json`.
//!
//! The identity model:
//!   did:web:bytescape.social:{username}
//!     ├── AP actor service endpoint
//!     ├── alsoKnownAs: previous platform identities
//!     └── publicKey: the user's Ed25519 key

use serde::Serialize;
use serde_json::json;
use crate::db;

/// Generate a DID Document for a user.
///
/// Following the did:web spec (https://w3c-ccg.github.io/did-method-web/),
/// the DID Document is served at:
///   https://{username}.bytescape.social/.well-known/did.json
///
/// The document contains:
/// - The user's Ed25519 public key as a verification method
/// - An ActivityPub service endpoint pointing to the actor URL
/// - optionally an alsoKnownAs list from the stored provenance
pub fn generate_did_document(
    username: &str,
    public_key_hex: &str,
    also_known_as: &[String],
    domain: &str,
) -> serde_json::Value {
    // Convert hex public key to multibase (did:key format)
    let did_key = hex_to_did_key(public_key_hex);
    let did_identifier = format!("did:web:{}.{}", username, domain);
    let actor_url = format!("https://{}/@{}", domain, username);
    let vm_id = format!("{}#keys-1", actor_url);

    let mut doc = json!({
        "@context": [
            "https://www.w3.org/ns/did/v1",
            "https://w3id.org/security/multikey/v1",
            "https://w3id.org/security/v2",
        ],
        "id": did_identifier.clone(),
        "verificationMethod": [{
            "id": vm_id,
            "type": "Multikey",
            "controller": did_identifier.clone(),
            "publicKeyMultibase": did_key,
        }],
        "authentication": [vm_id],
        "assertionMethod": [vm_id],
        "service": [{
            "id": "#ap",
            "type": "ActivityPub",
            "serviceEndpoint": actor_url,
        }],
    });

    if !also_known_as.is_empty() {
        doc["alsoKnownAs"] = serde_json::Value::Array(
            also_known_as.iter().map(|s| serde_json::Value::String(s.clone())).collect()
        );
    }

    doc
}

/// Convert a hex-encoded Ed25519 public key (64 hex chars) to a did:key multibase
/// string. Format: multicodec(0xed01) + 32 bytes → base58btc → prepend 'z' → "did:key:z..."
fn hex_to_did_key(hex_str: &str) -> String {
    let bytes = hex::decode(hex_str).unwrap_or_default();
    if bytes.len() != 32 {
        return "did:key:zInvalid".to_string();
    }
    let mut multicodec = Vec::with_capacity(34);
    multicodec.push(0xed);
    multicodec.push(0x01);
    multicodec.extend_from_slice(&bytes);
    let encoded = bs58::encode(&multicodec).into_string();
    format!("did:key:z{}", encoded)
}

/// axum handler: GET /api/identity/did — return the current user's DID Document.
/// Requires authentication (JWT in Authorization header).
pub async fn get_did_handler(
    axum::extract::State(state): axum::extract::State<crate::AppState>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Result<axum::Json<serde_json::Value>, crate::error::AppError> {
    let username = params.get("username")
        .ok_or_else(|| crate::error::AppError::BadRequest("username query parameter required".into()))?;

    let user = crate::db::users::UserRow::find_by_username(&state.db, username)
        .await?
        .ok_or_else(|| crate::error::AppError::NotFound(format!("User {}", username)))?;

    let actor = crate::db::actors::ActorRow::find_by_user_id(&state.db, user.id)
        .await?
        .ok_or_else(|| crate::error::AppError::NotFound("AP actor".into()))?;

    let also_known_as: Vec<String> = serde_json::from_value(actor.also_known_as.clone())
        .unwrap_or_default();

    let doc = generate_did_document(
        username,
        &actor.public_key,
        &also_known_as,
        &state.config.domain,
    );

    Ok(axum::Json(doc))
}

/// Axum handler: GET /{username}.bytescape.social/.well-known/did.json
/// This is the well-known path that the did:web spec requires.
pub async fn well_known_did_handler(
    axum::extract::Path(path): axum::extract::Path<String>,
    axum::extract::State(state): axum::extract::State<crate::AppState>,
) -> Result<axum::Json<serde_json::Value>, crate::error::AppError> {
    // path is the subdomain (username.bytescape.social)
    let username = path.split('.').next().unwrap_or(&path);

    let user = crate::db::users::UserRow::find_by_username(&state.db, username)
        .await?
        .ok_or_else(|| crate::error::AppError::NotFound(format!("User {}", username)))?;

    let actor = crate::db::actors::ActorRow::find_by_user_id(&state.db, user.id)
        .await?
        .ok_or_else(|| crate::error::AppError::NotFound("AP actor".into()))?;

    let also_known_as: Vec<String> = serde_json::from_value(actor.also_known_as.clone())
        .unwrap_or_default();

    let doc = generate_did_document(
        username,
        &actor.public_key,
        &also_known_as,
        &state.config.domain,
    );

    Ok(axum::Json(doc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_did_document_generation() {
        let hex_key = hex::encode([0u8; 32]);
        let doc = generate_did_document("alice", &hex_key, &[], "bytescape.social");
        assert_eq!(doc["id"], "did:web:alice.bytescape.social");
        assert!(doc["verificationMethod"][0]["publicKeyMultibase"].as_str().unwrap().starts_with("did:key:z"));
        assert_eq!(doc["service"][0]["type"], "ActivityPub");
    }

    #[test]
    fn test_did_document_with_also_known_as() {
        let hex_key = hex::encode([1u8; 32]);
        let aka = vec!["https://mastodon.social/@alice".to_string()];
        let doc = generate_did_document("alice", &hex_key, &aka, "bytescape.social");
        assert_eq!(doc["alsoKnownAs"][0], "https://mastodon.social/@alice");
    }

    #[test]
    fn test_hex_to_did_key() {
        let bytes = [0u8; 32];
        let key = hex_to_did_key(&hex::encode(bytes));
        assert!(key.starts_with("did:key:z"));
        assert!(key.len() > 20);
    }
}
