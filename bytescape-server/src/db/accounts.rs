use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct LinkedAccountRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub provider: String,
    pub external_id: String,
    pub external_username: String,
    pub token_type: String,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub token_expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub scope: Option<String>,
    pub dpop_private_key: Option<String>,
    pub metadata: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl LinkedAccountRow {
    pub async fn create(
        pool: &PgPool,
        user_id: Uuid,
        provider: &str,
        external_id: &str,
        external_username: &str,
        access_token: &str,
        refresh_token: Option<&str>,
        token_expires_at: Option<chrono::DateTime<chrono::Utc>>,
        dpop_private_key: Option<&str>,
        scope: Option<&str>,
        metadata: &serde_json::Value,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            INSERT INTO linked_accounts
                (user_id, provider, external_id, external_username, access_token, refresh_token,
                 token_expires_at, dpop_private_key, scope, metadata)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            ON CONFLICT (user_id, provider, external_id)
            DO UPDATE SET
                access_token = EXCLUDED.access_token,
                refresh_token = EXCLUDED.refresh_token,
                token_expires_at = EXCLUDED.token_expires_at,
                dpop_private_key = EXCLUDED.dpop_private_key,
                scope = EXCLUDED.scope,
                metadata = EXCLUDED.metadata,
                updated_at = NOW()
            RETURNING *
            "#,
        )
        .bind(user_id)
        .bind(provider)
        .bind(external_id)
        .bind(external_username)
        .bind(access_token)
        .bind(refresh_token)
        .bind(token_expires_at)
        .bind(dpop_private_key)
        .bind(scope)
        .bind(metadata)
        .fetch_one(pool)
        .await
    }

    pub async fn find_by_user(pool: &PgPool, user_id: Uuid) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM linked_accounts WHERE user_id = $1 ORDER BY created_at DESC",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await
    }

    pub async fn find_by_provider(
        pool: &PgPool,
        user_id: Uuid,
        provider: &str,
    ) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM linked_accounts WHERE user_id = $1 AND provider = $2 ORDER BY created_at DESC",
        )
        .bind(user_id)
        .bind(provider)
        .fetch_all(pool)
        .await
    }

    pub async fn find_all_by_provider(
        pool: &PgPool,
        provider: &str,
    ) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM linked_accounts WHERE provider = $1 ORDER BY created_at DESC",
        )
        .bind(provider)
        .fetch_all(pool)
        .await
    }

    pub async fn find_by_id(pool: &PgPool, id: Uuid) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM linked_accounts WHERE id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await
    }

    pub async fn delete(pool: &PgPool, id: Uuid, user_id: Uuid) -> Result<u64, sqlx::Error> {
        let result = sqlx::query("DELETE FROM linked_accounts WHERE id = $1 AND user_id = $2")
            .bind(id)
            .bind(user_id)
            .execute(pool)
            .await?;
        Ok(result.rows_affected())
    }
}
