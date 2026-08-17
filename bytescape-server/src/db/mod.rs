pub mod users;
pub mod pds;
pub mod linked_accounts;
pub mod oauth;
pub mod appview;
pub mod archive;
pub mod events;
pub mod exchange;
pub mod games;
pub mod chat;
pub mod notifications;
pub mod feed_sources;
pub mod engagement;

use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

/// Type alias for the database connection pool.
pub type DbPool = PgPool;

/// SQL migration files, embedded at compile time.
const MIGRATIONS: &[(&str, &str)] = &[
    ("001_users_and_auth", include_str!("../../migrations/001_users_and_auth.sql")),
    ("002_pds", include_str!("../../migrations/002_pds.sql")),
    ("003_linked_accounts", include_str!("../../migrations/003_linked_accounts.sql")),
    ("004_appview_core", include_str!("../../migrations/004_appview_core.sql")),
    ("005_archive", include_str!("../../migrations/005_archive.sql")),
    ("006_events", include_str!("../../migrations/006_events.sql")),
    ("007_exchange", include_str!("../../migrations/007_exchange.sql")),
    ("008_chat", include_str!("../../migrations/008_chat.sql")),
    ("009_app_features", include_str!("../../migrations/009_app_features.sql")),
    ("010_oauth_sessions", include_str!("../../migrations/010_oauth_sessions.sql")),
    ("011_profile", include_str!("../../migrations/011_profile.sql")),
    ("012_password_resets", include_str!("../../migrations/012_password_resets.sql")),
    ("013_appview_custom_lexicons", include_str!("../../migrations/013_appview_custom_lexicons.sql")),
    ("014_import_dedupe", include_str!("../../migrations/014_import_dedupe.sql")),
    ("015_archive_contacts", include_str!("../../migrations/015_archive_contacts.sql")),
    ("016_social_graph", include_str!("../../migrations/016_social_graph.sql")),
    ("017_feed_sources", include_str!("../../migrations/017_feed_sources.sql")),
    ("018_search", include_str!("../../migrations/018_search.sql")),
    ("019_engagement", include_str!("../../migrations/019_engagement.sql")),
    ("020_notifications_wall", include_str!("../../migrations/020_notifications_wall.sql")),
    ("021_games_directory", include_str!("../../migrations/021_games_directory.sql")),
    ("022_feed_sources_rss", include_str!("../../migrations/022_feed_sources_rss.sql")),
];

/// Create a connection pool and run all migrations.
///
/// Migrations are idempotent (use `CREATE TABLE IF NOT EXISTS`),
/// so they're safe to run on every startup.
pub async fn connect(database_url: &str) -> Result<DbPool, sqlx::Error> {
    let pool = PgPoolOptions::new()
        .max_connections(20)
        .connect(database_url)
        .await?;

    run_migrations(&pool).await?;

    Ok(pool)
}

/// Run all migrations in order. Each migration is executed as a single SQL batch.
/// Migrations use `IF NOT EXISTS` so they're safe to re-run.
///
/// The whole batch runs in one transaction guarded by a Postgres advisory
/// lock. Concurrent callers (e.g. parallel test threads each opening a pool,
/// or multiple app instances) otherwise deadlock on DDL like
/// `ALTER TABLE ... ADD COLUMN IF NOT EXISTS`.
async fn run_migrations(pool: &DbPool) -> Result<(), sqlx::Error> {
    let mut tx = pool.begin().await?;
    // 0x6279746573636170 = "bytescap" — a fixed, project-scoped lock key.
    sqlx::raw_sql("SELECT pg_advisory_xact_lock(0x6279746573636170)")
        .execute(&mut *tx)
        .await?;
    for (name, sql) in MIGRATIONS {
        tracing::info!(migration = name, "running migration");
        sqlx::raw_sql(sql).execute(&mut *tx).await?;
        tracing::info!(migration = name, "migration complete");
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "requires running Postgres"]
    async fn test_connect_and_migrate() {
        let database_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "postgres://bytescape:bytescape@localhost:5432/bytescape".to_string());
        let pool = connect(&database_url).await.expect("should connect");

        // Verify migrations ran: the users table exists and is queryable.
        // (Row count is NOT asserted — this runs against the shared dev
        // database, which legitimately contains rows from other tests/dev.)
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM users")
            .fetch_one(&pool)
            .await
            .expect("should query users table");
        assert!(row.0 >= 0, "users table should be queryable");
    }

    #[tokio::test]
    #[ignore = "requires running Postgres"]
    async fn test_all_tables_exist() {
        let database_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "postgres://bytescape:bytescape@localhost:5432/bytescape".to_string());
        let pool = connect(&database_url).await.expect("should connect");

        let expected_tables = vec![
            "users", "refresh_tokens", "email_verifications", "invite_codes",
            "pds_accounts", "pds_ipld_blocks", "pds_repo_roots", "pds_firehose_seq",
            "pds_indexed_records", "pds_consumer_offset",
            "linked_accounts",
            "appview_did_handle", "appview_profiles", "appview_posts",
            "appview_likes", "appview_follows",
            "archive_posts", "import_sessions",
            "events", "event_rsvps",
            "exchange_listings",
            "spaces", "space_members", "rooms", "room_messages",
            "notifications", "muted_accounts", "import_errors",
            "appview_reposts", "post_reactions", "post_comments",
        ];

        for table in expected_tables {
            let result: Result<(i64,), sqlx::Error> = sqlx::query_as(&format!(
                "SELECT COUNT(*) FROM {}",
                table
            ))
            .fetch_one(&pool)
            .await;
            assert!(result.is_ok(), "table {} should exist and be queryable", table);
        }
    }
}
