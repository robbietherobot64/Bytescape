#![allow(dead_code)]

use sqlx::{FromRow, PgPool};

#[derive(Debug, Clone, FromRow)]
pub struct ExchangeListingRow {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub title: String,
    pub description: Option<String>,
    pub price: Option<String>,
    pub category: Option<String>,
    pub image_urls: Option<Vec<String>>,
    pub status: String,
    pub view_count: i32,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl ExchangeListingRow {
    pub async fn upsert(pool: &PgPool, row: &NewExchangeListing) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO exchange_listings (uri, cid, author_did, title, description, price, category, image_urls, status, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW())
             ON CONFLICT (uri) DO UPDATE SET cid = $2, title = $4, description = $5, price = $6, category = $7, image_urls = $8, status = $9, indexed_at = NOW()",
        )
        .bind(&row.uri).bind(&row.cid).bind(&row.author_did).bind(&row.title)
        .bind(&row.description).bind(&row.price).bind(&row.category).bind(&row.image_urls)
        .bind(&row.status).bind(row.created_at)
        .execute(pool).await?;
        Ok(())
    }

    pub async fn find_by_uri(pool: &PgPool, uri: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM exchange_listings WHERE uri = $1").bind(uri).fetch_optional(pool).await
    }

    pub async fn list_active(
        pool: &PgPool,
        limit: i64,
        cursor: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Result<Vec<Self>, sqlx::Error> {
        match cursor {
            Some(c) => sqlx::query_as("SELECT * FROM exchange_listings WHERE status = 'active' AND created_at < $1 ORDER BY created_at DESC LIMIT $2")
                .bind(c).bind(limit).fetch_all(pool).await,
            None => sqlx::query_as("SELECT * FROM exchange_listings WHERE status = 'active' ORDER BY created_at DESC LIMIT $1")
                .bind(limit).fetch_all(pool).await,
        }
    }
}

pub struct NewExchangeListing {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub title: String,
    pub description: Option<String>,
    pub price: Option<String>,
    pub category: Option<String>,
    pub image_urls: Option<Vec<String>>,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}