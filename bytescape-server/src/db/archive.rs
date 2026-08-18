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
    pub content_hash: Option<String>,
    pub content_type: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl ArchivePostRow {
    pub async fn upsert(pool: &PgPool, row: &NewArchivePost) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO archive_posts (uri, cid, author_did, source_platform, content_text, content_html, media_urls, original_ts, original_url, import_batch_id, content_hash, content_type, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, NOW())
             ON CONFLICT (uri) DO UPDATE SET cid = $2, content_text = $5, content_html = $6, media_urls = $7, content_hash = COALESCE($11, archive_posts.content_hash), content_type = COALESCE($12, archive_posts.content_type), indexed_at = NOW()",
        )
        .bind(&row.uri).bind(&row.cid).bind(&row.author_did).bind(&row.source_platform)
        .bind(&row.content_text).bind(&row.content_html).bind(&row.media_urls)
        .bind(row.original_ts).bind(&row.original_url).bind(&row.import_batch_id)
        .bind(&row.content_hash).bind(&row.content_type)
        .bind(row.created_at)
        .execute(pool).await?;
        Ok(())
    }

    /// True when a post with this content hash already exists for the author.
    /// Drives duplicate skipping (FR-1: "duplicates skipped").
    pub async fn exists_by_hash(
        pool: &PgPool,
        did: &str,
        content_hash: &str,
    ) -> Result<bool, sqlx::Error> {
        let row: (bool,) = sqlx::query_as(
            "SELECT EXISTS(SELECT 1 FROM archive_posts WHERE author_did = $1 AND content_hash = $2)",
        )
        .bind(did)
        .bind(content_hash)
        .fetch_one(pool)
        .await?;
        Ok(row.0)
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
    pub content_hash: Option<String>,
    pub content_type: Option<String>,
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
    pub skipped_posts: i32,
    pub media_count: i32,
    pub error_count: i32,
    pub contacts_count: i32,
    pub error_message: Option<String>,
    pub started_at: chrono::DateTime<chrono::Utc>,
    pub completed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl ImportSessionRow {
    pub async fn create(pool: &PgPool, user_id: Uuid, user_did: &str, source: &str) -> Result<Self, sqlx::Error> {
        sqlx::query_as("INSERT INTO import_sessions (user_id, user_did, source) VALUES ($1, $2, $3) RETURNING *")
            .bind(user_id).bind(user_did).bind(source).fetch_one(pool).await
    }

    pub async fn find(pool: &PgPool, id: Uuid) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM import_sessions WHERE id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await
    }

    pub async fn list_by_did(pool: &PgPool, did: &str, limit: i64) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM import_sessions WHERE user_did = $1 ORDER BY started_at DESC LIMIT $2",
        )
        .bind(did)
        .bind(limit)
        .fetch_all(pool)
        .await
    }

    pub async fn update_progress(pool: &PgPool, id: Uuid, imported: i32, total: i32) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE import_sessions SET imported_posts = $2, total_posts = $3 WHERE id = $1")
            .bind(id).bind(imported).bind(total).execute(pool).await?;
        Ok(())
    }

    /// Update every progress counter in one write (imported, total, skipped, media, errors, contacts).
    pub async fn update_stats(
        pool: &PgPool,
        id: Uuid,
        imported: i32,
        total: i32,
        skipped: i32,
        media: i32,
        errors: i32,
        contacts: i32,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE import_sessions SET imported_posts = $2, total_posts = $3, skipped_posts = $4, media_count = $5, error_count = $6, contacts_count = $7 WHERE id = $1",
        )
        .bind(id).bind(imported).bind(total).bind(skipped).bind(media).bind(errors).bind(contacts)
        .execute(pool).await?;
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

/// A single per-item import error (surfaced in the SSE error list and persisted
/// for partial-import recovery).
#[derive(Debug, Clone, FromRow)]
pub struct ImportErrorRow {
    pub id: Uuid,
    pub session_id: Uuid,
    pub item_key: String,
    pub message: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl ImportErrorRow {
    pub async fn create(
        pool: &PgPool,
        session_id: Uuid,
        item_key: &str,
        message: &str,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            "INSERT INTO import_errors (session_id, item_key, message) VALUES ($1, $2, $3) RETURNING *",
        )
        .bind(session_id)
        .bind(item_key)
        .bind(message)
        .fetch_one(pool)
        .await
    }

    pub async fn list_by_session(pool: &PgPool, session_id: Uuid) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT * FROM import_errors WHERE session_id = $1 ORDER BY created_at ASC LIMIT 500",
        )
        .bind(session_id)
        .fetch_all(pool)
        .await
    }
}

/// A contact (follower/following) extracted from an imported archive
/// (FR-2/FR-3). Persisted for social graph reconstruction (FR-4).
#[derive(Debug, Clone, FromRow)]
pub struct ArchiveContactRow {
    pub id: Uuid,
    pub author_did: String,
    pub source_platform: String,
    pub username: String,
    pub relationship: String,
    pub contact_ts: Option<chrono::DateTime<chrono::Utc>>,
    pub import_batch_id: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl ArchiveContactRow {
    /// Upsert a contact for an author. Re-imports of the same archive
    /// overwrite in place (unique on author + platform + username + relation).
    pub async fn upsert(
        pool: &PgPool,
        author_did: &str,
        source_platform: &str,
        username: &str,
        relationship: &str,
        contact_ts: Option<chrono::DateTime<chrono::Utc>>,
        import_batch_id: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO archive_contacts (author_did, source_platform, username, relationship, contact_ts, import_batch_id)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (author_did, source_platform, username, relationship)
             DO UPDATE SET contact_ts = COALESCE($5, archive_contacts.contact_ts), import_batch_id = $6",
        )
        .bind(author_did)
        .bind(source_platform)
        .bind(username)
        .bind(relationship)
        .bind(contact_ts)
        .bind(import_batch_id)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// List the distinct usernames a user has imported (any platform).
    pub async fn usernames_for_author(
        pool: &PgPool,
        author_did: &str,
    ) -> Result<Vec<String>, sqlx::Error> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT DISTINCT username FROM archive_contacts WHERE author_did = $1",
        )
        .bind(author_did)
        .fetch_all(pool)
        .await?;
        Ok(rows.into_iter().map(|r| r.0).collect())
    }

    /// True when `author_did` has imported an archive containing `username`
    /// (the mutual-archive-import signal for FR-4).
    pub async fn author_imported_username(
        pool: &PgPool,
        author_did: &str,
        username: &str,
    ) -> Result<bool, sqlx::Error> {
        let row: (bool,) = sqlx::query_as(
            "SELECT EXISTS(
                SELECT 1 FROM archive_contacts
                WHERE author_did = $1 AND LOWER(username) = LOWER($2)
             )",
        )
        .bind(author_did)
        .bind(username)
        .fetch_one(pool)
        .await?;
        Ok(row.0)
    }
}

/// A candidate match for social graph reconstruction (FR-4): a Bytescape or
/// Bluesky account that may correspond to an imported archive contact.
#[derive(Debug, Clone, FromRow)]
pub struct ContactMatchRow {
    pub did: String,
    pub handle: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub user_type: Option<String>,
    /// True when the candidate has imported an archive containing the
    /// viewer's username (mutual archive import — primary signal).
    pub mutual_import: bool,
}

/// Resolve candidate accounts for a set of imported contact usernames.
///
/// Matching (FR-4):
///   1. Exact handle match — `users.username` (Bytescape) or
///      `appview_did_handle.handle` (Bluesky-hosted).
///   2. Display-name match — `appview_profiles.display_name` equal to the
///      contact username (case-insensitive).
///
/// The mutual-import flag is computed per candidate: the candidate has
/// imported an archive containing the viewer's own username.
pub async fn match_contacts(
    pool: &PgPool,
    usernames: &[String],
    viewer_did: &str,
    viewer_username: &str,
) -> Result<Vec<ContactMatchRow>, sqlx::Error> {
    if usernames.is_empty() {
        return Ok(Vec::new());
    }
    let rows: Vec<ContactMatchRow> = sqlx::query_as(
        "SELECT DISTINCT ON (dh.did)
                dh.did,
                dh.handle,
                COALESCE(pr.display_name, u.display_name) AS display_name,
                pr.avatar_url,
                u.user_type,
                EXISTS(
                    SELECT 1 FROM archive_contacts ac
                    WHERE ac.author_did = dh.did
                      AND LOWER(ac.username) = LOWER($2)
                ) AS mutual_import
         FROM appview_did_handle dh
         LEFT JOIN appview_profiles pr ON dh.did = pr.did
         LEFT JOIN users u ON u.did = dh.did
         WHERE dh.did <> $1
           AND (
                LOWER(dh.handle) = ANY($3)
                OR LOWER(COALESCE(pr.display_name, u.display_name, '')) = ANY($3)
           )
         ORDER BY dh.did",
    )
    .bind(viewer_did)
    .bind(viewer_username)
    .bind(usernames.iter().map(|u| u.to_lowercase()).collect::<Vec<String>>())
    .fetch_all(pool)
    .await?;
    Ok(rows)
}
