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

    /// Spaces the given DID is a member of, newest first (BYTES-63: the
    /// viewer's group list).
    pub async fn list_by_member(pool: &PgPool, did: &str) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT s.* FROM spaces s
             JOIN space_members m ON m.space_uri = s.uri
             WHERE m.member_did = $1
             ORDER BY s.created_at DESC",
        )
        .bind(did)
        .fetch_all(pool)
        .await
    }

    /// Browse all indexed spaces (public discovery), newest first, with
    /// optional `before`-created_at cursor pagination.
    pub async fn list_recent(
        pool: &PgPool,
        limit: i64,
        cursor: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<Vec<Self>, sqlx::Error> {
        match cursor {
            Some(c) => sqlx::query_as(
                "SELECT * FROM spaces WHERE created_at < $1 ORDER BY created_at DESC LIMIT $2",
            )
            .bind(c)
            .bind(limit)
            .fetch_all(pool)
            .await,
            None => sqlx::query_as(
                "SELECT * FROM spaces ORDER BY created_at DESC LIMIT $1",
            )
            .bind(limit)
            .fetch_all(pool)
            .await,
        }
    }

    /// Delete a space row (used by DELETE /api/chat/spaces/{uri} after the
    /// PDS records are removed; membership/room/message rows cascade by
    /// space_uri/room_uri FKs in the delete helper).
    pub async fn delete_by_uri(pool: &PgPool, uri: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM spaces WHERE uri = $1").bind(uri).execute(pool).await?;
        Ok(())
    }

    /// Update the denormalized member_count (join/leave fast-path). The PDS
    /// space record keeps `memberCount` in sync on the write path.
    pub async fn update_member_count(pool: &PgPool, uri: &str, count: i64) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE spaces SET member_count = $2, indexed_at = NOW() WHERE uri = $1")
            .bind(uri)
            .bind(count as i32)
            .execute(pool)
            .await?;
        Ok(())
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

    /// Find one member's row in a space (for role checks, leave, promote).
    pub async fn find_by_space_member(
        pool: &PgPool,
        space_uri: &str,
        member_did: &str,
    ) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM space_members WHERE space_uri = $1 AND member_did = $2")
            .bind(space_uri)
            .bind(member_did)
            .fetch_optional(pool)
            .await
    }

    /// The member's role in the space (`owner` | `admin` | `member`).
    pub async fn role_of(pool: &PgPool, space_uri: &str, member_did: &str) -> Result<Option<String>, sqlx::Error> {
        sqlx::query_scalar("SELECT role FROM space_members WHERE space_uri = $1 AND member_did = $2")
            .bind(space_uri)
            .bind(member_did)
            .fetch_optional(pool)
            .await
    }

    pub async fn count_by_space(pool: &PgPool, space_uri: &str) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar("SELECT COUNT(*)::int8 FROM space_members WHERE space_uri = $1")
            .bind(space_uri)
            .fetch_one(pool)
            .await
    }

    /// Delete a membership row (leave / remove). Also used by the space
    /// delete cascade.
    pub async fn delete_by_space_member(
        pool: &PgPool,
        space_uri: &str,
        member_did: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM space_members WHERE space_uri = $1 AND member_did = $2")
            .bind(space_uri)
            .bind(member_did)
            .execute(pool)
            .await?;
        Ok(())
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

    pub async fn find_by_uri(pool: &PgPool, uri: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM rooms WHERE uri = $1").bind(uri).fetch_optional(pool).await
    }

    /// Delete a room row; its messages are removed by the cascade helper
    /// (DELETE /api/chat/rooms/{uri}).
    pub async fn delete_by_uri(pool: &PgPool, uri: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM rooms WHERE uri = $1").bind(uri).execute(pool).await?;
        Ok(())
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

    pub async fn find_by_uri(pool: &PgPool, uri: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM room_messages WHERE uri = $1").bind(uri).fetch_optional(pool).await
    }

    /// Delete a message row (message delete / room + space delete cascade).
    pub async fn delete_by_uri(pool: &PgPool, uri: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM room_messages WHERE uri = $1").bind(uri).execute(pool).await?;
        Ok(())
    }

    /// Delete every message in a room (room delete cascade).
    pub async fn delete_by_room(pool: &PgPool, room_uri: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM room_messages WHERE room_uri = $1").bind(room_uri).execute(pool).await?;
        Ok(())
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