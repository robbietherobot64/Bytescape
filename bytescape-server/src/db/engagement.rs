//! Engagement row helpers (BYTES-59 — FR-15).
//!
//! `PostReactionRow` — Bytescape-local emoji reactions on posts (one per
//! actor per post; switching emoji updates in place, clicking the current
//! emoji removes). ❤️ is NOT stored here: it is the canonical like
//! (`app.bsky.feed.like` → `appview_likes`, which drives `like_count`).
//!
//! `PostCommentRow` — comment threads on posts. `parent_id` gives one-level
//! (and deeper) threading; replies render indented under their parent.

#![allow(dead_code)]

use sqlx::{FromRow, PgPool};

/// The FR-15 emoji set. ❤️ is the canonical like and is handled by the like
/// endpoints; the other eight are Bytescape-local reactions.
pub const REACTION_EMOJIS: &[&str] = &["❤️", "👍", "🔥", "😄", "😂", "😮", "😢", "😡", "👎"];

pub fn is_valid_reaction_emoji(emoji: &str) -> bool {
    REACTION_EMOJIS.contains(&emoji)
}

#[derive(Debug, Clone, FromRow)]
pub struct PostReactionRow {
    pub uri: String,
    pub cid: String,
    pub actor_did: String,
    pub post_uri: String,
    pub emoji: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl PostReactionRow {
    /// Insert a fresh reaction row. Callers must first ensure the actor has
    /// no existing reaction on the post (UNIQUE(actor_did, post_uri)).
    pub async fn insert(
        pool: &PgPool,
        uri: &str,
        cid: &str,
        actor_did: &str,
        post_uri: &str,
        emoji: &str,
        created_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO post_reactions (uri, cid, actor_did, post_uri, emoji, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, NOW())",
        )
        .bind(uri).bind(cid).bind(actor_did).bind(post_uri).bind(emoji).bind(created_at)
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn find_by_actor_post(
        pool: &PgPool,
        actor_did: &str,
        post_uri: &str,
    ) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM post_reactions WHERE actor_did = $1 AND post_uri = $2")
            .bind(actor_did).bind(post_uri)
            .fetch_optional(pool)
            .await
    }

    /// Switch the actor's reaction on a post to a different emoji.
    pub async fn update_emoji(pool: &PgPool, id_uri: &str, emoji: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE post_reactions SET emoji = $2, indexed_at = NOW() WHERE uri = $1")
            .bind(id_uri).bind(emoji)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn delete(pool: &PgPool, actor_did: &str, post_uri: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM post_reactions WHERE actor_did = $1 AND post_uri = $2")
            .bind(actor_did).bind(post_uri)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Per-post emoji counts for a set of post URIs: `{post_uri: {emoji: count}}`.
    pub async fn counts_for_posts(
        pool: &PgPool,
        post_uris: &[String],
    ) -> Result<std::collections::HashMap<String, std::collections::HashMap<String, i64>>, sqlx::Error> {
        if post_uris.is_empty() {
            return Ok(std::collections::HashMap::new());
        }
        let rows: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT post_uri, emoji, COUNT(*)::int8 AS cnt
             FROM post_reactions
             WHERE post_uri = ANY($1)
             GROUP BY post_uri, emoji",
        )
        .bind(post_uris)
        .fetch_all(pool)
        .await?;
        let mut out: std::collections::HashMap<String, std::collections::HashMap<String, i64>> =
            std::collections::HashMap::new();
        for (post_uri, emoji, cnt) in rows {
            out.entry(post_uri).or_default().insert(emoji, cnt);
        }
        Ok(out)
    }

    /// The viewer's reaction emoji per post: `{post_uri: emoji}`.
    pub async fn viewer_emojis_for_posts(
        pool: &PgPool,
        actor_did: &str,
        post_uris: &[String],
    ) -> Result<std::collections::HashMap<String, String>, sqlx::Error> {
        if post_uris.is_empty() {
            return Ok(std::collections::HashMap::new());
        }
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT post_uri, emoji FROM post_reactions WHERE actor_did = $1 AND post_uri = ANY($2)",
        )
        .bind(actor_did)
        .bind(post_uris)
        .fetch_all(pool)
        .await?;
        Ok(rows.into_iter().collect())
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct PostCommentRow {
    pub id: uuid::Uuid,
    pub post_uri: String,
    pub parent_id: Option<uuid::Uuid>,
    pub author_did: String,
    pub author_handle: Option<String>,
    pub text: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl PostCommentRow {
    pub async fn insert(
        pool: &PgPool,
        post_uri: &str,
        parent_id: Option<uuid::Uuid>,
        author_did: &str,
        author_handle: Option<&str>,
        text: &str,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as::<_, PostCommentRow>(
            "INSERT INTO post_comments (post_uri, parent_id, author_did, author_handle, text)
             VALUES ($1, $2, $3, $4, $5)
             RETURNING id, post_uri, parent_id, author_did, author_handle, text, created_at",
        )
        .bind(post_uri)
        .bind(parent_id)
        .bind(author_did)
        .bind(author_handle)
        .bind(text)
        .fetch_one(pool)
        .await
    }

    pub async fn find_by_id(pool: &PgPool, id: uuid::Uuid) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as::<_, PostCommentRow>(
            "SELECT id, post_uri, parent_id, author_did, author_handle, text, created_at
             FROM post_comments WHERE id = $1",
        )
        .bind(id)
        .fetch_optional(pool)
        .await
    }

    /// All comments on a post, oldest first (top-level and replies carry
    /// `parent_id` so the client can assemble the thread).
    pub async fn list_for_post(pool: &PgPool, post_uri: &str) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as::<_, PostCommentRow>(
            "SELECT id, post_uri, parent_id, author_did, author_handle, text, created_at
             FROM post_comments WHERE post_uri = $1 ORDER BY created_at ASC",
        )
        .bind(post_uri)
        .fetch_all(pool)
        .await
    }

    /// Delete one comment. Returns the number of rows removed (cascade also
    /// removes any replies).
    pub async fn delete(pool: &PgPool, id: uuid::Uuid) -> Result<u64, sqlx::Error> {
        let res = sqlx::query("DELETE FROM post_comments WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await?;
        Ok(res.rows_affected())
    }
}
