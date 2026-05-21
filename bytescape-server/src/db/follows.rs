//! Outgoing follows / subscriptions.

use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct FollowRow {
    pub id: Uuid,
    pub follower_id: Uuid,
    pub followed_actor: String,
    pub follow_type: String,
    pub label: Option<String>,
    pub ap_kind: Option<String>,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl FollowRow {
    pub async fn create(
        pool: &PgPool,
        follower_id: Uuid,
        followed_actor: &str,
        follow_type: &str,
        label: Option<&str>,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            INSERT INTO follows (follower_id, followed_actor, follow_type, label)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (follower_id, followed_actor) DO UPDATE
                SET status = 'pending', follow_type = $3, label = $4
            RETURNING *
            "#,
        )
        .bind(follower_id)
        .bind(followed_actor)
        .bind(follow_type)
        .bind(label)
        .fetch_one(pool)
        .await
    }

    pub async fn list_by_user(pool: &PgPool, user_id: Uuid) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM follows WHERE follower_id = $1 ORDER BY created_at DESC")
            .bind(user_id)
            .fetch_all(pool)
            .await
    }

    pub async fn delete(
        pool: &PgPool,
        id: Uuid,
        follower_id: Uuid,
    ) -> Result<bool, sqlx::Error> {
        let r = sqlx::query("DELETE FROM follows WHERE id = $1 AND follower_id = $2")
            .bind(id)
            .bind(follower_id)
            .execute(pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }

    pub async fn set_status(
        pool: &PgPool,
        id: Uuid,
        status: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE follows SET status = $1 WHERE id = $2")
            .bind(status)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }
}
