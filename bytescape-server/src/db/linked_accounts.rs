#![allow(dead_code)]

use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct LinkedAccountRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub provider: String,
    pub external_id: String,
    pub external_username: Option<String>,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub token_expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pub dpop_private_key: Option<String>,
    pub metadata: Option<serde_json::Value>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl LinkedAccountRow {
    #[allow(clippy::too_many_arguments)]
    pub async fn create(
        pool: &PgPool,
        user_id: Uuid,
        provider: &str,
        external_id: &str,
        external_username: Option<&str>,
        access_token: Option<&str>,
        refresh_token: Option<&str>,
        dpop_private_key: Option<&str>,
        metadata: Option<&serde_json::Value>,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            "INSERT INTO linked_accounts (user_id, provider, external_id, external_username, access_token, refresh_token, dpop_private_key, metadata)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (user_id, provider, external_id) DO UPDATE SET
                external_username = COALESCE($4, linked_accounts.external_username),
                access_token = COALESCE($5, linked_accounts.access_token),
                refresh_token = COALESCE($6, linked_accounts.refresh_token),
                dpop_private_key = COALESCE($7, linked_accounts.dpop_private_key),
                metadata = COALESCE($8, linked_accounts.metadata),
                updated_at = NOW()
             RETURNING *",
        )
        .bind(user_id)
        .bind(provider)
        .bind(external_id)
        .bind(external_username)
        .bind(access_token)
        .bind(refresh_token)
        .bind(dpop_private_key)
        .bind(metadata)
        .fetch_one(pool)
        .await
    }

    pub async fn find_by_user_id(
        pool: &PgPool,
        user_id: Uuid,
    ) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM linked_accounts WHERE user_id = $1")
            .bind(user_id)
            .fetch_all(pool)
            .await
    }

    pub async fn find_by_provider_external(
        pool: &PgPool,
        provider: &str,
        external_id: &str,
    ) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM linked_accounts WHERE provider = $1 AND external_id = $2")
            .bind(provider)
            .bind(external_id)
            .fetch_optional(pool)
            .await
    }

    pub async fn delete(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM linked_accounts WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }
}