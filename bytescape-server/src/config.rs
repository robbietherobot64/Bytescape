//! Application configuration loaded from environment variables.

use std::env;

#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Postgres connection string.
    pub database_url: String,
    /// S3-compatible storage endpoint (e.g., "http://localhost:9000").
    pub s3_endpoint: String,
    pub s3_access_key: String,
    pub s3_secret_key: String,
    pub s3_bucket: String,
    /// Domain for the server (e.g., "bytescape.social").
    pub domain: String,
    /// JWT signing secret.
    pub jwt_secret: String,
    /// Log level (RUST_LOG format).
    pub log_level: String,
}

impl AppConfig {
    pub fn from_env() -> Result<Self, String> {
        Ok(Self {
            database_url: env::var("DATABASE_URL")
                .map_err(|_| "DATABASE_URL must be set".to_string())?,
            s3_endpoint: env::var("S3_ENDPOINT")
                .unwrap_or_else(|_| "http://localhost:9000".to_string()),
            s3_access_key: env::var("S3_ACCESS_KEY")
                .map_err(|_| "S3_ACCESS_KEY must be set".to_string())?,
            s3_secret_key: env::var("S3_SECRET_KEY")
                .map_err(|_| "S3_SECRET_KEY must be set".to_string())?,
            s3_bucket: env::var("S3_BUCKET")
                .unwrap_or_else(|_| "bytescape-media".to_string()),
            domain: env::var("DOMAIN")
                .unwrap_or_else(|_| "bytescape.social".to_string()),
            jwt_secret: env::var("JWT_SECRET")
                .map_err(|_| "JWT_SECRET must be set".to_string())?,
            log_level: env::var("RUST_LOG")
                .unwrap_or_else(|_| "info".to_string()),
        })
    }
}
