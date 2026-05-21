//! Outbound ActivityPub delivery queue.

use sqlx::PgPool;
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct DeliveryRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub activity: Value,
    pub inbox_url: String,
    pub retries: i32,
    pub max_retries: i32,
    pub last_error: Option<String>,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub next_retry_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl DeliveryRow {
    pub async fn enqueue(
        pool: &PgPool,
        user_id: Uuid,
        activity: &Value,
        inbox_url: &str,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            INSERT INTO delivery_queue (user_id, activity, inbox_url)
            VALUES ($1, $2, $3)
            RETURNING *
            "#,
        )
        .bind(user_id)
        .bind(activity)
        .bind(inbox_url)
        .fetch_one(pool)
        .await
    }

    pub async fn pending(pool: &PgPool) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            r#"
            SELECT * FROM delivery_queue
            WHERE status = 'pending'
            AND (next_retry_at IS NULL OR next_retry_at <= NOW())
            ORDER BY created_at ASC
            LIMIT 50
            "#,
        )
        .fetch_all(pool)
        .await
    }

    pub async fn mark_delivering(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE delivery_queue SET status = 'delivering' WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn mark_completed(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE delivery_queue SET status = 'completed' WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn retry(
        pool: &PgPool,
        id: Uuid,
        error: &str,
        backoff_seconds: i64,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
            UPDATE delivery_queue
            SET status = 'pending', retries = retries + 1,
                last_error = $1, next_retry_at = NOW() + ($2 || ' seconds')::INTERVAL
            WHERE id = $3
            "#,
        )
        .bind(error)
        .bind(backoff_seconds)
        .bind(id)
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn mark_failed(pool: &PgPool, id: Uuid, error: &str) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE delivery_queue SET status = 'failed', last_error = $1 WHERE id = $2",
        )
        .bind(error)
        .bind(id)
        .execute(pool)
        .await?;
        Ok(())
    }
}
