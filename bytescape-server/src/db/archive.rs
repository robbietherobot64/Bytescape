#![allow(dead_code)]

use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct ArchivePostRow {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub source_platform: String,
    pub content_text: Option<String>,
    pub content_html: Option<String>,
    pub media_urls: Option<Vec<String>>,
    pub original_ts: Option<chrono::DateTime<chrono::Utc>>,
    pub original_url: Option<String>,
    pub import_batch_id: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl ArchivePostRow {
    pub async fn upsert(pool: &PgPool, row: &NewArchivePost) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO archive_posts (uri, cid, author_did, source_platform, content_text, content_html, media_urls, original_ts, original_url, import_batch_id, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, NOW())
             ON CONFLICT (uri) DO UPDATE SET cid = $2, content_text = $5, content_html = $6, media_urls = $7, indexed_at = NOW()",
        )
        .bind(&row.uri).bind(&row.cid).bind(&row.author_did).bind(&row.source_platform)
        .bind(&row.content_text).bind(&row.content_html).bind(&row.media_urls)
        .bind(row.original_ts).bind(&row.original_url).bind(&row.import_batch_id)
        .bind(row.created_at)
        .execute(pool).await?;
        Ok(())
    }

    pub async fn list_by_author(
        pool: &PgPool,
        did: &str,
        limit: i64,
        cursor: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<Vec<Self>, sqlx::Error> {
        match cursor {
            Some(c) => sqlx::query_as("SELECT * FROM archive_posts WHERE author_did = $1 AND created_at < $2 ORDER BY created_at DESC LIMIT $3")
                .bind(did).bind(c).bind(limit).fetch_all(pool).await,
            None => sqlx::query_as("SELECT * FROM archive_posts WHERE author_did = $1 ORDER BY created_at DESC LIMIT $2")
                .bind(did).bind(limit).fetch_all(pool).await,
        }
    }
}

pub struct NewArchivePost {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub source_platform: String,
    pub content_text: Option<String>,
    pub content_html: Option<String>,
    pub media_urls: Option<Vec<String>>,
    pub original_ts: Option<chrono::DateTime<chrono::Utc>>,
    pub original_url: Option<String>,
    pub import_batch_id: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct ImportSessionRow {
    pub id: Uuid,
    pub user_did: String,
    pub source: String,
    pub status: String,
    pub total_posts: i32,
    pub imported_posts: i32,
    pub error_message: Option<String>,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub completed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl ImportSessionRow {
    pub async fn create(pool: &PgPool, user_did: &str, source: &str) -> Result<Self, sqlx::Error> {
        sqlx::query_as("INSERT INTO import_sessions (user_did, source) VALUES ($1, $2) RETURNING *")
            .bind(user_did).bind(source).fetch_one(pool).await
    }

    pub async fn update_progress(pool: &PgPool, id: Uuid, imported: i32, total: i32) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE import_sessions SET imported_posts = $2, total_posts = $3 WHERE id = $1")
            .bind(id).bind(imported).bind(total).execute(pool).await?;
        Ok(())
    }

    pub async fn complete(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE import_sessions SET status = 'completed', completed_at = NOW() WHERE id = $1")
            .bind(id).execute(pool).await?;
        Ok(())
    }

    pub async fn fail(pool: &PgPool, id: Uuid, error: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE import_sessions SET status = 'failed', error_message = $2, completed_at = NOW() WHERE id = $1")
            .bind(id).bind(error).execute(pool).await?;
        Ok(())
    }
}