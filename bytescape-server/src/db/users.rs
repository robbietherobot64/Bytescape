#![allow(dead_code)]

use sqlx::{FromRow, PgPool};
use uuid::Uuid;
use serde::{Deserialize, Serialize};

/// User account row. Maps to the `users` table.
#[derive(Debug, Clone, FromRow, Serialize, Deserialize)]
pub struct UserRow {
    pub id: Uuid,
    pub username: String,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub password_hash: Option<String>,
    pub did: Option<String>,
    pub user_type: String,
    pub bio: Option<String>,
    pub avatar_url: Option<String>,
    pub header_url: Option<String>,
    pub theme: Option<serde_json::Value>,
    pub custom_css: Option<String>,
    pub location: Option<String>,
    pub website: Option<String>,
    pub pronouns: Option<String>,
    pub birthday: Option<String>,
    pub interests: Option<Vec<String>>,
    pub widget_layout: Option<serde_json::Value>,
    pub widget_themes: Option<serde_json::Value>,
    pub custom_profile_fields: Option<serde_json::Value>,
    pub status: String,
    pub deleted_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl UserRow {
    /// Explicit column list with `birthday::text` cast — `SELECT *` reads the
    /// raw DATE column which fails to decode into `Option<String>`.
    const COLS: &'static str = "id, username, display_name, email, password_hash, did, user_type, bio, avatar_url, header_url, theme, custom_css, location, website, pronouns, birthday::text as birthday, interests, widget_layout, widget_themes, custom_profile_fields, status, deleted_at, created_at, updated_at";

    pub async fn find_by_id(pool: &PgPool, id: Uuid) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {} FROM users WHERE id = $1", Self::COLS))
            .bind(id)
            .fetch_optional(pool)
            .await
    }

    pub async fn find_by_username(pool: &PgPool, username: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {} FROM users WHERE username = $1", Self::COLS))
            .bind(username)
            .fetch_optional(pool)
            .await
    }

    pub async fn find_by_email(pool: &PgPool, email: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {} FROM users WHERE email = $1", Self::COLS))
            .bind(email)
            .fetch_optional(pool)
            .await
    }

    pub async fn find_by_did(pool: &PgPool, did: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {} FROM users WHERE did = $1", Self::COLS))
            .bind(did)
            .fetch_optional(pool)
            .await
    }

    pub async fn create(
        pool: &PgPool,
        username: &str,
        email: Option<&str>,
        password_hash: Option<&str>,
        user_type: &str,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(&format!(
            "INSERT INTO users (username, email, password_hash, user_type, status)
             VALUES ($1, $2, $3, $4, 'pending')
             RETURNING {}",
            Self::COLS
        ))
        .bind(username)
        .bind(email)
        .bind(password_hash)
        .bind(user_type)
        .fetch_one(pool)
        .await
    }

    /// Create an OAuth (Bluesky-linked) user, active immediately — identity is
    /// proven by DID ownership at the token exchange, no email step.
    pub async fn create_oauth(
        pool: &PgPool,
        username: &str,
        did: &str,
        user_type: &str,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(&format!(
            "INSERT INTO users (username, email, password_hash, user_type, status, did)
             VALUES ($1, NULL, NULL, $2, 'active', $3)
             RETURNING {}",
            Self::COLS
        ))
        .bind(username)
        .bind(user_type)
        .bind(did)
        .fetch_one(pool)
        .await
    }

    pub async fn update_status(
        pool: &PgPool,
        id: Uuid,
        status: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE users SET status = $1, updated_at = NOW() WHERE id = $2")
            .bind(status)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn set_did(
        pool: &PgPool,
        id: Uuid,
        did: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE users SET did = $1, updated_at = NOW() WHERE id = $2")
            .bind(did)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn soft_delete(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE users SET status = 'deleted', deleted_at = NOW(), updated_at = NOW() WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn find_by_username_or_email(pool: &PgPool, identifier: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {} FROM users WHERE username = $1 OR email = $1", Self::COLS))
            .bind(identifier)
            .fetch_optional(pool)
            .await
    }

    pub async fn set_password_hash(pool: &PgPool, id: Uuid, password_hash: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE users SET password_hash = $1, updated_at = NOW() WHERE id = $2")
            .bind(password_hash)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Hard-delete a user row (used by account deletion after cascade cleanup).
    ///
    /// FK CASCADE handles: refresh_tokens, email_verifications, password_resets,
    /// invite_codes (created_by → SET NULL), linked_accounts, pds_accounts.
    /// DID-keyed rows must be deleted explicitly before calling this.
    pub async fn hard_delete(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Cascade-delete all data associated with a user's DID, then hard-delete
    /// the user row itself. This is the authoritative account-deletion path.
    ///
    /// DID-keyed rows that lack a FK to `users` are deleted explicitly;
    /// the rest are handled by FK CASCADE on `DELETE FROM users`.
    pub async fn cascade_delete(pool: &PgPool, user_id: Uuid, did: &str) -> Result<(), sqlx::Error> {
        // ── DID-keyed rows (no FK → users, must be deleted explicitly) ────

        // AppView derived indexes
        sqlx::query("DELETE FROM appview_likes WHERE actor_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM appview_reposts WHERE actor_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM appview_follows WHERE actor_did = $1 OR subject_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM appview_posts WHERE author_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM appview_profiles WHERE did = $1").bind(did).execute(pool).await?;

        // Engagement (FR-15): reactions/comments the user authored, plus any
        // reactions/comments left on the user's posts.
        sqlx::query("DELETE FROM post_reactions WHERE actor_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM post_reactions WHERE post_uri LIKE $1")
            .bind(format!("at://{did}/%"))
            .execute(pool)
            .await?;
        sqlx::query("DELETE FROM post_comments WHERE author_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM post_comments WHERE post_uri LIKE $1")
            .bind(format!("at://{did}/%"))
            .execute(pool)
            .await?;

        // Custom lexicon indexes
        sqlx::query("DELETE FROM archive_posts WHERE author_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM archive_contacts WHERE author_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM import_sessions WHERE user_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM event_rsvps WHERE actor_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM events WHERE author_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM exchange_listings WHERE author_did = $1").bind(did).execute(pool).await?;

        // Chat (messages first due to conceptual FK chain: message → room → space)
        sqlx::query("DELETE FROM room_messages WHERE author_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM rooms WHERE author_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM space_members WHERE member_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM spaces WHERE author_did = $1").bind(did).execute(pool).await?;

        // Notifications and muted accounts (keyed by user_did TEXT)
        sqlx::query("DELETE FROM notifications WHERE user_did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM muted_accounts WHERE user_did = $1 OR muted_did = $1").bind(did).execute(pool).await?;

        // PDS layer
        sqlx::query("DELETE FROM pds_indexed_records WHERE did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM pds_firehose_seq WHERE did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM pds_ipld_blocks WHERE did = $1").bind(did).execute(pool).await?;
        sqlx::query("DELETE FROM pds_repo_roots WHERE did = $1").bind(did).execute(pool).await?;

        // ── Hard-delete user (FK CASCADE handles the rest) ───────────────
        // refresh_tokens, email_verifications, password_resets,
        // invite_codes (created_by → SET NULL), linked_accounts,
        // pds_accounts, profile_comments, wall_posts
        sqlx::query("DELETE FROM users WHERE id = $1").bind(user_id).execute(pool).await?;

        Ok(())
    }
}

/// Refresh token row. Maps to the `refresh_tokens` table.
#[derive(Debug, Clone, FromRow)]
pub struct RefreshTokenRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub token_hash: String,
    pub family_id: Uuid,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub revoked: bool,
    pub revoked_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl RefreshTokenRow {
    pub async fn create(
        pool: &PgPool,
        user_id: Uuid,
        token_hash: &str,
        family_id: Uuid,
        expires_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            "INSERT INTO refresh_tokens (user_id, token_hash, family_id, expires_at)
             VALUES ($1, $2, $3, $4) RETURNING *",
        )
        .bind(user_id)
        .bind(token_hash)
        .bind(family_id)
        .bind(expires_at)
        .fetch_one(pool)
        .await
    }

    pub async fn find_by_hash(pool: &PgPool, token_hash: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM refresh_tokens WHERE token_hash = $1")
            .bind(token_hash)
            .fetch_optional(pool)
            .await
    }

    pub async fn revoke_family(
        pool: &PgPool,
        family_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE refresh_tokens SET revoked = TRUE, revoked_at = NOW() WHERE family_id = $1 AND revoked = FALSE")
            .bind(family_id)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn revoke_all_for_user(
        pool: &PgPool,
        user_id: Uuid,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE refresh_tokens SET revoked = TRUE, revoked_at = NOW() WHERE user_id = $1 AND revoked = FALSE")
            .bind(user_id)
            .execute(pool)
            .await?;
        Ok(())
    }
}

/// Email verification row. Maps to the `email_verifications` table.
#[derive(Debug, Clone, FromRow)]
pub struct EmailVerificationRow {
    pub id: Uuid,
    pub email: String,
    pub code: String,
    pub attempts: i32,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl EmailVerificationRow {
    pub async fn create(
        pool: &PgPool,
        email: &str,
        code: &str,
        expires_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            "INSERT INTO email_verifications (email, code, expires_at)
             VALUES ($1, $2, $3) RETURNING *",
        )
        .bind(email)
        .bind(code)
        .bind(expires_at)
        .fetch_one(pool)
        .await
    }

    pub async fn find_latest_by_email(pool: &PgPool, email: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM email_verifications WHERE email = $1 ORDER BY created_at DESC LIMIT 1")
            .bind(email)
            .fetch_optional(pool)
            .await
    }

    pub async fn increment_attempts(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE email_verifications SET attempts = attempts + 1 WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn delete_by_email(pool: &PgPool, email: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM email_verifications WHERE email = $1")
            .bind(email)
            .execute(pool)
            .await?;
        Ok(())
    }
}

/// Invite code row. Maps to the `invite_codes` table.
#[derive(Debug, Clone, FromRow)]
pub struct InviteCodeRow {
    pub id: Uuid,
    pub code: String,
    pub max_uses: i32,
    pub use_count: i32,
    pub is_active: bool,
    pub created_by: Option<Uuid>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl InviteCodeRow {
    pub async fn find_by_code(pool: &PgPool, code: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM invite_codes WHERE code = $1")
            .bind(code)
            .fetch_optional(pool)
            .await
    }

    pub async fn create(
        pool: &PgPool,
        code: &str,
        max_uses: i32,
        created_by: Option<Uuid>,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            "INSERT INTO invite_codes (code, max_uses, created_by)
             VALUES ($1, $2, $3) RETURNING *",
        )
        .bind(code)
        .bind(max_uses)
        .bind(created_by)
        .fetch_one(pool)
        .await
    }

    pub async fn consume(pool: &PgPool, code: &str) -> Result<bool, sqlx::Error> {
        // Atomically increment use_count and deactivate if max reached
        let result = sqlx::query(
            "UPDATE invite_codes
             SET use_count = use_count + 1,
                 is_active = CASE WHEN use_count + 1 >= max_uses THEN FALSE ELSE TRUE END
             WHERE code = $1 AND is_active = TRUE AND use_count < max_uses",
        )
        .bind(code)
        .execute(pool)
        .await?;

        Ok(result.rows_affected() > 0)
    }
}

/// Password reset token row. Maps to the `password_resets` table.
#[derive(Debug, Clone, FromRow)]
pub struct PasswordResetRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub token_hash: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub used: bool,
    pub used_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl PasswordResetRow {
    pub async fn create(
        pool: &PgPool,
        user_id: Uuid,
        token_hash: &str,
        expires_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            "INSERT INTO password_resets (user_id, token_hash, expires_at)
             VALUES ($1, $2, $3) RETURNING *",
        )
        .bind(user_id)
        .bind(token_hash)
        .bind(expires_at)
        .fetch_one(pool)
        .await
    }

    pub async fn find_by_hash(pool: &PgPool, token_hash: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM password_resets WHERE token_hash = $1")
            .bind(token_hash)
            .fetch_optional(pool)
            .await
    }

    pub async fn mark_used(pool: &PgPool, id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE password_resets SET used = TRUE, used_at = NOW() WHERE id = $1")
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Delete all password reset tokens for a user (used during account deletion).
    pub async fn delete_all_for_user(pool: &PgPool, user_id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM password_resets WHERE user_id = $1")
            .bind(user_id)
            .execute(pool)
            .await?;
        Ok(())
    }
}