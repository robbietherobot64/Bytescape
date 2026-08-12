//! Postgres-backed storage for the Bytescape-hosted PDS (AD-02:
//! `pds/storage.rs`).
//!
//! [`SqlxPostgresStorage`] is the persistence layer for PDS accounts. It
//! wraps the row-level helpers in `crate::db::pds` / `crate::db::users`; the
//! full repo storage (MST blocks, repo roots, firehose sequence) is a later
//! story and will live on the same struct.

use uuid::Uuid;

use crate::db::pds::PdsAccountRow;
use crate::db::users::UserRow;
use crate::db::DbPool;
use crate::error::{AppError, AppResult};

/// Postgres-backed storage for PDS data.
#[derive(Debug, Clone)]
pub struct SqlxPostgresStorage {
    pool: DbPool,
}

impl SqlxPostgresStorage {
    /// Create storage bound to a connection pool.
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }

    /// The underlying connection pool.
    pub fn pool(&self) -> &DbPool {
        &self.pool
    }

    /// Persist a new PDS account row.
    ///
    /// Returns [`AppError::Conflict`] on a duplicate handle or DID
    /// (Postgres unique-violation 23505).
    pub async fn create_pds_account(
        &self,
        did: &str,
        handle: &str,
        user_id: Uuid,
        signing_key_private: &[u8],
        signing_key_public: &str,
    ) -> AppResult<PdsAccountRow> {
        PdsAccountRow::create(
            &self.pool,
            did,
            handle,
            user_id,
            signing_key_private,
            signing_key_public,
        )
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref dbe) if dbe.code().as_deref() == Some("23505") => {
                AppError::Conflict(format!(
                    "handle {handle} or DID {did} is already registered"
                ))
            }
            other => AppError::Database(other),
        })
    }

    /// Link a user row to its DID (writes `users.did`).
    pub async fn set_user_did(&self, user_id: Uuid, did: &str) -> AppResult<()> {
        UserRow::set_did(&self.pool, user_id, did)
            .await
            .map_err(AppError::Database)
    }

    /// Look up a PDS account by handle (canonicalized).
    pub async fn find_account_by_handle(&self, handle: &str) -> AppResult<Option<PdsAccountRow>> {
        PdsAccountRow::find_by_handle(&self.pool, handle)
            .await
            .map_err(AppError::Database)
    }

    /// Look up a PDS account by its full DID.
    pub async fn find_account_by_did(&self, did: &str) -> AppResult<Option<PdsAccountRow>> {
        PdsAccountRow::find_by_did(&self.pool, did)
            .await
            .map_err(AppError::Database)
    }

    /// Look up a PDS account by the owning user id.
    pub async fn find_account_by_user_id(&self, user_id: Uuid) -> AppResult<Option<PdsAccountRow>> {
        PdsAccountRow::find_by_user_id(&self.pool, user_id)
            .await
            .map_err(AppError::Database)
    }
}
