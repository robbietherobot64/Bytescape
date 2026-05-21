//! Ed25519 key types for the server.
//!
//! Wraps `ed25519-dalek` to provide an interface compatible with iroh's
//! key model but without pulling in the full Iroh dependency tree (QUIC,
//! P2P, relays, etc.).

use ed25519_dalek::{SigningKey, VerifyingKey, Signature, SecretKey as DalekSecret};
use rand::rngs::OsRng;

/// Size of an Ed25519 private key in bytes (seed only, not expanded).
pub const SECRET_KEY_LENGTH: usize = 32;
/// Size of an Ed25519 public key in bytes.
pub const PUBLIC_KEY_LENGTH: usize = 32;
/// Size of an Ed25519 signature in bytes.
pub const SIGNATURE_LENGTH: usize = 64;

/// Generate a new random Ed25519 signing key.
pub fn generate_secret() -> SigningKey {
    use rand::RngCore;
    let mut bytes = [0u8; SECRET_KEY_LENGTH];
    rand::rng().fill_bytes(&mut bytes);
    SigningKey::from_bytes(&bytes)
}

/// Derive the public key from a secret key.
pub fn secret_to_public(secret: &SigningKey) -> VerifyingKey {
    secret.verifying_key()
}

/// Convert a 32-byte seed (hex) into a `SigningKey`.
pub fn secret_from_hex(hex_str: &str) -> Result<SigningKey, String> {
    let bytes = hex::decode(hex_str).map_err(|e| format!("Invalid hex: {}", e))?;
    if bytes.len() != SECRET_KEY_LENGTH {
        return Err(format!(
            "Expected {} bytes, got {}",
            SECRET_KEY_LENGTH,
            bytes.len()
        ));
    }
    let mut arr = [0u8; SECRET_KEY_LENGTH];
    arr.copy_from_slice(&bytes);
    Ok(SigningKey::from_bytes(&arr))
}

/// Convert a `SigningKey` to hex (32 bytes seed).
pub fn secret_to_hex(secret: &SigningKey) -> String {
    hex::encode(secret.to_bytes())
}

/// Convert a 32-byte public key (bytes) into a `VerifyingKey`.
pub fn public_from_bytes(bytes: &[u8; PUBLIC_KEY_LENGTH]) -> Result<VerifyingKey, String> {
    VerifyingKey::from_bytes(bytes).map_err(|e| format!("Invalid public key: {}", e))
}

/// Convert a `VerifyingKey` to bytes (32 bytes).
pub fn public_to_bytes(pk: &VerifyingKey) -> [u8; PUBLIC_KEY_LENGTH] {
    pk.to_bytes()
}

/// Sign a message with a secret key, returning a 64-byte signature.
pub fn sign(secret: &SigningKey, data: &[u8]) -> Signature {
    use ed25519_dalek::Signer;
    secret.sign(data)
}

/// Verify a signature against a message and public key.
pub fn verify(pk: &VerifyingKey, data: &[u8], sig: &Signature) -> Result<(), String> {
    use ed25519_dalek::Verifier;
    pk.verify(data, sig).map_err(|e| format!("Signature verification failed: {}", e))
}

/// Parse a 64-byte signature from bytes.
pub fn signature_from_bytes(bytes: &[u8; SIGNATURE_LENGTH]) -> Signature {
    Signature::from_bytes(bytes)
}
