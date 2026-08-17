//! Feed source subscriptions (BYTES-56 / FR-10).
//!
//! Persists the user's per-source feed selections for the Feeds, Hashtags and
//! Subscriptions sidebar categories. "Following" is derived from
//! `appview_follows` and has no row here.

#![allow(dead_code)]

use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct FeedSourceRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub source_type: String,
    pub target: String,
    pub label: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl FeedSourceRow {
    /// List every source subscription for a user, oldest first.
    pub async fn list_by_user(pool: &PgPool, user_id: Uuid) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT id, user_id, source_type, target, label, created_at
             FROM feed_sources
             WHERE user_id = $1
             ORDER BY created_at ASC",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await
    }

    /// Add a source subscription. Idempotent: a duplicate (user, type, target)
    /// is a no-op that returns the existing row.
    pub async fn upsert(
        pool: &PgPool,
        user_id: Uuid,
        source_type: &str,
        target: &str,
        label: &str,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            "INSERT INTO feed_sources (user_id, source_type, target, label)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (user_id, source_type, target) DO UPDATE SET label = $4
             RETURNING id, user_id, source_type, target, label, created_at",
        )
        .bind(user_id)
        .bind(source_type)
        .bind(target)
        .bind(label)
        .fetch_one(pool)
        .await
    }

    /// Find a single source subscription by its UUID.
    pub async fn find_by_id(pool: &PgPool, id: Uuid) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT id, user_id, source_type, target, label, created_at
             FROM feed_sources
             WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(pool)
        .await
    }

    /// Remove a source subscription by its UUID, scoped to the owning user.
    /// Returns true when a row was deleted.
    pub async fn delete_by_id(
        pool: &PgPool,
        user_id: Uuid,
        id: Uuid,
    ) -> Result<bool, sqlx::Error> {
        let res = sqlx::query(
            "DELETE FROM feed_sources WHERE id = $1 AND user_id = $2",
        )
        .bind(id)
        .bind(user_id)
        .execute(pool)
        .await?;
        Ok(res.rows_affected() > 0)
    }

    /// Remove a source subscription. Returns true when a row was deleted.
    pub async fn delete(
        pool: &PgPool,
        user_id: Uuid,
        source_type: &str,
        target: &str,
    ) -> Result<bool, sqlx::Error> {
        let res = sqlx::query(
            "DELETE FROM feed_sources WHERE user_id = $1 AND source_type = $2 AND target = $3",
        )
        .bind(user_id)
        .bind(source_type)
        .bind(target)
        .execute(pool)
        .await?;
        Ok(res.rows_affected() > 0)
    }
}
