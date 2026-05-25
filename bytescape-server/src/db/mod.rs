//! Database connection, migration runner, and entity modules.

use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

pub mod users;
pub mod actors;
pub mod posts;
pub mod media;
pub mod follows;
pub mod followers;
pub mod imports;
pub mod delivery;
pub mod accounts;
pub mod subscriptions;
pub mod wall;
pub mod reactions;
pub mod events;
pub mod event_rsvps;
pub mod event_comments;
pub mod matrix;
pub mod chat;

/// A connection pool for Postgres.
pub type DbPool = PgPool;

const MIGRATIONS_001: &str = include_str!("../../migrations/001_initial.sql");
const MIGRATIONS_002: &str = include_str!("../../migrations/002_content_integration.sql");
const MIGRATIONS_003: &str = include_str!("../../migrations/003_subscriptions_updated_at.sql");
const MIGRATIONS_004: &str = include_str!("../../migrations/004_events.sql");
const MIGRATIONS_005: &str = include_str!("../../migrations/005_profile_fields.sql");
const MIGRATIONS_006: &str = include_str!("../../migrations/006_wall.sql");
const MIGRATIONS_007: &str = include_str!("../../migrations/007_reactions.sql");
const MIGRATIONS_008: &str = include_str!("../../migrations/008_event_rsvps.sql");
const MIGRATIONS_009: &str = include_str!("../../migrations/009_events_cascade.sql");
const MIGRATIONS_010: &str = include_str!("../../migrations/010_event_comments.sql");
const MIGRATIONS_011: &str = include_str!("../../migrations/011_matrix.sql");
const MIGRATIONS_012: &str = include_str!("../../migrations/012_reactions_metadata.sql");
const MIGRATIONS_013: &str = include_str!("../../migrations/013_chat_cache.sql");
const MIGRATIONS_014: &str = include_str!("../../migrations/014_widget_layout.sql");
const MIGRATIONS_015: &str = include_str!("../../migrations/015_media_user_id.sql");

/// Connect to Postgres and run migrations.
pub async fn connect(database_url: &str) -> DbPool {
    let pool = PgPoolOptions::new()
        .max_connections(20)
        .connect(database_url)
        .await
        .expect("Failed to connect to Postgres");

    tracing::info!("Connected to Postgres");

    run_migrations(&pool).await;
    pool
}

/// Run the SQL migration file idempotently.
pub async fn run_migrations(pool: &DbPool) {
    sqlx::raw_sql(MIGRATIONS_001)
        .execute(pool)
        .await
        .expect("Migration 001 failed");

    sqlx::raw_sql(MIGRATIONS_002)
        .execute(pool)
        .await
        .expect("Migration 002 failed");

    sqlx::raw_sql(MIGRATIONS_003)
        .execute(pool)
        .await
        .expect("Migration 003 failed");

    sqlx::raw_sql(MIGRATIONS_004)
        .execute(pool)
        .await
        .expect("Migration 004 failed");

    sqlx::raw_sql(MIGRATIONS_005)
        .execute(pool)
        .await
        .expect("Migration 005 failed");

    sqlx::raw_sql(MIGRATIONS_006)
        .execute(pool)
        .await
        .expect("Migration 006 failed");

    sqlx::raw_sql(MIGRATIONS_007)
        .execute(pool)
        .await
        .expect("Migration 007 failed");

    sqlx::raw_sql(MIGRATIONS_008)
        .execute(pool)
        .await
        .expect("Migration 008 failed");

    sqlx::raw_sql(MIGRATIONS_009)
        .execute(pool)
        .await
        .expect("Migration 009 failed");

    sqlx::raw_sql(MIGRATIONS_010)
        .execute(pool)
        .await
        .expect("Migration 010 failed");

    sqlx::raw_sql(MIGRATIONS_011)
        .execute(pool)
        .await
        .expect("Migration 011 failed");

    sqlx::raw_sql(MIGRATIONS_012)
        .execute(pool)
        .await
        .expect("Migration 012 failed");

    sqlx::raw_sql(MIGRATIONS_013)
        .execute(pool)
        .await
        .expect("Migration 013 failed");

    sqlx::raw_sql(MIGRATIONS_014)
        .execute(pool)
        .await
        .expect("Migration 014 failed");

    sqlx::raw_sql(MIGRATIONS_015)
        .execute(pool)
        .await
        .expect("Migration 015 failed");

    tracing::info!("Migrations applied successfully");
}
