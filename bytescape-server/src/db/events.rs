use sqlx::PgPool;
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct EventRow {
    pub id: Uuid,
    pub ap_object_id: String,
    pub attributed_to: String,
    pub name: String,
    pub content: Option<String>,
    pub content_html: Option<String>,
    pub start_time: chrono::DateTime<chrono::Utc>,
    pub end_time: Option<chrono::DateTime<chrono::Utc>>,
    pub location: Option<Value>,
    pub source_url: Option<String>,
    pub picture_url: Option<String>,
    pub source: String,
    pub received_by: Uuid,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

fn build_feed_query(
    status: &str,
    _q: Option<&str>,
    _date_from: Option<&str>,
    _date_to: Option<&str>,
    _location: Option<&str>,
    for_count: bool,
) -> String {
    let status_clause = match status {
        "upcoming" => "start_time > NOW()",
        "past" => "start_time <= NOW()",
        _ => "TRUE",
    };
    let order = match status {
        "upcoming" => "ORDER BY start_time ASC",
        "past" => "ORDER BY start_time ASC",
        _ => "ORDER BY COALESCE(start_time, created_at) ASC",
    };

    let select = if for_count {
        "SELECT COUNT(*)"
    } else {
        "SELECT *"
    };
    let from = "FROM events";
    let where_clause = format!(
        "({}) AND ($1::text IS NULL OR name ILIKE '%' || $1 || '%') AND ($2::timestamptz IS NULL OR start_time >= $2::timestamptz) AND ($3::timestamptz IS NULL OR start_time <= $3::timestamptz) AND ($4::text IS NULL OR location::text ILIKE '%' || $4 || '%')",
        status_clause
    );

    if for_count {
        format!("{} {} WHERE {}", select, from, where_clause)
    } else {
        format!(
            "{} {} WHERE {} {} LIMIT $5 OFFSET $6",
            select, from, where_clause, order
        )
    }
}

impl EventRow {
    pub async fn upsert(
        pool: &PgPool,
        ap_object_id: &str,
        attributed_to: &str,
        name: &str,
        content: Option<&str>,
        content_html: Option<&str>,
        start_time: chrono::DateTime<chrono::Utc>,
        end_time: Option<chrono::DateTime<chrono::Utc>>,
        location: Option<Value>,
        source_url: Option<&str>,
        picture_url: Option<&str>,
        source: &str,
        received_by: Uuid,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            INSERT INTO events
                (ap_object_id, attributed_to, name, content, content_html,
                 start_time, end_time, location, source_url, picture_url,
                 source, received_by)
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            ON CONFLICT (ap_object_id) DO UPDATE SET
                attributed_to = EXCLUDED.attributed_to,
                name = EXCLUDED.name,
                content = EXCLUDED.content,
                content_html = EXCLUDED.content_html,
                start_time = EXCLUDED.start_time,
                end_time = EXCLUDED.end_time,
                location = EXCLUDED.location,
                source_url = EXCLUDED.source_url,
                picture_url = EXCLUDED.picture_url,
                source = EXCLUDED.source,
                updated_at = NOW()
            RETURNING *
            "#,
        )
        .bind(ap_object_id)
        .bind(attributed_to)
        .bind(name)
        .bind(content)
        .bind(content_html)
        .bind(start_time)
        .bind(end_time)
        .bind(location)
        .bind(source_url)
        .bind(picture_url)
        .bind(source)
        .bind(received_by)
        .fetch_one(pool)
        .await
    }

    pub async fn feed(
        pool: &PgPool,
        status: &str,
        limit: i64,
        offset: i64,
        q: Option<&str>,
        date_from: Option<&str>,
        date_to: Option<&str>,
        location: Option<&str>,
    ) -> Result<Vec<Self>, sqlx::Error> {
        let query = build_feed_query(status, q, date_from, date_to, location, false);
        sqlx::query_as(&query)
            .bind(q)
            .bind(date_from)
            .bind(date_to)
            .bind(location)
            .bind(limit)
            .bind(offset)
            .fetch_all(pool)
            .await
    }

    pub async fn feed_count(
        pool: &PgPool,
        status: &str,
        q: Option<&str>,
        date_from: Option<&str>,
        date_to: Option<&str>,
        location: Option<&str>,
    ) -> Result<i64, sqlx::Error> {
        let query = build_feed_query(status, q, date_from, date_to, location, true);
        sqlx::query_scalar(&query)
            .bind(q)
            .bind(date_from)
            .bind(date_to)
            .bind(location)
            .fetch_one(pool)
            .await
    }
}
