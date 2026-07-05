//! AP Actor database operations.

use sqlx::PgPool;
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ActorRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub username: String,
    pub domain: String,
    pub public_key: String,
    pub also_known_as: Value,
    pub inbox_count: i32,
    pub outbox_count: i32,
    pub followers_count: i32,
    pub following_count: i32,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub rsa_private_key: Option<String>,
    pub rsa_public_key_pem: Option<String>,
}

impl ActorRow {
    pub async fn create(
        pool: &PgPool,
        user_id: Uuid,
        username: &str,
        domain: &str,
        public_key: &str,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            INSERT INTO ap_actors (user_id, username, domain, public_key)
            VALUES ($1, $2, $3, $4)
            RETURNING *
            "#,
        )
        .bind(user_id)
        .bind(username)
        .bind(domain)
        .bind(public_key)
        .fetch_one(pool)
        .await
    }

    pub async fn find_by_id(pool: &PgPool, id: Uuid) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM ap_actors WHERE id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await
    }

    pub async fn find_by_username(pool: &PgPool, username: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM ap_actors WHERE username = $1")
            .bind(username)
            .fetch_optional(pool)
            .await
    }

    pub async fn find_by_user_id(pool: &PgPool, user_id: Uuid) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM ap_actors WHERE user_id = $1")
            .bind(user_id)
            .fetch_optional(pool)
            .await
    }

    pub async fn add_also_known_as(
        pool: &PgPool,
        user_id: Uuid,
        uri: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
            UPDATE ap_actors
            SET also_known_as = also_known_as || $1::jsonb
            WHERE user_id = $2
            "#,
        )
        .bind(serde_json::json!([uri]))
        .bind(user_id)
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn increment_outbox(pool: &PgPool, user_id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE ap_actors SET outbox_count = outbox_count + 1 WHERE user_id = $1")
            .bind(user_id)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn increment_followers(pool: &PgPool, user_id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE ap_actors SET followers_count = followers_count + 1 WHERE user_id = $1")
            .bind(user_id)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn increment_following(pool: &PgPool, user_id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE ap_actors SET following_count = following_count + 1 WHERE user_id = $1")
            .bind(user_id)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn update_rsa_keys(
        pool: &PgPool,
        user_id: Uuid,
        private_pem: &str,
        public_pem: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE ap_actors SET rsa_private_key = $1, rsa_public_key_pem = $2 WHERE user_id = $3",
        )
        .bind(private_pem)
        .bind(public_pem)
        .bind(user_id)
        .execute(pool)
        .await?;
        Ok(())
    }
}
