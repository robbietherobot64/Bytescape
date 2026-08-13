#![allow(dead_code)]

use sqlx::{FromRow, PgPool};

#[derive(Debug, Clone, FromRow)]
pub struct EventRow {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub title: String,
    pub description: Option<String>,
    pub start_time: chrono::DateTime<chrono::Utc>,
    pub end_time: Option<chrono::DateTime<chrono::Utc>>,
    pub location: Option<serde_json::Value>,
    pub image_url: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl EventRow {
    pub async fn upsert(pool: &PgPool, row: &NewEvent) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO events (uri, cid, author_did, title, description, start_time, end_time, location, image_url, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW())
             ON CONFLICT (uri) DO UPDATE SET cid = $2, title = $4, description = $5, start_time = $6, end_time = $7, location = $8, image_url = $9, indexed_at = NOW()",
        )
        .bind(&row.uri).bind(&row.cid).bind(&row.author_did).bind(&row.title)
        .bind(&row.description).bind(row.start_time).bind(row.end_time)
        .bind(&row.location).bind(&row.image_url).bind(row.created_at)
        .execute(pool).await?;
        Ok(())
    }

    pub async fn find_by_uri(pool: &PgPool, uri: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM events WHERE uri = $1").bind(uri).fetch_optional(pool).await
    }

    pub async fn list_upcoming(
        pool: &PgPool,
        limit: i64,
        cursor: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<Vec<Self>, sqlx::Error> {
        match cursor {
            Some(c) => sqlx::query_as("SELECT * FROM events WHERE start_time >= NOW() AND start_time > $1 ORDER BY start_time ASC LIMIT $2")
                .bind(c).bind(limit).fetch_all(pool).await,
            None => sqlx::query_as("SELECT * FROM events WHERE start_time >= NOW() ORDER BY start_time ASC LIMIT $1")
                .bind(limit).fetch_all(pool).await,
        }
    }
}

pub struct NewEvent {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub title: String,
    pub description: Option<String>,
    pub start_time: chrono::DateTime<chrono::Utc>,
    pub end_time: Option<chrono::DateTime<chrono::Utc>>,
    pub location: Option<serde_json::Value>,
    pub image_url: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct EventRsvpRow {
    pub uri: String,
    pub cid: String,
    pub actor_did: String,
    pub event_uri: String,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl EventRsvpRow {
    pub async fn upsert(
        pool: &PgPool,
        uri: &str, cid: &str, actor_did: &str, event_uri: &str, status: &str, created_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO event_rsvps (uri, cid, actor_did, event_uri, status, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, NOW())
             ON CONFLICT (actor_did, event_uri) DO UPDATE SET status = $5, cid = $2, indexed_at = NOW()",
        )
        .bind(uri).bind(cid).bind(actor_did).bind(event_uri).bind(status).bind(created_at)
        .execute(pool).await?;
        Ok(())
    }

    pub async fn list_by_event(pool: &PgPool, event_uri: &str) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM event_rsvps WHERE event_uri = $1 ORDER BY created_at DESC")
            .bind(event_uri).fetch_all(pool).await
    }

    /// The viewer's RSVP row for one event (None when not RSVP'd).
    pub async fn find_by_actor_event(
        pool: &PgPool,
        actor_did: &str,
        event_uri: &str,
    ) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM event_rsvps WHERE actor_did = $1 AND event_uri = $2")
            .bind(actor_did)
            .bind(event_uri)
            .fetch_optional(pool)
            .await
    }

    /// Remove the viewer's RSVP for an event (clear RSVP).
    pub async fn delete_by_actor_event(
        pool: &PgPool,
        actor_did: &str,
        event_uri: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM event_rsvps WHERE actor_did = $1 AND event_uri = $2")
            .bind(actor_did)
            .bind(event_uri)
            .execute(pool)
            .await?;
        Ok(())
    }
}