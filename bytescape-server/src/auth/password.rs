//! Argon2id password hashing and verification (§8 security, AD-06 keeps `argon2`).

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};

/// Hash a password with Argon2id.
///
/// `Argon2::default()` is Argon2id v19 with 19 MiB memory, t=2, p=1 — the
/// current OWASP-recommended parameters. Returns the PHC-format hash string.
pub fn hash_password(password: &str) -> Result<String, argon2::password_hash::Error> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
}

/// Verify a password against a stored PHC hash string.
///
/// Returns `false` (never an error) on any mismatch or malformed hash, so
/// callers cannot distinguish "wrong password" from "corrupt hash".
pub fn verify_password(password: &str, hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hash_and_verify_roundtrip() {
        let hash = hash_password("correct horse battery staple").expect("hash");
        assert!(hash.starts_with("$argon2id$"), "must be Argon2id PHC");
        assert!(verify_password("correct horse battery staple", &hash));
    }

    #[test]
    fn test_wrong_password_rejected() {
        let hash = hash_password("right-password").expect("hash");
        assert!(!verify_password("wrong-password", &hash));
    }

    #[test]
    fn test_salts_are_unique() {
        let h1 = hash_password("same-password").expect("hash");
        let h2 = hash_password("same-password").expect("hash");
        assert_ne!(h1, h2, "distinct salts produce distinct hashes");
    }

    #[test]
    fn test_malformed_hash_returns_false() {
        assert!(!verify_password("whatever", "not-a-phc-hash"));
        assert!(!verify_password("whatever", ""));
    }
}
