#![allow(dead_code)]

use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct NotificationRow {
    pub id: Uuid,
    pub user_did: String,
    pub r#type: String,
    pub actor_did: String,
    pub subject_uri: Option<String>,
    pub read: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl NotificationRow {
    pub async fn create(
        pool: &PgPool,
        user_did: &str,
        notification_type: &str,
        actor_did: &str,
        subject_uri: Option<&str>,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            "INSERT INTO notifications (user_did, type, actor_did, subject_uri)
             VALUES ($1, $2, $3, $4) RETURNING *",
        )
        .bind(user_did)
        .bind(notification_type)
        .bind(actor_did)
        .bind(subject_uri)
        .fetch_one(pool)
        .await
    }

    pub async fn list_for_user(
        pool: &PgPool,
        user_did: &str,
        limit: i64,
        cursor: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<Vec<Self>, sqlx::Error> {
        match cursor {
            Some(c) => sqlx::query_as("SELECT * FROM notifications WHERE user_did = $1 AND created_at < $2 ORDER BY created_at DESC LIMIT $3")
                .bind(user_did).bind(c).bind(limit).fetch_all(pool).await,
            None => sqlx::query_as("SELECT * FROM notifications WHERE user_did = $1 ORDER BY created_at DESC LIMIT $2")
                .bind(user_did).bind(limit).fetch_all(pool).await,
        }
    }

    pub async fn unread_count(pool: &PgPool, user_did: &str) -> Result<i64, sqlx::Error> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM notifications WHERE user_did = $1 AND read = FALSE")
            .bind(user_did).fetch_one(pool).await?;
        Ok(row.0)
    }

    pub async fn mark_read(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE notifications SET read = TRUE WHERE id = $1")
            .bind(id).execute(pool).await?;
        Ok(())
    }

    pub async fn mark_all_read(pool: &PgPool, user_did: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE notifications SET read = TRUE WHERE user_did = $1 AND read = FALSE")
            .bind(user_did).execute(pool).await?;
        Ok(())
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct MutedAccountRow {
    pub id: Uuid,
    pub user_did: String,
    pub muted_did: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl MutedAccountRow {
    pub async fn mute(pool: &PgPool, user_did: &str, muted_did: &str) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO muted_accounts (user_did, muted_did) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        )
        .bind(user_did).bind(muted_did).execute(pool).await?;
        Ok(())
    }

    pub async fn unmute(pool: &PgPool, user_did: &str, muted_did: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM muted_accounts WHERE user_did = $1 AND muted_did = $2")
            .bind(user_did).bind(muted_did).execute(pool).await?;
        Ok(())
    }

    pub async fn list_muted(pool: &PgPool, user_did: &str) -> Result<Vec<String>, sqlx::Error> {
        let rows: Vec<(String,)> = sqlx::query_as("SELECT muted_did FROM muted_accounts WHERE user_did = $1")
            .bind(user_did).fetch_all(pool).await?;
        Ok(rows.into_iter().map(|r| r.0).collect())
    }

    pub async fn is_muted(pool: &PgPool, user_did: &str, muted_did: &str) -> Result<bool, sqlx::Error> {
        let row: (bool,) = sqlx::query_as("SELECT EXISTS(SELECT 1 FROM muted_accounts WHERE user_did = $1 AND muted_did = $2)")
            .bind(user_did).bind(muted_did).fetch_one(pool).await?;
        Ok(row.0)
    }
}