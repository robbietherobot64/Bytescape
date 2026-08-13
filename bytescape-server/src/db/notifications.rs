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
    pub subject_text: Option<String>,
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

    /// List a user's notifications, newest first, optionally narrowed to a
    /// single notification type (FR-25: filter by type). Keyset-paginated on
    /// `created_at` via the `cursor` timestamp.
    pub async fn list_for_user(
        pool: &PgPool,
        user_did: &str,
        ntype: Option<&str>,
        limit: i64,
        cursor: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<Vec<Self>, sqlx::Error> {
        let limit = limit.clamp(1, 100);
        // Fetch limit + 1 rows so callers can detect whether more pages exist
        // (the API handler computes `has_more = rows.len() > limit`).
        let fetch = limit + 1;
        match (ntype, cursor) {
            (Some(t), Some(c)) => sqlx::query_as(
                "SELECT * FROM notifications
                 WHERE user_did = $1 AND type = $2 AND created_at < $3
                 ORDER BY created_at DESC LIMIT $4",
            )
            .bind(user_did).bind(t).bind(c).bind(fetch).fetch_all(pool).await,
            (Some(t), None) => sqlx::query_as(
                "SELECT * FROM notifications
                 WHERE user_did = $1 AND type = $2
                 ORDER BY created_at DESC LIMIT $3",
            )
            .bind(user_did).bind(t).bind(fetch).fetch_all(pool).await,
            (None, Some(c)) => sqlx::query_as(
                "SELECT * FROM notifications
                 WHERE user_did = $1 AND created_at < $2
                 ORDER BY created_at DESC LIMIT $3",
            )
            .bind(user_did).bind(c).bind(fetch).fetch_all(pool).await,
            (None, None) => sqlx::query_as(
                "SELECT * FROM notifications
                 WHERE user_did = $1
                 ORDER BY created_at DESC LIMIT $2",
            )
            .bind(user_did).bind(fetch).fetch_all(pool).await,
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

    /// Insert a notification unless the recipient muted the actor (FR-26:
    /// mutes suppress notifications). Returns the created row, or `None` when
    /// suppressed or when `actor_did == user_did` (no self-notifications).
    pub async fn insert(
        pool: &PgPool,
        user_did: &str,
        notification_type: &str,
        actor_did: &str,
        subject_uri: Option<&str>,
        subject_text: Option<&str>,
    ) -> Result<Option<Self>, sqlx::Error> {
        if user_did == actor_did {
            return Ok(None);
        }
        let muted: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM muted_accounts WHERE user_did = $1 AND muted_did = $2)")
                .bind(user_did)
                .bind(actor_did)
                .fetch_one(pool)
                .await?;
        if muted {
            return Ok(None);
        }
        let row = sqlx::query_as(
            "INSERT INTO notifications (user_did, type, actor_did, subject_uri, subject_text)
             VALUES ($1, $2, $3, $4, $5) RETURNING *",
        )
        .bind(user_did)
        .bind(notification_type)
        .bind(actor_did)
        .bind(subject_uri)
        .bind(subject_text)
        .fetch_one(pool)
        .await?;
        Ok(Some(row))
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