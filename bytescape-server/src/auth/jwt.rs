//! Short-lived access-token creation/validation (§8: 15-minute expiry).

use serde::{Deserialize, Serialize};

/// Access-token lifetime in seconds (15 minutes per §8 security).
pub const ACCESS_TOKEN_TTL_SECS: usize = 15 * 60;

/// JWT claims carried in the access token.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Claims {
    /// Subject — the user's UUID.
    pub sub: String,
    pub username: String,
    pub user_type: String,
    pub did: Option<String>,
    /// Expiry (unix timestamp, seconds).
    pub exp: usize,
    /// Issued-at (unix timestamp, seconds).
    pub iat: usize,
}

/// Sign an HS256 access token for the given user.
pub fn create_access_token(
    secret: &str,
    user_id: &str,
    username: &str,
    user_type: &str,
    did: Option<&str>,
) -> Result<String, jsonwebtoken::errors::Error> {
    let now = chrono::Utc::now().timestamp() as usize;
    let claims = Claims {
        sub: user_id.to_string(),
        username: username.to_string(),
        user_type: user_type.to_string(),
        did: did.map(str::to_string),
        exp: now + ACCESS_TOKEN_TTL_SECS,
        iat: now,
    };
    jsonwebtoken::encode(
        &jsonwebtoken::Header::default(),
        &claims,
        &jsonwebtoken::EncodingKey::from_secret(secret.as_bytes()),
    )
}

/// Validate an access token and return its claims.
///
/// `Validation::default()` enforces signature + `exp` (with default leeway).
pub fn validate_access_token(
    secret: &str,
    token: &str,
) -> Result<Claims, jsonwebtoken::errors::Error> {
    let data = jsonwebtoken::decode::<Claims>(
        token,
        &jsonwebtoken::DecodingKey::from_secret(secret.as_bytes()),
        &jsonwebtoken::Validation::default(),
    )?;
    Ok(data.claims)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_roundtrip() {
        let token = create_access_token(
            "test-secret-at-least-32-chars-long!!",
            "user-1",
            "alice",
            "bytescape",
            Some("did:web:alice.bytescape.social"),
        )
        .expect("sign");
        let claims = validate_access_token(
            "test-secret-at-least-32-chars-long!!",
            &token,
        )
        .expect("validate");
        assert_eq!(claims.sub, "user-1");
        assert_eq!(claims.username, "alice");
        assert_eq!(claims.user_type, "bytescape");
        assert_eq!(claims.did.as_deref(), Some("did:web:alice.bytescape.social"));
    }

    #[test]
    fn test_wrong_secret_rejected() {
        let token = create_access_token("secret-A", "u", "alice", "bytescape", None).expect("sign");
        assert!(validate_access_token("secret-B", &token).is_err());
    }

    #[test]
    fn test_tampered_token_rejected() {
        let token = create_access_token("secret-A", "u", "alice", "bytescape", None).expect("sign");
        let mut bytes = token.into_bytes();
        let last = bytes.len() - 1;
        bytes[last] ^= 1;
        let tampered = String::from_utf8(bytes).expect("utf8");
        assert!(validate_access_token("secret-A", &tampered).is_err());
    }

    #[test]
    fn test_expiry_claim_set() {
        let before = chrono::Utc::now().timestamp() as usize;
        let token = create_access_token("secret-A", "u", "alice", "bytescape", None).expect("sign");
        let claims = validate_access_token("secret-A", &token).expect("validate");
        assert!(claims.exp > before);
        assert_eq!(claims.exp - claims.iat, ACCESS_TOKEN_TTL_SECS);
    }

    #[test]
    fn test_expired_token_rejected() {
        let now = chrono::Utc::now().timestamp() as usize;
        let claims = Claims {
            sub: "user-1".into(),
            username: "alice".into(),
            user_type: "bytescape".into(),
            did: None,
            exp: now - 3600,
            iat: now - 3600,
        };
        let token = jsonwebtoken::encode(
            &jsonwebtoken::Header::default(),
            &claims,
            &jsonwebtoken::EncodingKey::from_secret("secret-A".as_bytes()),
        )
        .expect("sign");
        assert!(validate_access_token("secret-A", &token).is_err());
    }
}
