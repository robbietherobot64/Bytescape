#![allow(dead_code)]

use sqlx::{FromRow, PgPool};

#[derive(Debug, Clone, FromRow)]
pub struct SpaceRow {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub name: String,
    pub description: Option<String>,
    pub handle: Option<String>,
    pub member_count: i32,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl SpaceRow {
    pub async fn upsert(pool: &PgPool, row: &NewSpace) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO spaces (uri, cid, author_did, name, description, handle, member_count, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW())
             ON CONFLICT (uri) DO UPDATE SET cid = $2, name = $4, description = $5, handle = $6, member_count = $7, indexed_at = NOW()",
        )
        .bind(&row.uri).bind(&row.cid).bind(&row.author_did).bind(&row.name)
        .bind(&row.description).bind(&row.handle).bind(row.member_count).bind(row.created_at)
        .execute(pool).await?;
        Ok(())
    }

    pub async fn find_by_uri(pool: &PgPool, uri: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM spaces WHERE uri = $1").bind(uri).fetch_optional(pool).await
    }
}

pub struct NewSpace {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub name: String,
    pub description: Option<String>,
    pub handle: Option<String>,
    pub member_count: i32,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct SpaceMemberRow {
    pub uri: String,
    pub space_uri: String,
    pub member_did: String,
    pub role: String,
    pub joined_at: chrono::DateTime<chrono::Utc>,
}

impl SpaceMemberRow {
    pub async fn upsert(
        pool: &PgPool, uri: &str, space_uri: &str, member_did: &str, role: &str, joined_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO space_members (uri, space_uri, member_did, role, joined_at)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (space_uri, member_did) DO UPDATE SET role = $4",
        )
        .bind(uri).bind(space_uri).bind(member_did).bind(role).bind(joined_at)
        .execute(pool).await?;
        Ok(())
    }

    pub async fn list_by_space(pool: &PgPool, space_uri: &str) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM space_members WHERE space_uri = $1 ORDER BY joined_at ASC")
            .bind(space_uri).fetch_all(pool).await
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct RoomRow {
    pub uri: String,
    pub cid: String,
    pub space_uri: String,
    pub author_did: String,
    pub name: String,
    pub description: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl RoomRow {
    pub async fn upsert(pool: &PgPool, row: &NewRoom) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO rooms (uri, cid, space_uri, author_did, name, description, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
             ON CONFLICT (uri) DO UPDATE SET cid = $2, name = $5, description = $6, indexed_at = NOW()",
        )
        .bind(&row.uri).bind(&row.cid).bind(&row.space_uri).bind(&row.author_did)
        .bind(&row.name).bind(&row.description).bind(row.created_at)
        .execute(pool).await?;
        Ok(())
    }

    pub async fn list_by_space(pool: &PgPool, space_uri: &str) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM rooms WHERE space_uri = $1 ORDER BY created_at ASC")
            .bind(space_uri).fetch_all(pool).await
    }
}

pub struct NewRoom {
    pub uri: String,
    pub cid: String,
    pub space_uri: String,
    pub author_did: String,
    pub name: String,
    pub description: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct RoomMessageRow {
    pub uri: String,
    pub cid: String,
    pub room_uri: String,
    pub author_did: String,
    pub content: String,
    pub reply_to: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl RoomMessageRow {
    pub async fn upsert(pool: &PgPool, row: &NewRoomMessage) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO room_messages (uri, cid, room_uri, author_did, content, reply_to, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
             ON CONFLICT (uri) DO UPDATE SET cid = $2, content = $5, indexed_at = NOW()",
        )
        .bind(&row.uri).bind(&row.cid).bind(&row.room_uri).bind(&row.author_did)
        .bind(&row.content).bind(&row.reply_to).bind(row.created_at)
        .execute(pool).await?;
        Ok(())
    }

    pub async fn list_by_room(
        pool: &PgPool,
        room_uri: &str,
        limit: i64,
        cursor: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<Vec<Self>, sqlx::Error> {
        match cursor {
            Some(c) => sqlx::query_as("SELECT * FROM room_messages WHERE room_uri = $1 AND created_at < $2 ORDER BY created_at DESC LIMIT $3")
                .bind(room_uri).bind(c).bind(limit).fetch_all(pool).await,
            None => sqlx::query_as("SELECT * FROM room_messages WHERE room_uri = $1 ORDER BY created_at DESC LIMIT $2")
                .bind(room_uri).bind(limit).fetch_all(pool).await,
        }
    }
}

pub struct NewRoomMessage {
    pub uri: String,
    pub cid: String,
    pub room_uri: String,
    pub author_did: String,
    pub content: String,
    pub reply_to: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}