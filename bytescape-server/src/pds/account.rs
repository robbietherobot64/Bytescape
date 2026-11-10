//! PDS Account management — create accounts with DID + secp256k1 signing keys.

use anyhow::Result;
use secp256k1::{Keypair, Secp256k1};
use secp256k1::rand::rngs::OsRng;
use sqlx::PgPool;

#[derive(Debug, Clone)]
pub struct PdsAccount {
    pub did: String,
    pub handle: String,
    pub keypair: Keypair,
    pub status: String,
}

impl PdsAccount {
    /// Create a new PDS account with a did:web DID and secp256k1 signing key.
    /// Also creates an initial app.bsky.actor.profile record so the user
    /// appears on Bluesky search immediately.
    pub async fn create(pool: &PgPool, handle: &str, domain: &str, user_id: Option<uuid::Uuid>) -> Result<Self> {
        let secp = Secp256k1::new();
        let mut rng = OsRng;
        let keypair = Keypair::new(&secp, &mut rng);

        let did = format!("did:web:{}.{}", handle, domain);
        let public_key_multibase = encode_public_key_multibase(&keypair);
        let private_key_bytes = keypair.secret_key().secret_bytes().to_vec();

        sqlx::query(
            "INSERT INTO pds_accounts (did, handle, signing_key_private, signing_key_public, status, user_id)
             VALUES ($1, $2, $3, $4, 'active', $5)",
        )
        .bind(&did)
        .bind(handle)
        .bind(&private_key_bytes)
        .bind(&public_key_multibase)
        .bind(user_id)
        .execute(pool)
        .await?;

        // Create initial profile record so the user shows up on Bluesky
        let profile_record = serde_json::json!({
            "$type": "app.bsky.actor.profile",
            "displayName": handle,
            "description": "",
            "createdAt": chrono::Utc::now().to_rfc3339(),
        });

        if let Err(e) = crate::pds::create_record_internal(
            pool,
            &did,
            "app.bsky.actor.profile",
            Some("self"),
            &profile_record,
            Some(domain),
        ).await {
            tracing::warn!("[PDS] Failed to create initial profile record for {}: {}", handle, e);
        }

        Ok(Self {
            did,
            handle: handle.to_string(),
            keypair,
            status: "active".to_string(),
        })
    }

    /// Load an account by DID.
    pub async fn load(pool: &PgPool, did: &str) -> Result<Option<Self>> {
        let row = sqlx::query_as::<_, (String, String, Vec<u8>, String, String)>(
            "SELECT did, handle, signing_key_private, signing_key_public, status
             FROM pds_accounts WHERE did = $1",
        )
        .bind(did)
        .fetch_optional(pool)
        .await?;

        match row {
            None => Ok(None),
            Some((did, handle, priv_bytes, _pub_multibase, status)) => {
                let secp = Secp256k1::new();
                let secret_key = secp256k1::SecretKey::from_slice(&priv_bytes)?;
                let keypair = Keypair::from_secret_key(&secp, &secret_key);
                Ok(Some(Self {
                    did,
                    handle,
                    keypair,
                    status,
                }))
            }
        }
    }

    /// Load an account by handle.
    pub async fn load_by_handle(pool: &PgPool, handle: &str) -> Result<Option<Self>> {
        let row = sqlx::query_as::<_, (String, String, Vec<u8>, String, String)>(
            "SELECT did, handle, signing_key_private, signing_key_public, status
             FROM pds_accounts WHERE handle = $1",
        )
        .bind(handle)
        .fetch_optional(pool)
        .await?;

        match row {
            None => Ok(None),
            Some((did, handle, priv_bytes, _pub_multibase, status)) => {
                let secp = Secp256k1::new();
                let secret_key = secp256k1::SecretKey::from_slice(&priv_bytes)?;
                let keypair = Keypair::from_secret_key(&secp, &secret_key);
                Ok(Some(Self {
                    did,
                    handle,
                    keypair,
                    status,
                }))
            }
        }
    }
}

/// Encode a secp256k1 public key as multibase (did:key format).
/// secp256k1 multicodec prefix: 0xe7 0x01, then 33-byte compressed public key.
pub fn encode_public_key_multibase(keypair: &Keypair) -> String {
    let serialized = keypair.public_key().serialize();
    let mut multicodec = Vec::with_capacity(2 + serialized.len());
    multicodec.push(0xe7);
    multicodec.push(0x01);
    multicodec.extend_from_slice(&serialized);
    let b58 = bs58::encode(&multicodec).into_string();
    format!("z{}", b58)
}
