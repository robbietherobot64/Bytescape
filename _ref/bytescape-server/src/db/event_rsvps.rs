use sqlx::PgPool;
use uuid::Uuid;

use super::events::EventRow;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct EventRsvpRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub event_id: Uuid,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl EventRsvpRow {
    pub async fn upsert(
        pool: &PgPool,
        user_id: Uuid,
        event_id: Uuid,
        status: &str,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            INSERT INTO event_rsvps (user_id, event_id, status)
            VALUES ($1, $2, $3)
            ON CONFLICT (user_id, event_id) DO UPDATE SET
                status = EXCLUDED.status
            RETURNING *
            "#,
        )
        .bind(user_id)
        .bind(event_id)
        .bind(status)
        .fetch_one(pool)
        .await
    }

    pub async fn find(
        pool: &PgPool,
        user_id: Uuid,
        event_id: Uuid,
    ) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM event_rsvps WHERE user_id = $1 AND event_id = $2",
        )
        .bind(user_id)
        .bind(event_id)
        .fetch_optional(pool)
        .await
    }

    pub async fn list_for_user(
        pool: &PgPool,
        user_id: Uuid,
    ) -> Result<Vec<(Self, EventRow)>, sqlx::Error> {
        let rsvps = sqlx::query_as::<_, EventRsvpRow>(
            "SELECT * FROM event_rsvps WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await?;

        if rsvps.is_empty() {
            return Ok(vec![]);
        }

        let event_ids: Vec<Uuid> = rsvps.iter().map(|r| r.event_id).collect();

        let events = sqlx::query_as::<_, EventRow>(
            "SELECT * FROM events WHERE id = ANY($1) ORDER BY start_time ASC",
        )
        .bind(&event_ids)
        .fetch_all(pool)
        .await?;

        let mut result = Vec::new();
        for rsvp in rsvps {
            if let Some(event) = events.iter().find(|e| e.id == rsvp.event_id) {
                result.push((rsvp, event.clone()));
            }
        }
        Ok(result)
    }

    pub async fn delete(
        pool: &PgPool,
        user_id: Uuid,
        event_id: Uuid,
    ) -> Result<u64, sqlx::Error> {
        let result = sqlx::query(
            "DELETE FROM event_rsvps WHERE user_id = $1 AND event_id = $2",
        )
        .bind(user_id)
        .bind(event_id)
        .execute(pool)
        .await?;
        Ok(result.rows_affected())
    }
}
