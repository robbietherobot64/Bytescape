pub mod bluesky;
pub mod lemmy;
pub mod mastodon;
pub mod nodeinfo;

use base64::Engine;
use ed25519_dalek::Signer;
use rand::RngCore;
use serde_json::json;
use sha2::{Digest, Sha256};

/// Generate a DPoP proof JWT for an Ed25519 key pair.
/// Header: `{"typ":"dpop+jwt","alg":"EdDSA","jwk":{...}}`
/// Payload: `{"jti":"<uuid>","htm":"<method>","htu":"<url>","iat":<ts>,"ath":"<hash>"}`
pub fn create_dpop_proof(
    signing_key: &ed25519_dalek::SigningKey,
    method: &str,
    url: &str,
    ath: Option<&str>,
) -> Result<String, String> {
    let verifying_key = signing_key.verifying_key();
    let pub_bytes = verifying_key.to_bytes();

    // JWK for Ed25519
    let jwk = json!({
        "kty": "OKP",
        "crv": "Ed25519",
        "x": base64_url_encode(&pub_bytes),
    });

    let header = json!({
        "typ": "dpop+jwt",
        "alg": "EdDSA",
        "jwk": jwk,
    });

    let mut payload = serde_json::Map::new();
    let jti = uuid::Uuid::new_v4().to_string();
    let iat = chrono::Utc::now().timestamp();

    payload.insert("jti".into(), json!(jti));
    payload.insert("htm".into(), json!(method));
    payload.insert("htu".into(), json!(url));
    payload.insert("iat".into(), json!(iat));

    if let Some(ath_val) = ath {
        payload.insert("ath".into(), json!(ath_val));
    }

    let header_b64 = base64_url_encode(&serde_json::to_vec(&header).map_err(|e| e.to_string())?);
    let payload_b64 =
        base64_url_encode(&serde_json::to_vec(&payload).map_err(|e| e.to_string())?);

    let message = format!("{}.{}", header_b64, payload_b64);
    let signature = signing_key.sign(message.as_bytes());
    let sig_b64 = base64_url_encode(&signature.to_bytes());

    Ok(format!("{}.{}.{}", header_b64, payload_b64, sig_b64))
}

/// Compute the `ath` (access token hash) for DPoP binding.
/// SHA-256 of the access token, base64url encoded.
pub fn dpop_ath(access_token: &str) -> String {
    let hash = Sha256::digest(access_token.as_bytes());
    base64_url_encode(&hash)
}

/// Generate a fresh Ed25519 key pair for DPoP.
pub fn generate_dpop_keypair() -> (ed25519_dalek::SigningKey, ed25519_dalek::VerifyingKey) {
    let mut seed = [0u8; 32];
    rand::rng().fill_bytes(&mut seed);
    let signing_key = ed25519_dalek::SigningKey::from_bytes(&seed);
    let verifying_key = signing_key.verifying_key();
    (signing_key, verifying_key)
}

/// Base64URL-encode (no padding).
pub fn base64_url_encode(data: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(data)
}

/// Base64URL-decode.
pub fn base64_url_decode(data: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(data)
        .map_err(|e| e.to_string())
}
