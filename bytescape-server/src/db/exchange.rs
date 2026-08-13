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

    /// Increment the listing's view counter (no dedup — same philosophy as the
    /// profile visitor counter; a simple counter suffices, exchange spec §1.2).
    pub async fn increment_view_count(pool: &PgPool, uri: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE exchange_listings SET view_count = view_count + 1 WHERE uri = $1")
            .bind(uri)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Set the listing status (active | sold | expired). Owner-gated in the
    /// API layer; the row is rewritten here so the firehose reconcile keeps
    /// the same value.
    pub async fn set_status(pool: &PgPool, uri: &str, status: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE exchange_listings SET status = $2, indexed_at = NOW() WHERE uri = $1")
            .bind(uri)
            .bind(status)
            .execute(pool)
            .await?;
        Ok(())
    }

    /// Update the mutable listing fields (edit, owner-gated in the API layer).
    pub async fn update_fields(
        pool: &PgPool,
        uri: &str,
        title: &str,
        description: Option<&str>,
        price: Option<&str>,
        category: Option<&str>,
        image_urls: Option<&[String]>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "UPDATE exchange_listings
             SET title = $2, description = $3, price = $4, category = $5,
                 image_urls = $6, indexed_at = NOW()
             WHERE uri = $1",
        )
        .bind(uri)
        .bind(title)
        .bind(description)
        .bind(price)
        .bind(category)
        .bind(image_urls)
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Remove a listing from the index (PDS delete — owner-gated in the API).
    pub async fn delete_by_uri(pool: &PgPool, uri: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM exchange_listings WHERE uri = $1")
            .bind(uri)
            .execute(pool)
            .await?;
        Ok(())
    }
}

/// Auto-expire stale active listings (exchange spec §1.1: "auto-expire after
/// configurable period"). Idempotent — safe to run before every browse.
pub async fn expire_stale_listings(
    pool: &PgPool,
    after_days: i64,
) -> Result<usize, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE exchange_listings
         SET status = 'expired', indexed_at = NOW()
         WHERE status = 'active' AND created_at < NOW() - ($1::int * INTERVAL '1 day')",
    )
    .bind(after_days)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() as usize)
}

/// Browse-filtered listing query. `author_did` restricts to one seller's
/// listings (the "My Listings" tab); `status` filters by listing state.
/// `cursor` is an RFC3339 `created_at` from the previous page. `order` is
/// one of newest | price-asc | price-desc | most-viewed.
#[allow(clippy::too_many_arguments)]
pub async fn list_exchange_listings(
    pool: &PgPool,
    search: Option<&str>,
    category: Option<&str>,
    status: Option<&str>,
    author_did: Option<&str>,
    order: &str,
    cursor: Option<chrono::DateTime<chrono::Utc>>,
    limit: i64,
) -> Result<Vec<ExchangeListingRow>, sqlx::Error> {
    // Numeric interpretation of the free-form price is best-effort for
    // sorting ("$45", "$50/hr", "OBO 100" → first number found; "Free",
    // "Trade" → NULL, sorted last). NOTE: Postgres `substring` returns the
    // FIRST parenthesized group, so the whole number is wrapped in the group.
    let price_expr = "substring(el.price FROM '([0-9]+(\\.[0-9]+)?)')::numeric";
    let order_sql = match order {
        "price-asc" => format!("{price_expr} ASC NULLS LAST, el.created_at DESC"),
        "price-desc" => format!("{price_expr} DESC NULLS LAST, el.created_at DESC"),
        "most-viewed" => "el.view_count DESC, el.created_at DESC".to_string(),
        _ => "el.created_at DESC".to_string(),
    };
    let cursor_pred = "el.created_at < $6::timestamptz";

    let sql = format!(
        "SELECT el.uri, el.cid, el.author_did, el.title, el.description, el.price,
                el.category, el.image_urls, el.status, el.view_count, el.created_at, el.indexed_at
         FROM exchange_listings el
         WHERE ($1::text IS NULL OR el.title ILIKE '%' || $1 || '%' OR el.description ILIKE '%' || $1 || '%')
           AND ($2::text IS NULL OR el.category = $2)
           AND ($3::text IS NULL OR el.status = $3)
           AND ($4::text IS NULL OR el.author_did = $4)
           AND ($6::timestamptz IS NULL OR {cursor_pred})
         ORDER BY {order_sql}
         LIMIT $5"
    );

    let rows = sqlx::query_as::<_, ExchangeListingRow>(&sql)
        .bind(search)
        .bind(category)
        .bind(status)
        .bind(author_did)
        .bind(limit)
        .bind(cursor)
        .fetch_all(pool)
        .await?;
    Ok(rows)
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
