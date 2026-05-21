//! Incoming followers (cached from AP).

use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct FollowerRow {
    pub id: Uuid,
    pub actor_id: String,
    pub inbox_url: String,
    pub user_id: Uuid,
    pub accepted: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl FollowerRow {
    pub async fn create(
        pool: &PgPool,
        actor_id: &str,
        inbox_url: &str,
        user_id: Uuid,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            INSERT INTO followers (actor_id, inbox_url, user_id)
            VALUES ($1, $2, $3)
            ON CONFLICT (actor_id, user_id) DO UPDATE SET accepted = true
            RETURNING *
            "#,
        )
        .bind(actor_id)
        .bind(inbox_url)
        .bind(user_id)
        .fetch_one(pool)
        .await
    }

    pub async fn list_by_user(pool: &PgPool, user_id: Uuid) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM followers WHERE user_id = $1 ORDER BY created_at DESC")
            .bind(user_id)
            .fetch_all(pool)
            .await
    }

    pub async fn remove(
        pool: &PgPool,
        actor_id: &str,
        user_id: Uuid,
    ) -> Result<bool, sqlx::Error> {
        let r = sqlx::query("DELETE FROM followers WHERE actor_id = $1 AND user_id = $2")
            .bind(actor_id)
            .bind(user_id)
            .execute(pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }

    pub async fn inboxes_for_user(
        pool: &PgPool,
        user_id: Uuid,
    ) -> Result<Vec<String>, sqlx::Error> {
        let rows: Vec<(String,)> =
            sqlx::query_as("SELECT inbox_url FROM followers WHERE user_id = $1 AND accepted = true")
                .bind(user_id)
                .fetch_all(pool)
                .await?;
        Ok(rows.into_iter().map(|r| r.0).collect())
    }
}
