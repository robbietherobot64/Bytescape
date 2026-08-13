#![allow(dead_code)]

use sqlx::{FromRow, PgPool};

#[derive(Debug, Clone, FromRow)]
pub struct AppviewDidHandleRow {
    pub did: String,
    pub handle: String,
    pub pds_endpoint: Option<String>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl AppviewDidHandleRow {
    pub async fn upsert<'e, E>(
        executor: E,
        did: &str,
        handle: &str,
        pds_endpoint: Option<&str>,
    ) -> Result<(), sqlx::Error>
    where
        E: sqlx::PgExecutor<'e>,
    {
        sqlx::query(
            "INSERT INTO appview_did_handle (did, handle, pds_endpoint, updated_at)
             VALUES ($1, $2, $3, NOW())
             ON CONFLICT (did) DO UPDATE SET handle = $2, pds_endpoint = COALESCE($3, appview_did_handle.pds_endpoint), updated_at = NOW()",
        )
        .bind(did)
        .bind(handle)
        .bind(pds_endpoint)
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn find_by_did(pool: &PgPool, did: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM appview_did_handle WHERE did = $1")
            .bind(did)
            .fetch_optional(pool)
            .await
    }

    pub async fn find_by_handle(pool: &PgPool, handle: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM appview_did_handle WHERE handle = $1")
            .bind(handle)
            .fetch_optional(pool)
            .await
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct AppviewPostRow {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub author_handle: Option<String>,
    pub text: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub embeds: Option<serde_json::Value>,
    pub reply_parent: Option<String>,
    pub reply_root: Option<String>,
    pub like_count: i32,
    pub repost_count: i32,
    pub reply_count: i32,
    pub labels: Option<Vec<String>>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl AppviewPostRow {
    pub async fn upsert(pool: &PgPool, row: &NewAppviewPost) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at, embeds, reply_parent, reply_root, labels, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW())
             ON CONFLICT (uri) DO UPDATE SET cid = $2, author_handle = COALESCE($4, appview_posts.author_handle), text = $5, embeds = $7, labels = $10, indexed_at = NOW()",
        )
        .bind(&row.uri)
        .bind(&row.cid)
        .bind(&row.author_did)
        .bind(&row.author_handle)
        .bind(&row.text)
        .bind(row.created_at)
        .bind(&row.embeds)
        .bind(&row.reply_parent)
        .bind(&row.reply_root)
        .bind(&row.labels)
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn find_by_uri(pool: &PgPool, uri: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM appview_posts WHERE uri = $1")
            .bind(uri)
            .fetch_optional(pool)
            .await
    }

    pub async fn list_by_author(
        pool: &PgPool,
        did: &str,
        limit: i64,
        cursor: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<Vec<Self>, sqlx::Error> {
        match cursor {
            Some(c) => sqlx::query_as("SELECT * FROM appview_posts WHERE author_did = $1 AND created_at < $2 ORDER BY created_at DESC LIMIT $3")
                .bind(did).bind(c).bind(limit).fetch_all(pool).await,
            None => sqlx::query_as("SELECT * FROM appview_posts WHERE author_did = $1 ORDER BY created_at DESC LIMIT $2")
                .bind(did).bind(limit).fetch_all(pool).await,
        }
    }

    pub async fn list_recent(
        pool: &PgPool,
        limit: i64,
        cursor: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<Vec<Self>, sqlx::Error> {
        match cursor {
            Some(c) => sqlx::query_as("SELECT * FROM appview_posts WHERE created_at < $1 ORDER BY created_at DESC LIMIT $2")
                .bind(c).bind(limit).fetch_all(pool).await,
            None => sqlx::query_as("SELECT * FROM appview_posts ORDER BY created_at DESC LIMIT $1")
                .bind(limit).fetch_all(pool).await,
        }
    }
}

pub struct NewAppviewPost {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub author_handle: Option<String>,
    pub text: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub embeds: Option<serde_json::Value>,
    pub reply_parent: Option<String>,
    pub reply_root: Option<String>,
    pub labels: Option<Vec<String>>,
}

#[derive(Debug, Clone, FromRow)]
pub struct AppviewLikeRow {
    pub uri: String,
    pub cid: String,
    pub actor_did: String,
    pub subject_uri: String,
    pub subject_cid: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl AppviewLikeRow {
    pub async fn upsert(
        pool: &PgPool,
        uri: &str,
        cid: &str,
        actor_did: &str,
        subject_uri: &str,
        subject_cid: &str,
        created_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO appview_likes (uri, cid, actor_did, subject_uri, subject_cid, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, NOW())
             ON CONFLICT (actor_did, subject_uri) DO UPDATE SET cid = $2, subject_cid = $5, indexed_at = NOW()",
        )
        .bind(uri).bind(cid).bind(actor_did).bind(subject_uri).bind(subject_cid).bind(created_at)
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn delete(pool: &PgPool, actor_did: &str, subject_uri: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM appview_likes WHERE actor_did = $1 AND subject_uri = $2")
            .bind(actor_did).bind(subject_uri)
            .execute(pool).await?;
        Ok(())
    }

    pub async fn exists(pool: &PgPool, actor_did: &str, subject_uri: &str) -> Result<bool, sqlx::Error> {
        let row: (bool,) = sqlx::query_as("SELECT EXISTS(SELECT 1 FROM appview_likes WHERE actor_did = $1 AND subject_uri = $2)")
            .bind(actor_did).bind(subject_uri).fetch_one(pool).await?;
        Ok(row.0)
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct AppviewRepostRow {
    pub uri: String,
    pub cid: String,
    pub actor_did: String,
    pub subject_uri: String,
    pub subject_cid: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl AppviewRepostRow {
    pub async fn upsert(
        pool: &PgPool,
        uri: &str,
        cid: &str,
        actor_did: &str,
        subject_uri: &str,
        subject_cid: &str,
        created_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO appview_reposts (uri, cid, actor_did, subject_uri, subject_cid, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, NOW())
             ON CONFLICT (actor_did, subject_uri) DO UPDATE SET cid = $2, subject_cid = $5, indexed_at = NOW()",
        )
        .bind(uri).bind(cid).bind(actor_did).bind(subject_uri).bind(subject_cid).bind(created_at)
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn delete(pool: &PgPool, actor_did: &str, subject_uri: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM appview_reposts WHERE actor_did = $1 AND subject_uri = $2")
            .bind(actor_did).bind(subject_uri)
            .execute(pool).await?;
        Ok(())
    }

    pub async fn exists(pool: &PgPool, actor_did: &str, subject_uri: &str) -> Result<bool, sqlx::Error> {
        let row: (bool,) = sqlx::query_as("SELECT EXISTS(SELECT 1 FROM appview_reposts WHERE actor_did = $1 AND subject_uri = $2)")
            .bind(actor_did).bind(subject_uri).fetch_one(pool).await?;
        Ok(row.0)
    }

    pub async fn find_by_actor_subject(
        pool: &PgPool,
        actor_did: &str,
        subject_uri: &str,
    ) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM appview_reposts WHERE actor_did = $1 AND subject_uri = $2")
            .bind(actor_did).bind(subject_uri)
            .fetch_optional(pool)
            .await
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct AppviewFollowRow {
    pub uri: String,
    pub cid: String,
    pub actor_did: String,
    pub subject_did: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl AppviewFollowRow {
    pub async fn upsert(
        pool: &PgPool,
        uri: &str,
        cid: &str,
        actor_did: &str,
        subject_did: &str,
        created_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO appview_follows (uri, cid, actor_did, subject_did, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, $5, NOW())
             ON CONFLICT (actor_did, subject_did) DO UPDATE SET cid = $2, indexed_at = NOW()",
        )
        .bind(uri).bind(cid).bind(actor_did).bind(subject_did).bind(created_at)
        .execute(pool).await?;
        Ok(())
    }

    pub async fn delete(pool: &PgPool, actor_did: &str, subject_did: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM appview_follows WHERE actor_did = $1 AND subject_did = $2")
            .bind(actor_did).bind(subject_did)
            .execute(pool).await?;
        Ok(())
    }

    pub async fn follows(pool: &PgPool, actor_did: &str, limit: i64) -> Result<Vec<String>, sqlx::Error> {
        let rows: Vec<(String,)> = sqlx::query_as("SELECT subject_did FROM appview_follows WHERE actor_did = $1 LIMIT $2")
            .bind(actor_did).bind(limit).fetch_all(pool).await?;
        Ok(rows.into_iter().map(|r| r.0).collect())
    }

    pub async fn is_following(pool: &PgPool, actor_did: &str, subject_did: &str) -> Result<bool, sqlx::Error> {
        let row: (bool,) = sqlx::query_as("SELECT EXISTS(SELECT 1 FROM appview_follows WHERE actor_did = $1 AND subject_did = $2)")
            .bind(actor_did).bind(subject_did).fetch_one(pool).await?;
        Ok(row.0)
    }
}