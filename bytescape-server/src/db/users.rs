//! User database operations.

use sqlx::PgPool;
use uuid::Uuid;

/// Row shape for the `users` table.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct UserRow {
    pub id: Uuid,
    pub username: String,
    pub display_name: String,
    pub email: Option<String>,
    pub password_hash: String,
    pub public_key: String,
    pub encrypted_privkey: Option<String>,
    pub recovery_escrow: Option<String>,
    pub bio: String,
    pub avatar_url: Option<String>,
    pub header_url: Option<String>,
    pub theme: String,
    pub custom_css: String,
    pub location: Option<String>,
    pub website: Option<String>,
    pub pronouns: Option<String>,
    pub relationship_status: Option<String>,
    pub birthday: Option<chrono::NaiveDate>,
    pub occupation: Option<String>,
    pub interests: Vec<String>,
    pub widget_layout: serde_json::Value,
    pub widget_themes: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl UserRow {
    /// Create a new user.
    pub async fn create(
        pool: &PgPool,
        username: &str,
        email: &str,
        password_hash: &str,
        public_key: &str,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            INSERT INTO users (username, display_name, email, password_hash, public_key)
            VALUES ($1, $2, $3, $4, $5)
            RETURNING *
            "#,
        )
        .bind(username)
        .bind(username) // display_name defaults to username
        .bind(email)
        .bind(password_hash)
        .bind(public_key)
        .fetch_one(pool)
        .await
    }

    /// Find a user by ID.
    pub async fn find_by_id(pool: &PgPool, id: Uuid) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM users WHERE id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await
    }

    /// Find a user by email.
    pub async fn find_by_email(pool: &PgPool, email: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM users WHERE email = $1")
            .bind(email)
            .fetch_optional(pool)
            .await
    }

    /// Find a user by username.
    pub async fn find_by_username(pool: &PgPool, username: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM users WHERE username = $1")
            .bind(username)
            .fetch_optional(pool)
            .await
    }

    /// Update profile fields.
    pub async fn update_profile(
        pool: &PgPool,
        id: Uuid,
        display_name: &str,
        bio: &str,
        theme: &str,
        custom_css: &str,
        avatar_url: Option<&str>,
        header_url: Option<&str>,
        location: Option<&str>,
        website: Option<&str>,
        pronouns: Option<&str>,
        relationship_status: Option<&str>,
        birthday: Option<chrono::NaiveDate>,
        occupation: Option<&str>,
        interests: Option<&[String]>,
        widget_layout: Option<&serde_json::Value>,
        widget_themes: Option<&serde_json::Value>,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            r#"
            UPDATE users
            SET display_name = $1, bio = $2, theme = $3, custom_css = $4,
                avatar_url = COALESCE($6, avatar_url),
                header_url = COALESCE($7, header_url),
                location = $8,
                website = $9,
                pronouns = $10,
                relationship_status = $11,
                birthday = $12,
                occupation = $13,
                interests = COALESCE($14, interests),
                widget_layout = COALESCE($15, widget_layout),
                widget_themes = COALESCE($16, widget_themes),
                updated_at = NOW()
            WHERE id = $5
            RETURNING *
            "#,
        )
        .bind(display_name)
        .bind(bio)
        .bind(theme)
        .bind(custom_css)
        .bind(id)
        .bind(avatar_url)
        .bind(header_url)
        .bind(location)
        .bind(website)
        .bind(pronouns)
        .bind(relationship_status)
        .bind(birthday)
        .bind(occupation)
        .bind(interests)
        .bind(widget_layout)
        .bind(widget_themes)
        .fetch_one(pool)
        .await
    }

    /// Store the encrypted private key (from client-side key generation).
    pub async fn store_encrypted_privkey(
        pool: &PgPool,
        id: Uuid,
        encrypted_privkey: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE users SET encrypted_privkey = $1 WHERE id = $2")
            .bind(encrypted_privkey)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Store the recovery escrow bundle.
    pub async fn store_recovery_escrow(
        pool: &PgPool,
        id: Uuid,
        escrow: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE users SET recovery_escrow = $1 WHERE id = $2")
            .bind(escrow)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Set the avatar URL.
    pub async fn set_avatar(
        pool: &PgPool,
        id: Uuid,
        url: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE users SET avatar_url = $1 WHERE id = $2")
            .bind(url)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Set the header URL.
    pub async fn set_header_url(
        pool: &PgPool,
        id: Uuid,
        url: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE users SET header_url = $1 WHERE id = $2")
            .bind(url)
            .bind(id)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Count total users.
    pub async fn count(pool: &PgPool) -> Result<i64, sqlx::Error> {
        sqlx::query_scalar("SELECT COUNT(*) FROM users")
            .fetch_one(pool)
            .await
    }
}
