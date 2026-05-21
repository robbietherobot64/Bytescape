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

/// A connection pool for Postgres.
pub type DbPool = PgPool;

const MIGRATIONS: &str = include_str!("../../migrations/001_initial.sql");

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
    // Use a SQL transaction so the entire schema lands atomically
    sqlx::raw_sql(MIGRATIONS)
        .execute(pool)
        .await
        .expect("Migration failed");

    tracing::info!("Migrations applied successfully");
}
