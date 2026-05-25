//! Application configuration loaded from environment variables.

use std::env;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub database_url: String,
    pub s3_endpoint: String,
    pub s3_access_key: String,
    pub s3_secret_key: String,
    pub s3_bucket: String,
    pub s3_public_base_url: String,
    pub domain: String,
    pub jwt_secret: String,
    pub log_level: String,
    pub google_client_id: String,
    pub google_client_secret: String,

    // Bluesky OAuth — registered client for the AT Protocol OAuth flow
    pub bluesky_client_id: String,
    pub bluesky_redirect_uri: String,

    // Mastodon OAuth (fallback instance for app registration)
    pub mastodon_redirect_uri: String,

    // Frontend URL for OAuth callback redirects
    pub frontend_url: String,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, String> {
        Ok(Self {
            database_url: env::var("DATABASE_URL").map_err(|_| "DATABASE_URL must be set".to_string())?,
            s3_endpoint: env::var("S3_ENDPOINT").unwrap_or_else(|_| "http://localhost:9000".to_string()),
            s3_access_key: env::var("S3_ACCESS_KEY").unwrap_or_else(|_| "minioadmin".to_string()),
            s3_secret_key: env::var("S3_SECRET_KEY").unwrap_or_else(|_| "minioadmin".to_string()),
            s3_bucket: env::var("S3_BUCKET").unwrap_or_else(|_| "bytescape-media".to_string()),
            s3_public_base_url: env::var("S3_PUBLIC_BASE_URL").unwrap_or_default(),
            domain: env::var("DOMAIN").unwrap_or_else(|_| "bytescape.social".to_string()),
            jwt_secret: env::var("JWT_SECRET").map_err(|_| "JWT_SECRET must be set".to_string())?,
            log_level: env::var("RUST_LOG").unwrap_or_else(|_| "info".to_string()),
            google_client_id: env::var("GOOGLE_CLIENT_ID").unwrap_or_default(),
            google_client_secret: env::var("GOOGLE_CLIENT_SECRET").unwrap_or_default(),

            bluesky_client_id: env::var("BLUESKY_CLIENT_ID")
                .unwrap_or_else(|_| "http://localhost:8080/oauth/client-metadata.json".to_string()),
            bluesky_redirect_uri: env::var("BLUESKY_REDIRECT_URI")
                .unwrap_or_else(|_| "http://localhost:8080/api/auth/bluesky/callback".to_string()),

            mastodon_redirect_uri: env::var("MASTODON_REDIRECT_URI")
                .unwrap_or_else(|_| "http://localhost:8080/api/auth/mastodon/callback".to_string()),

            frontend_url: env::var("FRONTEND_URL")
                .unwrap_or_else(|_| "http://localhost:5173".to_string()),
        })
    }
}
