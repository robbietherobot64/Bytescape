use secp256k1::{rand::thread_rng, Secp256k1};
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::pds::PdsAccountRow;

/// Multicodec prefix for secp256k1-pub (0xe7), varint-encoded as a single byte.
const SECP256K1_PUB_MULTICODEC: u8 = 0xe7;

/// Generate a secp256k1 keypair and return (private_key_bytes, multikey_public).
///
/// The private key is raw 32 bytes. The public key is multikey-encoded:
/// multicodec prefix (0xe7) + 33-byte compressed public key, then
/// multibase-encoded as base58btc with 'z' prefix.
pub fn generate_signing_keypair() -> (Vec<u8>, String) {
    let secp = Secp256k1::new();
    let (secret_key, public_key) = secp.generate_keypair(&mut thread_rng());

    let private_bytes = secret_key.secret_bytes().to_vec();

    // Compressed public key (33 bytes)
    let compressed = public_key.serialize();

    // Build multikey bytes: multicodec prefix + compressed key
    let mut multikey_bytes = Vec::with_capacity(34);
    multikey_bytes.push(SECP256K1_PUB_MULTICODEC);
    multikey_bytes.extend_from_slice(&compressed);

    // Base58btc encode with 'z' prefix via multibase
    let public_multikey = multibase::encode(multibase::Base::Base58Btc, &multikey_bytes);

    (private_bytes, public_multikey)
}

/// Build the DID string for a Bytescape-hosted user.
///
/// Format: `did:web:{handle}.bytescape.social`
pub fn build_did(handle: &str, domain: &str) -> String {
    format!("did:web:{}.{}", handle, domain)
}

/// Create a new PDS account for a native Bytescape user.
///
/// Generates a secp256k1 signing keypair, inserts into pds_accounts,
/// and sets the user's `did` column. Returns the created PDS account row.
pub async fn create_pds_account(
    pool: &PgPool,
    user_id: Uuid,
    handle: &str,
    domain: &str,
) -> Result<PdsAccountRow, sqlx::Error> {
    let did = build_did(handle, domain);
    let (private_key, public_multikey) = generate_signing_keypair();

    // Insert PDS account
    let account = PdsAccountRow::create(pool, &did, handle, user_id, &private_key, &public_multikey).await?;

    // Link DID back to the users table
    crate::db::users::UserRow::set_did(pool, user_id, &did).await?;

    // BYTES-49: seed the AppView DID ↔ handle cache so resolution works
    // immediately (the firehose consumer reconciles it on later commits).
    // The PDS endpoint mirrors the did:web document service endpoint.
    let pds_endpoint = format!("https://{}.{}", handle, domain);
    let _ = crate::appview::handle_resolver::upsert(pool, &did, handle, Some(&pds_endpoint)).await;

    Ok(account)
}

/// Safe API response for PDS accounts — never exposes key material.
#[derive(serde::Serialize)]
pub struct PdsAccountResponse {
    pub did: String,
    pub handle: String,
    pub user_id: Uuid,
    pub status: String,
    pub created_at: String,
}

impl From<&PdsAccountRow> for PdsAccountResponse {
    fn from(row: &PdsAccountRow) -> Self {
        Self {
            did: row.did.clone(),
            handle: row.handle.clone(),
            user_id: row.user_id,
            status: row.status.clone(),
            created_at: row.created_at.to_rfc3339(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_did() {
        assert_eq!(build_did("alice", "bytescape.social"), "did:web:alice.bytescape.social");
        assert_eq!(build_did("bob", "example.com"), "did:web:bob.example.com");
    }

    #[test]
    fn test_generate_signing_keypair() {
        let (private_key, public_multikey) = generate_signing_keypair();

        // Private key is 32 bytes
        assert_eq!(private_key.len(), 32);

        // Public key starts with 'z' (multibase base58btc)
        assert!(public_multikey.starts_with('z'), "multikey should start with 'z'");

        // Decode and verify multicodec prefix
        let (_base, decoded) = multibase::decode(&public_multikey).expect("valid multibase");
        assert_eq!(decoded[0], SECP256K1_PUB_MULTICODEC);
        assert_eq!(decoded.len(), 34); // 1 prefix + 33 compressed key
    }

    #[test]
    fn test_keypair_uniqueness() {
        let (_, pk1) = generate_signing_keypair();
        let (_, pk2) = generate_signing_keypair();
        assert_ne!(pk1, pk2, "each keypair should be unique");
    }

    #[test]
    fn test_private_key_not_in_response() {
        use chrono::Utc;
        use uuid::Uuid;

        let row = PdsAccountRow {
            did: "did:web:test.bytescape.social".to_string(),
            handle: "test".to_string(),
            user_id: Uuid::new_v4(),
            signing_key_private: vec![0u8; 32],
            signing_key_public: "zTEST".to_string(),
            status: "active".to_string(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };

        let resp = PdsAccountResponse::from(&row);
        let json = serde_json::to_value(&resp).unwrap();

        // Verify no key material leaks
        assert!(json.get("signing_key_private").is_none());
        assert!(json.get("signing_key_public").is_none());
        assert_eq!(json["did"], "did:web:test.bytescape.social");
        assert_eq!(json["handle"], "test");
        assert_eq!(json["status"], "active");
    }
}
