use std::env;

/// Application configuration loaded from environment variables.
///
/// Required variables will panic at startup if missing. Optional variables
/// have sensible defaults for local development.
#[derive(Debug, Clone)]
pub struct AppConfig {
    // Required
    pub database_url: String,
    pub jwt_secret: String,

    // Server
    pub domain: String,
    pub port: u16,
    pub frontend_url: String,

    // S3 storage (optional — falls back to local file storage)
    pub s3_endpoint: Option<String>,
    pub s3_access_key: Option<String>,
    pub s3_secret_key: Option<String>,
    pub s3_bucket: Option<String>,
    pub s3_public_base_url: Option<String>,

    // OAuth — Bluesky
    pub bluesky_client_id: String,
    pub bluesky_redirect_uri: String,
    pub bluesky_authorize_url: String,
    pub bluesky_token_url: String,
    pub bluesky_par_url: String,
    pub bluesky_plc_directory: String,
    pub bluesky_scope: String,

    // Chat (AD-01d / BYTES-63): Bluesky's chat service base URL for the
    // 1:1 DM client (`chat.bsky.convo.*` XRPC endpoints). Bytescape acts
    // as a chat client; the AppView DB is not involved in DMs at all.
    pub chat_service_url: String,

    // OAuth — Mastodon
    pub mastodon_redirect_uri: String,

    // OAuth — Google
    pub google_client_id: String,
    pub google_client_secret: String,

    // Email (SMTP)
    pub smtp_host: String,
    // Dev mode: log verification codes instead of sending email
    pub dev_email: bool,
    pub smtp_port: u16,
    pub smtp_username: String,
    pub smtp_password: String,
    pub smtp_from_address: String,

    // Captcha
    pub hcaptcha_secret: String,
    pub hcaptcha_site_key: String,

    // Access control
    pub require_invite_code: bool,
    pub admin_token: String,
}

impl AppConfig {
    /// Load configuration from environment variables.
    ///
    /// Panics if required variables (`DATABASE_URL`, `JWT_SECRET`) are missing.
    pub fn from_env() -> Self {
        dotenvy::dotenv().ok();

        Self {
            // Required
            database_url: required_env("DATABASE_URL"),
            jwt_secret: required_env("JWT_SECRET"),

            // Server
            domain: env_or("DOMAIN", "bytescape.social"),
            port: env_or("PORT", "8080").parse().expect("PORT must be a number"),
            frontend_url: env_or("FRONTEND_URL", "http://localhost:1420"),

            // S3
            s3_endpoint: optional_env("S3_ENDPOINT"),
            s3_access_key: optional_env("S3_ACCESS_KEY"),
            s3_secret_key: optional_env("S3_SECRET_KEY"),
            s3_bucket: optional_env("S3_BUCKET"),
            s3_public_base_url: optional_env("S3_PUBLIC_BASE_URL"),

            // OAuth — Bluesky
            bluesky_client_id: env_or(
                "BLUESKY_CLIENT_ID",
                "http://127.0.0.1:8080/oauth/client-metadata.json",
            ),
            bluesky_redirect_uri: env_or(
                "BLUESKY_REDIRECT_URI",
                "http://127.0.0.1:8080/api/auth/bluesky/callback",
            ),
            bluesky_authorize_url: env_or(
                "BLUESKY_AUTHORIZE_URL",
                "https://bsky.social/oauth/authorize",
            ),
            bluesky_token_url: env_or(
                "BLUESKY_TOKEN_URL",
                "https://bsky.social/oauth/token",
            ),
            bluesky_par_url: env_or(
                "BLUESKY_PAR_URL",
                "https://bsky.social/oauth/par",
            ),
            bluesky_plc_directory: env_or(
                "BLUESKY_PLC_DIRECTORY",
                "https://plc.directory",
            ),
            bluesky_scope: env_or(
                "BLUESKY_SCOPE",
                "atproto transition:generic",
            ),

            // Chat service (AD-01d): the same service serves both PDS user
            // classes — it resolves DIDs regardless of hosting.
            chat_service_url: env_or("CHAT_SERVICE_URL", "https://chat.bsky.social"),

            // OAuth — Mastodon
            mastodon_redirect_uri: env_or(
                "MASTODON_REDIRECT_URI",
                "http://localhost:8080/api/auth/mastodon/callback",
            ),

            // OAuth — Google
            google_client_id: env_or("GOOGLE_CLIENT_ID", ""),
            google_client_secret: env_or("GOOGLE_CLIENT_SECRET", ""),

            // Email
            smtp_host: env_or("SMTP_HOST", "localhost"),
            smtp_port: env_or("SMTP_PORT", "587")
                .parse()
                .expect("SMTP_PORT must be a number"),
            smtp_username: env_or("SMTP_USERNAME", ""),
            smtp_password: env_or("SMTP_PASSWORD", ""),
            dev_email: matches!(env_or("DEV_EMAIL", "0").as_str(), "1" | "true" | "yes"),
            smtp_from_address: env_or("SMTP_FROM_ADDRESS", "noreply@bytescape.social"),

            // Captcha
            hcaptcha_secret: env_or("HCAPTCHA_SECRET", ""),
            hcaptcha_site_key: env_or("HCAPTCHA_SITE_KEY", ""),

            // Access control
            require_invite_code: env_or("REQUIRE_INVITE_CODE", "true")
                .parse()
                .expect("REQUIRE_INVITE_CODE must be true/false"),
            admin_token: env_or("ADMIN_TOKEN", "changeme-admin-token"),
        }
    }

    /// Whether S3 storage is configured (vs local file storage).
    pub fn has_s3(&self) -> bool {
        self.s3_bucket.is_some()
    }
}

fn required_env(key: &str) -> String {
    env::var(key).unwrap_or_else(|_| panic!("required environment variable {} is not set", key))
}

fn env_or(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_string())
}

fn optional_env(key: &str) -> Option<String> {
    env::var(key).ok().filter(|v| !v.is_empty())
}
