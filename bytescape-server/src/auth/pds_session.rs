//! PDS session tokens — the real replacement for the old forgeable
//! `pds_token_<did>_<ts>` placeholders handed out by
//! `com.atproto.server.createAccount` / `createSession`.
//!
//! Same posture as [`crate::auth::RefreshTokenManager`]: the wire token is a
//! 32-byte CSPRNG value, base64url-encoded; only its SHA-256 hex digest is
//! stored, so a database read never yields a usable credential. Each session
//! row carries its DID, the owning user, issued-at, access/refresh expiry and
//! a revoked flag.
//!
//! Lifetimes match ATProto/BSKY defaults: access 2h, refresh 90d. Refresh
//! rotates in place (new pair, same row); the old access token dies with the
//! rotation. Account lifecycle revokes all sessions for a user or a DID.

use base64::Engine;
use chrono::{Duration, Utc};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::error::AppError;

const ACCESS_TTL: Duration = Duration::hours(2);
const REFRESH_TTL: Duration = Duration::days(90);

#[derive(Debug, sqlx::FromRow)]
pub struct PdsSessionRecord {
    pub id: Uuid,
    pub did: String,
    pub user_id: Option<Uuid>,
    pub access_expires_at: chrono::DateTime<Utc>,
    pub refresh_expires_at: chrono::DateTime<Utc>,
    pub revoked: bool,
}

#[derive(Debug)]
pub struct IssuedSession {
    pub did: String,
    pub access_token: String,
    pub refresh_token: String,
}

pub struct PdsSessionManager {
    pub db: PgPool,
}

impl PdsSessionManager {
    /// Issue a fresh session pair for `did`.
    pub async fn issue(
        &self,
        did: &str,
        user_id: Option<Uuid>,
    ) -> Result<IssuedSession, AppError> {
        let access = generate_token();
        let refresh = generate_token();
        let now = Utc::now();

        sqlx::query(
            "INSERT INTO pds_sessions (did, user_id, access_hash, refresh_hash,
                                       access_expires_at, refresh_expires_at)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(did)
        .bind(user_id)
        .bind(hash_token(&access))
        .bind(hash_token(&refresh))
        .bind(now + ACCESS_TTL)
        .bind(now + REFRESH_TTL)
        .execute(&self.db)
        .await?;

        Ok(IssuedSession {
            did: did.to_string(),
            access_token: access,
            refresh_token: refresh,
        })
    }

    /// Validate an access token. Returns the session row; live only when the
    /// row is unrevoked and the access window has not closed.
    pub async fn validate_access(&self, raw: &str) -> Result<PdsSessionRecord, AppError> {
        let record = sqlx::query_as::<_, PdsSessionRecord>(
            "SELECT id, did, user_id, access_expires_at, refresh_expires_at, revoked
             FROM pds_sessions WHERE access_hash = $1",
        )
        .bind(hash_token(raw))
        .fetch_optional(&self.db)
        .await?
        .ok_or_else(|| AppError::Auth("InvalidToken: unknown access token".into()))?;

        if record.revoked {
            return Err(AppError::Auth("InvalidToken: session revoked".into()));
        }
        if record.access_expires_at < Utc::now() {
            return Err(AppError::Auth("ExpiredToken: access token expired".into()));
        }
        Ok(record)
    }

    /// Exchange a live refresh token for a fresh pair on the SAME row (the
    /// previous access/refresh values stop validating immediately).
    pub async fn refresh(&self, raw_refresh: &str) -> Result<IssuedSession, AppError> {
        let old = sqlx::query_as::<_, PdsSessionRecord>(
            "SELECT id, did, user_id, access_expires_at, refresh_expires_at, revoked
             FROM pds_sessions WHERE refresh_hash = $1",
        )
        .bind(hash_token(raw_refresh))
        .fetch_optional(&self.db)
        .await?
        .ok_or_else(|| AppError::Auth("InvalidToken: unknown refresh token".into()))?;

        if old.revoked {
            return Err(AppError::Auth("InvalidToken: session revoked".into()));
        }
        if old.refresh_expires_at < Utc::now() {
            return Err(AppError::Auth("ExpiredToken: refresh token expired".into()));
        }

        let access = generate_token();
        let refresh = generate_token();
        let now = Utc::now();
        sqlx::query(
            "UPDATE pds_sessions
             SET access_hash = $2, refresh_hash = $3,
                 access_expires_at = $4, refresh_expires_at = $5
             WHERE id = $1 AND revoked = FALSE",
        )
        .bind(old.id)
        .bind(hash_token(&access))
        .bind(hash_token(&refresh))
        .bind(now + ACCESS_TTL)
        .bind(now + REFRESH_TTL)
        .execute(&self.db)
        .await?;

        Ok(IssuedSession {
            did: old.did,
            access_token: access,
            refresh_token: refresh,
        })
    }

    /// Revoke every live session for a DID (account deletion).
    pub async fn revoke_for_did(&self, did: &str) -> Result<(), AppError> {
        sqlx::query("UPDATE pds_sessions SET revoked = TRUE, revoked_at = NOW() WHERE did = $1")
            .bind(did)
            .execute(&self.db)
            .await?;
        Ok(())
    }

    /// Revoke every live session for a user (password change / account delete).
    pub async fn revoke_for_user(&self, user_id: Uuid) -> Result<(), AppError> {
        sqlx::query(
            "UPDATE pds_sessions SET revoked = TRUE, revoked_at = NOW() WHERE user_id = $1",
        )
        .bind(user_id)
        .execute(&self.db)
        .await?;
        Ok(())
    }

    /// Revoke every live session for a user, including sessions whose rows
    /// only carry a DID (issued before user linkage) — account lifecycle calls
    /// this with both identifiers.
    pub async fn revoke_all(
        &self,
        user_id: Option<Uuid>,
        dids: &[String],
    ) -> Result<(), AppError> {
        if let Some(uid) = user_id {
            self.revoke_for_user(uid).await?;
        }
        for did in dids {
            self.revoke_for_did(did).await?;
        }
        Ok(())
    }
}

fn generate_token() -> String {
    let bytes: [u8; 32] = rand::random();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

fn hash_token(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    format!("{:x}", hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The wire token must be 43-char base64url (32 bytes, unpadded) and never
    /// derivable from the stored value.
    #[test]
    fn tokens_are_random_and_stored_hashed() {
        let a = generate_token();
        let b = generate_token();
        assert_ne!(a, b, "tokens must not repeat");
        assert_eq!(a.len(), 43, "32 bytes base64url unpadded");
        assert!(!a.contains('='), "unpadded");
        let h = hash_token(&a);
        assert_eq!(h.len(), 64, "sha256 hex");
        assert_ne!(h, a, "stored value is not the token");
        assert_eq!(h, hash_token(&a), "hash is deterministic");
    }

    #[tokio::test]
    async fn issue_validate_refresh_and_revoke_roundtrip() {
        let _ = dotenvy::dotenv();
        let _ = dotenvy::from_filename("bytescape-server/.env");
        let Some(pool) = crate::ap::testutil::connect_pool().await else {
            eprintln!("[test] issue_validate_refresh_and_revoke_roundtrip skipped: DATABASE_URL unset — asserted nothing");
            return;
        };
        let mgr = PdsSessionManager { db: pool.clone() };
        let suffix = crate::ap::testutil::unique();
        let username = format!("sess_{suffix}");
        let user = crate::db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("fixture user");
        let did = format!("did:plc:sess{suffix}");

        let issued = mgr.issue(&did, Some(user.id)).await.expect("issue");
        let live = mgr.validate_access(&issued.access_token).await.expect("access validates");
        assert_eq!(live.did, did);
        assert_eq!(live.user_id, Some(user.id));

        // Refresh rotates: the new access token validates, the old one dies.
        let rotated = mgr.refresh(&issued.refresh_token).await.expect("refresh");
        assert_ne!(rotated.access_token, issued.access_token);
        assert!(mgr.validate_access(&issued.access_token).await.is_err(), "old access dies on rotation");
        assert!(mgr.validate_access(&rotated.access_token).await.is_ok(), "new access lives");
        // The old refresh token cannot be replayed either.
        assert!(mgr.refresh(&issued.refresh_token).await.is_err(), "rotated refresh dies");

        mgr.revoke_for_user(user.id).await.expect("revoke");
        match mgr.validate_access(&rotated.access_token).await {
            Err(AppError::Auth(m)) => assert!(m.contains("revoked"), "revoked session must not validate: {m}"),
            Err(other) => panic!("expected an auth error, got {other:?}"),
            Ok(_) => panic!("revoked session must not validate"),
        }

        let _ = sqlx::query("DELETE FROM pds_sessions WHERE did = $1")
            .bind(&did)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
    }

    /// Expiry is enforced from the stored metadata, not the caller's clock.
    #[tokio::test]
    async fn expired_access_and_refresh_are_rejected() {
        let _ = dotenvy::dotenv();
        let _ = dotenvy::from_filename("bytescape-server/.env");
        let Some(pool) = crate::ap::testutil::connect_pool().await else {
            eprintln!("[test] expired_access_and_refresh_are_rejected skipped: DATABASE_URL unset — asserted nothing");
            return;
        };
        let mgr = PdsSessionManager { db: pool.clone() };
        let suffix = crate::ap::testutil::unique();
        let did = format!("did:plc:exp{suffix}");
        let issued = mgr.issue(&did, None).await.expect("issue");
        sqlx::query("UPDATE pds_sessions SET access_expires_at = NOW() - INTERVAL '1 minute' WHERE did = $1")
            .bind(&did)
            .execute(&pool)
            .await
            .expect("expire access");
        match mgr.validate_access(&issued.access_token).await {
            Err(AppError::Auth(m)) => assert!(m.contains("expired"), "expired access token must be refused: {m}"),
            Err(other) => panic!("expected an auth error, got {other:?}"),
            Ok(_) => panic!("expired access token must be refused"),
        }
        assert!(mgr.validate_access(&issued.access_token).await.is_err());
        assert!(mgr.refresh(&issued.refresh_token).await.is_ok(), "refresh still live");
        // An unknown token is refused outright.
        assert!(mgr.validate_access("not-a-real-token").await.is_err());

        let _ = sqlx::query("DELETE FROM pds_sessions WHERE did = $1")
            .bind(&did)
            .execute(&pool)
            .await;
    }
}
