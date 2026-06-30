use sqlx::PgPool;
use uuid::Uuid;
use chrono::{DateTime, Utc};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct CrossPostRow {
    pub id: Uuid,
    pub post_id: Uuid,
    pub user_id: Uuid,
    pub platform: String,
    pub external_url: String,
    pub created_at: DateTime<Utc>,
}

impl CrossPostRow {
    pub async fn create(
        pool: &PgPool,
        post_id: Uuid,
        user_id: Uuid,
        platform: &str,
        external_url: &str,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            INSERT INTO cross_posts (post_id, user_id, platform, external_url)
            VALUES ($1, $2, $3, $4)
            RETURNING *
            "#,
        )
        .bind(post_id)
        .bind(user_id)
        .bind(platform)
        .bind(external_url)
        .fetch_one(pool)
        .await
    }

    pub async fn find_by_post(
        pool: &PgPool,
        post_id: Uuid,
    ) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM cross_posts WHERE post_id = $1 ORDER BY created_at DESC",
        )
        .bind(post_id)
        .fetch_all(pool)
        .await
    }

    pub async fn delete_by_post(
        pool: &PgPool,
        post_id: Uuid,
    ) -> Result<u64, sqlx::Error> {
        let result = sqlx::query("DELETE FROM cross_posts WHERE post_id = $1")
            .bind(post_id)
            .execute(pool)
            .await?;
        Ok(result.rows_affected())
    }
}
