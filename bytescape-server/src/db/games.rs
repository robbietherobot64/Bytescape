//! Games directory access (FR-18, BYTES-64).
//!
//! The games table is a discovery portal — a curated directory of AT Protocol
//! games users can log into with their Bluesky identity. Bytescape never hosts
//! game code; each entry links out to the game's own site (no hosting).

use sqlx::{FromRow, PgPool};

#[derive(Debug, Clone, FromRow)]
pub struct GameRow {
    pub id: i32,
    pub name: String,
    pub description: String,
    pub url: String,
    pub logo_url: Option<String>,
    pub category: Option<String>,
    pub featured: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl GameRow {
    /// All games, featured first then by name. Optional category filter.
    pub async fn list(pool: &PgPool, category: Option<&str>) -> Result<Vec<Self>, sqlx::Error> {
        match category {
            Some(c) => {
                sqlx::query_as::<_, GameRow>(
                    "SELECT * FROM games WHERE category = $1 ORDER BY featured DESC, name ASC",
                )
                .bind(c)
                .fetch_all(pool)
                .await
            }
            None => {
                sqlx::query_as::<_, GameRow>(
                    "SELECT * FROM games ORDER BY featured DESC, name ASC",
                )
                .fetch_all(pool)
                .await
            }
        }
    }

    /// Distinct categories present in the directory.
    pub async fn categories(pool: &PgPool) -> Result<Vec<String>, sqlx::Error> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT DISTINCT category FROM games WHERE category IS NOT NULL ORDER BY category",
        )
        .fetch_all(pool)
        .await?;
        Ok(rows.into_iter().map(|(c,)| c).collect())
    }
}
