//! DPoP (Demonstrating Proof-of-Possession) helpers for AT Protocol OAuth.
//!
//! Implements ES256 DPoP proof generation and access token hashing as required
//! by bsky.social's OAuth flow.

use base64::Engine;
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use sha2::{Digest, Sha256};

use crate::error::AppError;

/// Decode a hex string into bytes without the `hex` crate.
fn hex_decode(s: &str) -> Result<Vec<u8>, AppError> {
    (0..s.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&s[i..i + 2], 16)
                .map_err(|e| AppError::Internal(format!("invalid hex at offset {i}: {e}")))
        })
        .collect()
}

/// DPoP key pair for proof-of-possession. Wraps a P-256 signing key.
#[derive(Clone)]
pub struct DpopKey {
    signing_key: SigningKey,
}

impl DpopKey {
    /// Create a DpopKey from a hex-encoded P-256 seed (32 bytes).
    pub fn from_seed_hex(hex: &str) -> Result<Self, AppError> {
        let bytes = hex_decode(hex)?;
        if bytes.len() != 32 {
            return Err(AppError::Internal(format!("DPoP seed must be 32 bytes, got {}", bytes.len())));
        }
        let arr: [u8; 32] = bytes.try_into().map_err(|_| AppError::Internal("DPoP seed length mismatch".into()))?;
        let signing_key = SigningKey::from_bytes((&arr).into())
            .map_err(|e| AppError::Internal(format!("invalid DPoP seed: {e}")))?;
        Ok(Self { signing_key })
    }

    /// Generate a DPoP proof JWT for the given HTTP method and URL.
    ///
    /// Returns the compact JWT string to use as the `DPoP` header value.
    pub fn proof(
        &self,
        method: &str,
        url: &str,
        nonce: Option<&str>,
        ath: Option<&str>,
    ) -> Result<String, AppError> {
        use serde_json::json;

        let header = json!({
            "typ": "dpop+jwt",
            "alg": "ES256",
            "jwk": self.public_jwk(),
        });

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();

        let mut claims = json!({
            "htm": method.to_uppercase(),
            "htu": url,
            "iat": now,
            "jti": uuid::Uuid::new_v4().to_string(),
        });

        if let Some(n) = nonce {
            claims["nonce"] = json!(n);
        }
        if let Some(a) = ath {
            claims["ath"] = json!(a);
        }

        let header_b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(
            serde_json::to_vec(&header).expect("DPoP header is a json! literal — serialization cannot fail"),
        );
        let claims_b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(
            serde_json::to_vec(&claims).expect("DPoP claims are a json! literal — serialization cannot fail"),
        );
        let signing_input = format!("{header_b64}.{claims_b64}");

        let signature: Signature = self
            .signing_key
            .sign(signing_input.as_bytes());

        let sig_b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(signature.to_bytes());

        Ok(format!("{signing_input}.{sig_b64}"))
    }

    /// Return the public key in JWK format (for the `jwk` header field).
    fn public_jwk(&self) -> serde_json::Value {
        use p256::EncodedPoint;
        let verifying_key = self.signing_key.verifying_key();
        let point = EncodedPoint::from(verifying_key);
        let x = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(
            point.x().expect("P-256 verifying key always has an x coordinate"),
        );
        let y = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(
            point.y().expect("P-256 verifying key always has a y coordinate"),
        );
        serde_json::json!({
            "kty": "EC",
            "crv": "P-256",
            "x": x,
            "y": y,
        })
    }
}

/// Compute the `ath` (access token hash) claim for DPoP.
///
/// `ath = BASE64URL(SHA-256(access_token))`
pub fn access_token_hash(token: &str) -> String {
    let hash = Sha256::digest(token.as_bytes());
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(hash)
}
