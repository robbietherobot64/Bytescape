use sqlx::{FromRow, PgPool};
use chrono::{DateTime, Utc};

/// In-flight OAuth session. Stores PKCE verifier + DPoP key between
/// the authorize and callback steps, keyed by the `state` parameter.
#[derive(Debug, Clone, FromRow)]
pub struct OAuthSessionRow {
    pub state_param: String,
    pub code_verifier: String,
    pub dpop_private_key: String,
    pub redirect_after: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

impl OAuthSessionRow {
    /// Insert a new in-flight OAuth session.
    pub async fn create(
        pool: &PgPool,
        state_param: &str,
        code_verifier: &str,
        dpop_private_key: &str,
        redirect_after: Option<&str>,
        expires_at: DateTime<Utc>,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            "INSERT INTO oauth_sessions (state_param, code_verifier, dpop_private_key, redirect_after, expires_at)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING *",
        )
        .bind(state_param)
        .bind(code_verifier)
        .bind(dpop_private_key)
        .bind(redirect_after)
        .bind(expires_at)
        .fetch_one(pool)
        .await
    }

    /// Look up and consume (delete) an OAuth session by state_param.
    ///
    /// Returns `None` if not found or expired. Deletes after reading to
    /// prevent replay attacks.
    pub async fn consume(
        pool: &PgPool,
        state_param: &str,
    ) -> Result<Option<Self>, sqlx::Error> {
        let row: Option<Self> = sqlx::query_as(
            "DELETE FROM oauth_sessions
             WHERE state_param = $1 AND expires_at > NOW()
             RETURNING *",
        )
        .bind(state_param)
        .fetch_optional(pool)
        .await?;

        Ok(row)
    }

    /// Delete expired sessions (garbage collection).
    pub async fn delete_expired(pool: &PgPool) -> Result<u64, sqlx::Error> {
        let result = sqlx::query("DELETE FROM oauth_sessions WHERE expires_at <= NOW()")
            .execute(pool)
            .await?;
        Ok(result.rows_affected())
    }
}
