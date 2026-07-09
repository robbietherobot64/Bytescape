//! AP Actor — Local User's ActivityPub Identity
//!
//! Every Bytescape user gets an ActivityPub actor document served at
//! `https://bytescape.social/@username`. Remote servers fetch this to:
//! - verify HTTP Signatures on outgoing activities,
//! - display the user's profile,
//! - address replies, follows, and mentions to the correct inbox.
//!
//! The secret key is stored as hex in `secret_key_hex` and NEVER serialized
//! in API responses — `to_activitystreams()` manually constructs the JSON
//! to exclude it.

use serde::{Deserialize, Serialize};
use super::types::{ApPublicKey, ApMediaLink, ap_context};
use super::ed25519;

/// Returns the ActivityPub domain, read from DOMAIN env var at runtime.
/// Falls back to "bytescape.social" if not set.
pub fn ap_domain() -> String {
    std::env::var("DOMAIN").unwrap_or_else(|_| "bytescape.social".to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApActor {
    pub id: String,
    pub inbox: String,
    pub outbox: String,
    pub followers: String,
    pub following: String,
    pub preferred_username: String,
    pub name: Option<String>,
    pub summary: Option<String>,
    pub public_key: ApPublicKey,
    pub icon: Option<ApMediaLink>,
    pub image: Option<ApMediaLink>,
    pub manually_approves_followers: bool,
    pub owner_did: String,
    #[serde(default)]
    pub also_known_as: Vec<String>,
    #[serde(skip_serializing)]
    pub secret_key_hex: String,
    pub created_at: String,
}

impl ApActor {
    /// Create a new actor from an Ed25519 key hex.
    /// The hex is 32 bytes (seed) of the signing key.
    pub fn from_hex(
        username: &str,
        display_name: Option<String>,
        bio: Option<String>,
        secret_key_hex: &str,
    ) -> Result<Self, String> {
        let sk = ed25519::secret_from_hex(secret_key_hex)?;
        let pk = ed25519::secret_to_public(&sk);
        let pk_bytes = ed25519::public_to_bytes(&pk);

        let domain = ap_domain();
        let actor_id = format!("https://{}/@{}", domain, username);
        let key_id = format!("{}#main-key", actor_id);
        let public_key_pem = ed25519_public_key_to_pem(&pk_bytes);

        Ok(ApActor {
            id: actor_id.clone(),
            inbox: format!("{}/inbox", actor_id),
            outbox: format!("{}/outbox", actor_id),
            followers: format!("{}/followers", actor_id),
            following: format!("{}/following", actor_id),
            preferred_username: username.to_string(),
            name: display_name,
            summary: bio,
            public_key: ApPublicKey {
                id: key_id,
                owner: actor_id,
                public_key_pem,
            },
            icon: None,
            image: None,
            manually_approves_followers: false,
            owner_did: String::new(),
            also_known_as: Vec::new(),
            secret_key_hex: secret_key_hex.to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
        })
    }

    /// Serialize to ActivityStreams JSON-LD, excluding secret key.
    pub fn to_activitystreams(&self) -> serde_json::Value {
        let mut doc = serde_json::json!({
            "@context": ap_context(),
            "id": self.id,
            "type": "Person",
            "preferredUsername": self.preferred_username,
            "inbox": self.inbox,
            "outbox": self.outbox,
            "followers": self.followers,
            "following": self.following,
            "manuallyApprovesFollowers": self.manually_approves_followers,
            "publicKey": {
                "id": self.public_key.id,
                "owner": self.public_key.owner,
                "publicKeyPem": self.public_key.public_key_pem,
            },
        });
        if let Some(name) = &self.name {
            doc["name"] = serde_json::Value::String(name.clone());
        }
        if let Some(summary) = &self.summary {
            doc["summary"] = serde_json::Value::String(summary.clone());
        }
        if let Some(icon) = &self.icon {
            doc["icon"] = serde_json::to_value(icon).unwrap_or_default();
        }
        if let Some(image) = &self.image {
            doc["image"] = serde_json::to_value(image).unwrap_or_default();
        }
        if !self.also_known_as.is_empty() {
            doc["alsoKnownAs"] = serde_json::Value::Array(
                self.also_known_as.iter().map(|s| serde_json::Value::String(s.clone())).collect()
            );
        }
        doc
    }
}

/// Convert raw 32-byte Ed25519 public key to PEM format for AP actor doc.
pub fn ed25519_public_key_to_pem(public_key_bytes: &[u8; 32]) -> String {
    let der_prefix: [u8; 12] = [
        0x30, 0x2a,
        0x30, 0x05,
        0x06, 0x03, 0x2b, 0x65, 0x70,
        0x03, 0x21, 0x00,
    ];
    let mut der = Vec::with_capacity(44);
    der.extend_from_slice(&der_prefix);
    der.extend_from_slice(public_key_bytes);
    let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &der);
    let mut pem = String::from("-----BEGIN PUBLIC KEY-----\n");
    for (i, ch) in b64.chars().enumerate() {
        pem.push(ch);
        if (i + 1) % 64 == 0 { pem.push('\n'); }
    }
    if !pem.ends_with('\n') { pem.push('\n'); }
    pem.push_str("-----END PUBLIC KEY-----\n");
    pem
}

/// Axum handler: GET /@{username} → actor document JSON-LD.
///
/// If the actor has an RSA public key, it is published in the `publicKey`
/// field for HTTP Signatures compatibility with Mastodon and other AP implementations.
/// If no RSA key exists yet, one is generated on-the-fly and stored.
pub async fn actor_json(
    axum::extract::Path(username): axum::extract::Path<String>,
    axum::extract::State(state): axum::extract::State<crate::AppState>,
) -> Result<axum::response::Response, crate::error::AppError> {
    let user = crate::db::users::UserRow::find_by_username(&state.db, &username)
        .await?
        .ok_or_else(|| crate::error::AppError::NotFound(format!("User {}", username)))?;

    let actor_row = crate::db::actors::ActorRow::find_by_user_id(&state.db, user.id)
        .await?
        .ok_or_else(|| crate::error::AppError::NotFound("AP actor".to_string()))?;

    // Generate RSA keypair on-the-fly if not yet stored
    let rsa_public_pem = if let Some(ref pem) = actor_row.rsa_public_key_pem {
        Some(pem.clone())
    } else {
        let (private_pem, public_pem) = super::signatures::generate_rsa_keypair()
            .map_err(|e| crate::error::AppError::Internal(e))?;
        crate::db::actors::ActorRow::update_rsa_keys(
            &state.db,
            user.id,
            &private_pem,
            &public_pem,
        ).await
            .map_err(|e| crate::error::AppError::Internal(e.to_string()))?;
        tracing::info!("Generated RSA keypair for @{}", username);
        Some(public_pem)
    };

    let mut actor = ApActor::from_hex(
        &username,
        Some(user.display_name),
        Some(user.bio),
        &actor_row.public_key,
    ).map_err(crate::error::AppError::Internal)?;

    // Inject alsoKnownAs from the database
    let aka: Vec<String> = serde_json::from_value(actor_row.also_known_as.clone())
        .unwrap_or_default();
    actor.also_known_as = aka;

    // If RSA key is available, replace the publicKey with the RSA key
    // (Mastodon and most AP implementations expect RSA for HTTP Signatures)
    let mut doc = actor.to_activitystreams();
    if let Some(rsa_pem) = rsa_public_pem {
        let key_id = format!("{}#main-key", actor.id);
        doc["publicKey"] = serde_json::json!({
            "id": key_id,
            "owner": actor.id,
            "publicKeyPem": rsa_pem,
        });
    }

    // Add sharedInbox endpoint (Mastodon expects this)
    doc["endpoints"] = serde_json::json!({
        "sharedInbox": format!("https://{}/inbox", crate::activitypub::actor::ap_domain())
    });

    // Return with proper ActivityPub Content-Type (required by GoToSocial, Akkoma, etc.)
    let body = serde_json::to_string(&doc).unwrap_or_default();
    let mut resp = axum::response::Response::new(axum::body::Body::from(body));
    resp.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static("application/activity+json; charset=utf-8"),
    );
    Ok(resp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_secret_hex() -> String {
        let sk = ed25519::generate_secret();
        ed25519::secret_to_hex(&sk)
    }

    #[test]
    fn test_actor_creation() {
        let hex = test_secret_hex();
        let actor = ApActor::from_hex("alice", Some("Alice".to_string()), None, &hex).unwrap();
        assert_eq!(actor.preferred_username, "alice");
        assert!(actor.id.starts_with("https://bytescape.social/@alice"));
        assert!(actor.public_key.public_key_pem.contains("BEGIN PUBLIC KEY"));
    }

    #[test]
    fn test_activitystreams_no_secret() {
        let hex = test_secret_hex();
        let actor = ApActor::from_hex("bob", None, None, &hex).unwrap();
        let doc = actor.to_activitystreams();
        assert_eq!(doc["type"], "Person");
        assert!(doc.get("secretKeyHex").is_none());
    }

    #[test]
    fn test_pem_structure() {
        let sk = ed25519::generate_secret();
        let pk = ed25519::secret_to_public(&sk);
        let pk_bytes = ed25519::public_to_bytes(&pk);
        let pem = ed25519_public_key_to_pem(&pk_bytes);
        assert!(pem.starts_with("-----BEGIN PUBLIC KEY-----"));
        assert!(pem.ends_with("-----END PUBLIC KEY-----\n"));
    }
}
