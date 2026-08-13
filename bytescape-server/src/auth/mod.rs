//! Authentication primitives (AD-02: `auth/` is standalone).
//!
//! - [`password`] — Argon2id hashing/verification
//! - [`jwt`] — short-lived access-token creation/validation
//! - [`email_verification`] — 6-digit codes + SMTP delivery
//! - [`captcha`] — hCaptcha siteverify (bot-resistant registration, §9)
//! - [`password_reset`] — secure token-based password reset for native accounts

pub mod captcha;
pub mod email_verification;
pub mod jwt;
pub mod password;
pub mod password_reset;

use base64::Engine as _;
use rand::RngCore;
use sha2::{Digest, Sha256};

/// SHA-256 hex digest (used for refresh-token hashing before storage).
pub fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Generate a random refresh token and its SHA-256 hash.
///
/// The raw token is returned to the client exactly once; only the hash is
/// persisted (see `refresh_tokens.token_hash`).
pub fn generate_refresh_token() -> (String, String) {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes);
    let hash = sha256_hex(&raw);
    (raw, hash)
}

/// Constant-time byte comparison — avoids timing side channels when checking
/// verification codes or token hashes.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha256_hex_known_vector() {
        // SHA-256("") — empty string digest
        assert_eq!(
            sha256_hex(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn test_generate_refresh_token() {
        let (raw, hash) = generate_refresh_token();
        assert!(!raw.is_empty());
        assert_eq!(hash.len(), 64, "SHA-256 hex digest must be 64 chars");
        assert_eq!(sha256_hex(&raw), hash, "hash must match the raw token");
    }

    #[test]
    fn test_generate_refresh_token_uniqueness() {
        let (r1, h1) = generate_refresh_token();
        let (r2, h2) = generate_refresh_token();
        assert_ne!(r1, r2);
        assert_ne!(h1, h2);
    }

    #[test]
    fn test_constant_time_eq() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"ab"));
        assert!(constant_time_eq(b"", b""));
    }
}
