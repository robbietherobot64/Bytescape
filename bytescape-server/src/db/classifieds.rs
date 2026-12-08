//! Classifieds derived index + local state (favorites, drafts, payments).
//!
//! Records are authoritative in the author's AT repo; these rows are the read
//! model and Bytescape-owned state. Nothing here writes a protocol record.

use serde_json::Value;
use sqlx::{FromRow, PgPool};
use uuid::Uuid;

#[derive(Debug, Clone, FromRow)]
pub struct CategoryRow {
    pub rkey: String,
    pub label: String,
    pub sort_order: i32,
    pub is_active: bool,
    pub requires_fee: bool,
    pub fee_cents: i32,
    pub currency: String,
    pub price_allowed: bool,
    pub allows_offer: bool,
    pub allows_request: bool,
}

#[derive(Debug, Clone, FromRow)]
pub struct ListingRow {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub author_handle: Option<String>,
    pub category: String,
    pub intent: String,
    pub title: String,
    pub description: Option<String>,
    pub price_text: Option<String>,
    pub currency: Option<String>,
    pub status: String,
    pub source: String,
    pub source_record: Option<String>,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
    pub geohash: Option<String>,
    pub location_text: Option<String>,
    pub tags: Vec<String>,
    pub topics: Vec<String>,
    pub labels: Vec<String>,
    pub nsfw: bool,
    pub has_images: bool,
    pub image_urls: Vec<String>,
    pub image_cids: Vec<String>,
    pub view_count: i32,
    pub record_created_at: Option<chrono::DateTime<chrono::Utc>>,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, FromRow)]
pub struct DraftRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub payload: Value,
    pub category: String,
    pub status: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

pub struct NewListing<'a> {
    pub uri: &'a str,
    pub cid: &'a str,
    pub author_did: &'a str,
    pub author_handle: Option<&'a str>,
    pub category: &'a str,
    pub intent: &'a str,
    pub title: &'a str,
    pub description: Option<&'a str>,
    pub price_text: Option<&'a str>,
    pub currency: Option<&'a str>,
    pub status: &'a str,
    pub source: &'a str,
    pub tags: &'a [String],
    pub topics: &'a [String],
    pub labels: &'a [String],
    pub nsfw: bool,
    pub has_images: bool,
    pub image_urls: &'a [String],
    pub image_cids: &'a [String],
    pub lat: Option<f64>,
    pub lng: Option<f64>,
    pub location_text: Option<&'a str>,
    pub record_created_at: chrono::DateTime<chrono::Utc>,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

pub async fn categories(pool: &PgPool, active_only: bool) -> sqlx::Result<Vec<CategoryRow>> {
    let sql = if active_only {
        "SELECT * FROM classified_categories WHERE is_active = TRUE ORDER BY sort_order, rkey"
    } else {
        "SELECT * FROM classified_categories ORDER BY sort_order, rkey"
    };
    sqlx::query_as(sql).fetch_all(pool).await
}

pub async fn category(pool: &PgPool, rkey: &str) -> sqlx::Result<Option<CategoryRow>> {
    sqlx::query_as("SELECT * FROM classified_categories WHERE rkey = $1 AND is_active = TRUE")
        .bind(rkey)
        .fetch_optional(pool)
        .await
}

pub async fn insert_listing(pool: &PgPool, listing: &NewListing<'_>) -> sqlx::Result<()> {
    // Derived storage column: geohash (precision 7 ≈ 150 m) whenever the row
    // carries a resolved point — computed here, at the single index-write
    // point, so no caller can store a point with a missing/mismatched
    // geohash. Storage only; nothing queries it yet.
    let geohash = match (listing.lat, listing.lng) {
        (Some(lat), Some(lng)) => Some(crate::geo::geohash(lat, lng, 7)),
        _ => None,
    };
    sqlx::query(
        r#"INSERT INTO classified_listings
             (uri, cid, author_did, author_handle, category, intent, title, description,
              price_text, currency, status, source, tags, topics, labels, nsfw, has_images,
              image_urls, image_cids, lat, lng, geohash, location_text, record_created_at, expires_at)
           VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25)
           ON CONFLICT (uri) DO UPDATE SET
             cid = EXCLUDED.cid, author_did = EXCLUDED.author_did,
             author_handle = COALESCE(EXCLUDED.author_handle, classified_listings.author_handle),
             category = EXCLUDED.category, intent = EXCLUDED.intent,
             title = EXCLUDED.title, description = EXCLUDED.description,
             price_text = EXCLUDED.price_text, currency = EXCLUDED.currency,
             status = EXCLUDED.status, source = EXCLUDED.source,
             tags = EXCLUDED.tags, topics = EXCLUDED.topics,
             -- Guard: a re-index carrying no self-labels (stale or derived
             -- write) must not clear stored labels/nsfw — the same
             -- blind-spot class as the appview consumer COALESCE guard.
             -- Non-empty incoming labels always overwrite, so authors can
             -- still change or drop specific labels.
             labels = CASE WHEN cardinality(EXCLUDED.labels) = 0
                           THEN classified_listings.labels ELSE EXCLUDED.labels END,
             nsfw = CASE WHEN cardinality(EXCLUDED.labels) = 0
                         THEN classified_listings.nsfw ELSE EXCLUDED.nsfw END,
             has_images = EXCLUDED.has_images,
             image_urls = EXCLUDED.image_urls, image_cids = EXCLUDED.image_cids,
             lat = EXCLUDED.lat, lng = EXCLUDED.lng, geohash = EXCLUDED.geohash,
             location_text = EXCLUDED.location_text,
             record_created_at = EXCLUDED.record_created_at,
             expires_at = EXCLUDED.expires_at, indexed_at = now()"#,
    )
    .bind(listing.uri)
    .bind(listing.cid)
    .bind(listing.author_did)
    .bind(listing.author_handle)
    .bind(listing.category)
    .bind(listing.intent)
    .bind(listing.title)
    .bind(listing.description)
    .bind(listing.price_text)
    .bind(listing.currency)
    .bind(listing.status)
    .bind(listing.source)
    .bind(listing.tags)
    .bind(listing.topics)
    .bind(listing.labels)
    .bind(listing.nsfw)
    .bind(listing.has_images)
    .bind(listing.image_urls)
    .bind(listing.image_cids)
    .bind(listing.lat)
    .bind(listing.lng)
    .bind(geohash)
    .bind(listing.location_text)
    .bind(listing.record_created_at)
    .bind(listing.expires_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn find_listing(pool: &PgPool, uri: &str) -> sqlx::Result<Option<ListingRow>> {
    sqlx::query_as("SELECT * FROM classified_listings WHERE uri = $1")
        .bind(uri)
        .fetch_optional(pool)
        .await
}

#[derive(Debug, Default, Clone)]
pub struct ListingFilter {
    pub category: Option<String>,
    pub intent: Option<String>,
    pub q: Option<String>,
    pub tags: Option<Vec<String>>,
    pub min_price: Option<f64>,
    pub max_price: Option<f64>,
    pub lat_min: Option<f64>,
    pub lat_max: Option<f64>,
    pub lng_min: Option<f64>,
    pub lng_max: Option<f64>,
    pub include_nsfw: bool,
    /// Feed-style scope: `following`, `feeds`, `hashtags`; `None` = Home.
    pub scope: Option<String>,
    /// Viewer for scoped queries (follows/subscriptions). Anonymous → None.
    pub viewer_id: Option<uuid::Uuid>,
    /// One selected hashtag within the hashtags scope.
    pub scope_id: Option<String>,
    pub sort: String,
    pub limit: i64,
    pub offset: i64,
}

/// Browse query. Price is free text, so the numeric sort/filter uses the first
/// numeric run (`"$1,200"` → 1200); rows without a number sort last and never
/// match a numeric range.
pub async fn search(pool: &PgPool, f: &ListingFilter) -> sqlx::Result<Vec<ListingRow>> {
    sqlx::query_as(
        r#"WITH filtered AS (
             SELECT *,
                    substring(replace(price_text, ',', '') from '[0-9]+[.]?[0-9]*')::numeric AS price_num,
                    COALESCE((
                      SELECT count(*) FROM unnest(topics) AS t(topic)
                      WHERE t.topic = ANY(COALESCE(
                        (SELECT interests FROM users WHERE id = $16::uuid), '{}'::text[]
                      ))
                    ), 0) AS interest_score
             FROM classified_listings
             WHERE status = 'active'
               AND (expires_at IS NULL OR expires_at > now())
               AND (source <> 'activitypub' OR indexed_at > now() - INTERVAL '90 days')
               AND ($1::text IS NULL OR category = $1)
               AND ($2::text IS NULL OR intent = $2)
               AND ($3::text IS NULL OR title ILIKE '%' || $3 || '%'
                    OR description ILIKE '%' || $3 || '%')
               AND ($4::text[] IS NULL OR tags && $4)
             AND ($14::boolean OR nsfw = FALSE)
             AND (
               $15::text IS NULL
               OR ($15 = 'following' AND $16::uuid IS NOT NULL AND (
                     author_did IN (SELECT followed_actor FROM follows WHERE follower_id = $16::uuid)
                  OR author_handle IN (SELECT followed_actor FROM follows WHERE follower_id = $16::uuid)))
               OR ($15 = 'hashtags' AND (
                     ($17::text IS NOT NULL AND tags @> ARRAY[$17::text])
                  OR ($17::text IS NULL AND $16::uuid IS NOT NULL
                      AND tags && ARRAY(
                        SELECT lower(regexp_replace(source_id, '^[a-z]+:', ''))
                        FROM subscriptions
                        WHERE user_id = $16::uuid
                          AND category = 'hashtags' AND enabled))))
               OR ($15 = 'feeds' AND source <> 'bytescape')
             )
           )
           SELECT uri, cid, author_did, author_handle, category, intent, title,
                  description, price_text, currency, status, source, source_record,
                  lat, lng, geohash, location_text, tags, topics, labels, nsfw, has_images,
                  image_urls, image_cids, view_count, record_created_at, expires_at
           FROM filtered
           WHERE ($5::numeric IS NULL OR price_num >= $5)
             AND ($6::numeric IS NULL OR price_num <= $6)
             AND ($7::float8 IS NULL OR lat >= $7)
             AND ($8::float8 IS NULL OR lat <= $8)
             AND ($9::float8 IS NULL OR lng >= $9)
             AND ($10::float8 IS NULL OR lng <= $10)
           ORDER BY
             CASE WHEN $11 = 'interests' THEN interest_score END DESC NULLS LAST,
             CASE WHEN $11 = 'price_asc' THEN price_num END ASC NULLS LAST,
             CASE WHEN $11 = 'price_desc' THEN price_num END DESC NULLS LAST,
             record_created_at DESC NULLS LAST, uri
           LIMIT $12 OFFSET $13"#,
    )
    .bind(f.category.as_deref())
    .bind(f.intent.as_deref())
    .bind(f.q.as_deref())
    .bind(f.tags.as_deref())
    .bind(f.min_price)
    .bind(f.max_price)
    .bind(f.lat_min)
    .bind(f.lat_max)
    .bind(f.lng_min)
    .bind(f.lng_max)
    .bind(&f.sort)
    .bind(f.limit.clamp(1, 100))
    .bind(f.offset.max(0))
    .bind(f.include_nsfw)
    .bind(f.scope.as_deref())
    .bind(f.viewer_id)
    .bind(f.scope_id.as_deref())
    .fetch_all(pool)
    .await
}

pub async fn delete_listing(pool: &PgPool, uri: &str) -> sqlx::Result<bool> {
    let result = sqlx::query("DELETE FROM classified_listings WHERE uri = $1")
        .bind(uri)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn create_draft(
    pool: &PgPool,
    id: Uuid,
    user_id: Uuid,
    payload: &Value,
    category: &str,
    status: &str,
) -> sqlx::Result<DraftRow> {
    sqlx::query_as(
        r#"INSERT INTO classified_drafts (id, user_id, payload, category, status)
           VALUES ($1,$2,$3,$4,$5)
           RETURNING id, user_id, payload, category, status, expires_at"#,
    )
    .bind(id)
    .bind(user_id)
    .bind(payload)
    .bind(category)
    .bind(status)
    .fetch_one(pool)
    .await
}

/// Delete unpaid/expired drafts. Published rows are kept for history; the
/// sweep only reclaims local state that could never become a record.
pub async fn purge_expired_drafts(pool: &PgPool) -> sqlx::Result<u64> {
    let result = sqlx::query(
        "DELETE FROM classified_drafts WHERE expires_at < now() AND status <> 'published'",
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Reject an identical active listing by the same author inside a 7-day
/// window (category + case-insensitive title + description). Reposting after
/// expiry is allowed because expired rows are not `active`.
pub async fn has_recent_duplicate(
    pool: &PgPool,
    author_did: &str,
    category: &str,
    title: &str,
    description: Option<&str>,
) -> sqlx::Result<bool> {
    let exists: Option<i32> = sqlx::query_scalar(
        r#"SELECT 1 FROM classified_listings
           WHERE author_did = $1
             AND category = $2
             AND lower(title) = lower($3)
             AND COALESCE(description, '') = COALESCE($4, '')
             AND status = 'active'
             AND indexed_at > now() - INTERVAL '7 days'
           LIMIT 1"#,
    )
    .bind(author_did)
    .bind(category)
    .bind(title)
    .bind(description)
    .fetch_optional(pool)
    .await?;
    Ok(exists.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs Postgres; skips (with a loud line) when the config is absent,
    /// matching the rest of the DB-backed suite.
    #[tokio::test]
    async fn duplicate_window_matches_only_identical_active_rows() {
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping classifieds DB test");
            return;
        };
        let pool = sqlx::PgPool::connect(&config.database_url)
            .await
            .expect("connect DATABASE_URL");
        let author = format!("did:plc:duptest{}", Uuid::new_v4().simple());
        let now = chrono::Utc::now();
        insert_listing(
            &pool,
            &NewListing {
                uri: &format!("at://{author}/com.bytescape.exchange.listing/one"),
                cid: "bafydup",
                author_did: &author,
                author_handle: None,
                category: "for-sale",
                intent: "offer",
                title: "Desk",
                description: Some("Oak"),
                price_text: Some("$40"),
                currency: None,
                status: "active",
                source: "bytescape",
                tags: &[],
                topics: &[],
                labels: &[],
                nsfw: false,
                has_images: false,
                image_urls: &[],
                image_cids: &[],
                lat: None,
                lng: None,
                location_text: None,
                record_created_at: now,
                expires_at: now + chrono::Duration::days(90),
            },
        )
        .await
        .expect("insert fixture");

        assert!(has_recent_duplicate(&pool, &author, "for-sale", "desk", Some("Oak"))
            .await
            .expect("query"));
        assert!(!has_recent_duplicate(&pool, &author, "for-sale", "Chair", Some("Oak"))
            .await
            .expect("query"));
        assert!(!has_recent_duplicate(&pool, &author, "free", "Desk", Some("Oak"))
            .await
            .expect("query"));

        sqlx::query("DELETE FROM classified_listings WHERE author_did = $1")
            .bind(&author)
            .execute(&pool)
            .await
            .expect("cleanup");
    }

    /// Re-index without labels must not clear stored self-labels/nsfw; a
    /// write WITH labels must still overwrite (author can change them).
    #[tokio::test]
    async fn reindex_without_labels_preserves_stored_labels() {
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping classifieds label-guard DB test");
            return;
        };
        let pool = sqlx::PgPool::connect(&config.database_url)
            .await
            .expect("connect DATABASE_URL");
        let author = format!("did:plc:labelguard{}", Uuid::new_v4().simple());
        let uri = format!("at://{author}/com.bytescape.exchange.listing/one");
        let now = chrono::Utc::now();
        let base = NewListing {
            uri: &uri,
            cid: "bafylabelguard",
            author_did: &author,
            author_handle: None,
            category: "for-sale",
            intent: "offer",
            title: "Guard",
            description: None,
            price_text: None,
            currency: None,
            status: "active",
            source: "bytescape",
            tags: &[],
            topics: &[],
            labels: &[String::from("porn")],
            nsfw: true,
            has_images: false,
            image_urls: &[],
            image_cids: &[],
            lat: None,
            lng: None,
            location_text: None,
            record_created_at: now,
            expires_at: now + chrono::Duration::days(90),
        };
        insert_listing(&pool, &base).await.expect("seed labeled row");

        // Stale/derived re-index carrying no labels: must not clear.
        let stale = NewListing { labels: &[], nsfw: false, ..base };
        insert_listing(&pool, &stale).await.expect("stale re-index");
        let (labels, nsfw): (Vec<String>, bool) =
            sqlx::query_as("SELECT labels, nsfw FROM classified_listings WHERE uri = $1")
                .bind(&uri)
                .fetch_one(&pool)
                .await
                .expect("read row");
        assert_eq!(labels, vec!["porn".to_string()], "stale write cleared labels");
        assert!(nsfw, "stale write cleared nsfw");

        // Author changes labels: non-empty incoming always wins.
        let change = NewListing { labels: &[String::from("nudity")], nsfw: false, ..base };
        insert_listing(&pool, &change).await.expect("relabeled re-index");
        let (labels, nsfw): (Vec<String>, bool) =
            sqlx::query_as("SELECT labels, nsfw FROM classified_listings WHERE uri = $1")
                .bind(&uri)
                .fetch_one(&pool)
                .await
                .expect("read row");
        assert_eq!(labels, vec!["nudity".to_string()], "relabeled write did not win");
        assert!(!nsfw, "relabeled write must apply the incoming nsfw");

        sqlx::query("DELETE FROM classified_listings WHERE author_did = $1")
            .bind(&author)
            .execute(&pool)
            .await
            .expect("cleanup");
    }

    use crate::ap::testutil::{connect_pool, unique};

    /// Comment thread: soft-delete hides the row from the thread and the
    /// count; delete is idempotent; deleted rows are gone from find_comment.
    #[tokio::test]
    async fn comment_thread_soft_deletes_and_counts() {
        let Some(pool) = connect_pool().await else { return };
        let username = format!("cc_{}", unique());
        let user = crate::db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");
        let uri = format!(
            "at://did:plc:test/com.bytescape.exchange.listing/{}",
            unique()
        );
        // Fixture listing row: classified_comments.listing_uri is an FK to
        // classified_listings(uri) with ON DELETE CASCADE.
        sqlx::query(
            "INSERT INTO classified_listings (uri, cid, author_did, category, intent, title)
             VALUES ($1, 'bafytest', 'did:plc:test', 'for-sale', 'offer', 'Comment fixture')",
        )
        .bind(&uri)
        .execute(&pool)
        .await
        .expect("fixture listing");
        let a = insert_comment(
            &pool,
            Uuid::new_v4(),
            &uri,
            user.id,
            "did:plc:test",
            Some("tester"),
            "first",
        )
        .await
        .expect("insert a");
        let b = insert_comment(&pool, Uuid::new_v4(), &uri, user.id, "did:plc:test", None, "second")
            .await
            .expect("insert b");

        let listed = comments_for_listing(&pool, &uri, 10).await.expect("list");
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().any(|c| c.id == a.id) && listed.iter().any(|c| c.id == b.id));
        assert_eq!(count_comments(&pool, &uri).await.expect("count"), 2);

        assert!(delete_comment(&pool, a.id).await.expect("delete"), "author delete removes");
        assert!(
            !delete_comment(&pool, a.id).await.expect("replay"),
            "delete is idempotent"
        );
        let after = comments_for_listing(&pool, &uri, 10).await.expect("list 2");
        assert_eq!(after.len(), 1, "soft-deleted rows are hidden");
        assert_eq!(after[0].id, b.id);
        assert_eq!(count_comments(&pool, &uri).await.expect("count 2"), 1);
        assert!(
            find_comment(&pool, a.id).await.expect("find deleted").is_none(),
            "deleted rows are gone from the API view"
        );

        sqlx::query("DELETE FROM classified_comments WHERE listing_uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("cleanup comments");
        let _ = sqlx::query("DELETE FROM classified_listings WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user.id)
            .execute(&pool)
            .await;
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct ExpiryNotice {
    pub uri: String,
    pub author_did: String,
    pub title: String,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

/// Listings entering the last 7 days of their life. The dedupe key includes
/// the expiry date, so a renewal starts a new reminder cycle.
pub async fn due_expiry_notices(pool: &PgPool) -> sqlx::Result<Vec<ExpiryNotice>> {
    sqlx::query_as(
        r#"SELECT uri, author_did, title, expires_at
           FROM classified_listings
           WHERE status = 'active'
             AND expires_at IS NOT NULL
             AND expires_at > now()
             AND expires_at <= now() + INTERVAL '7 days'"#,
    )
    .fetch_all(pool)
    .await
}

/// Local user behind a listing author DID (native PDS or linked Bluesky).
pub async fn user_for_did(pool: &PgPool, did: &str) -> sqlx::Result<Option<Uuid>> {
    sqlx::query_scalar(
        r#"SELECT user_id FROM pds_accounts WHERE did = $1
           UNION ALL
           SELECT user_id FROM linked_accounts
           WHERE provider = 'bluesky' AND external_id = $1
           LIMIT 1"#,
    )
    .bind(did)
    .fetch_optional(pool)
    .await
}

/// Index-only expiry: the AT record is never mutated by a timer.
pub async fn mark_expired(pool: &PgPool) -> sqlx::Result<u64> {
    let result = sqlx::query(
        "UPDATE classified_listings
         SET status = 'expired', indexed_at = now()
         WHERE status = 'active' AND expires_at IS NOT NULL AND expires_at <= now()",
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// Run the lifecycle pass: remind, expire, purge drafts. Returns
/// (reminded, expired, purged).
pub async fn run_lifecycle(pool: &PgPool) -> sqlx::Result<(u64, u64, u64)> {
    let mut reminded = 0u64;
    for notice in due_expiry_notices(pool).await? {
        let Some(user_id) = user_for_did(pool, &notice.author_did).await? else {
            continue;
        };
        let dedupe = format!(
            "listing-expiry:{}:{}",
            notice.uri,
            notice.expires_at.format("%Y-%m-%d")
        );
        let body = format!(
            "“{}” expires on {}. Renew it from My listings to keep it visible.",
            notice.title,
            notice.expires_at.format("%d %b %Y")
        );
        let created = crate::db::notifications::NotificationRow::create_deduped(
            pool,
            user_id,
            "listing_expiry",
            "Listing expiring soon",
            Some(&body),
            Some(serde_json::json!({ "uri": notice.uri })),
            &dedupe,
            None,
            "local",
        )
        .await?;
        if created.is_some() {
            reminded += 1;
        }
    }
    let expired = mark_expired(pool).await?;
    let purged = purge_expired_drafts(pool).await?;
    Ok((reminded, expired, purged))
}

pub async fn add_favorite(pool: &PgPool, user_id: Uuid, uri: &str) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "INSERT INTO classified_favorites (user_id, listing_uri) VALUES ($1, $2)
         ON CONFLICT (user_id, listing_uri) DO NOTHING",
    )
    .bind(user_id)
    .bind(uri)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}

pub async fn remove_favorite(pool: &PgPool, user_id: Uuid, uri: &str) -> sqlx::Result<bool> {
    let result =
        sqlx::query("DELETE FROM classified_favorites WHERE user_id = $1 AND listing_uri = $2")
            .bind(user_id)
            .bind(uri)
            .execute(pool)
            .await?;
    Ok(result.rows_affected() > 0)
}

/// Private favorites list. Missing/withdrawn listings drop out naturally
/// through the inner join, so a favorite never renders a dead card.
pub async fn list_favorites(
    pool: &PgPool,
    user_id: Uuid,
    limit: i64,
    offset: i64,
) -> sqlx::Result<Vec<ListingRow>> {
    sqlx::query_as(
        r#"SELECT l.uri, l.cid, l.author_did, l.author_handle, l.category, l.intent,
                  l.title, l.description, l.price_text, l.currency, l.status, l.source,
                  l.source_record, l.lat, l.lng, l.geohash, l.location_text, l.tags,
                  l.topics, l.labels, l.nsfw, l.has_images, l.image_urls, l.image_cids,
                  l.view_count, l.record_created_at, l.expires_at
           FROM classified_favorites f
           JOIN classified_listings l ON l.uri = f.listing_uri
           WHERE f.user_id = $1
           ORDER BY f.created_at DESC
           LIMIT $2 OFFSET $3"#,
    )
    .bind(user_id)
    .bind(limit.clamp(1, 100))
    .bind(offset.max(0))
    .fetch_all(pool)
    .await
}

/// Every listing owned by the viewer (all statuses) for My listings.
pub async fn list_mine(
    pool: &PgPool,
    user_id: Uuid,
    limit: i64,
    offset: i64,
) -> sqlx::Result<Vec<ListingRow>> {
    sqlx::query_as(
        r#"SELECT l.uri, l.cid, l.author_did, l.author_handle, l.category, l.intent,
                  l.title, l.description, l.price_text, l.currency, l.status, l.source,
                  l.source_record, l.lat, l.lng, l.geohash, l.location_text, l.tags,
                  l.topics, l.labels, l.nsfw, l.has_images, l.image_urls, l.image_cids,
                  l.view_count, l.record_created_at, l.expires_at
           FROM classified_listings l
           WHERE l.author_did IN (
             SELECT did FROM pds_accounts WHERE user_id = $1
             UNION
             SELECT external_id FROM linked_accounts
             WHERE user_id = $1 AND provider = 'bluesky'
           )
           ORDER BY l.indexed_at DESC
           LIMIT $2 OFFSET $3"#,
    )
    .bind(user_id)
    .bind(limit.clamp(1, 100))
    .bind(offset.max(0))
    .fetch_all(pool)
    .await
}

/// Account deletion: drop every listing owned by `author_did` plus any
/// favorites pointing at them. Drafts go with the user FK cascade.
pub async fn purge_author_listings(pool: &PgPool, author_did: &str) -> sqlx::Result<u64> {
    sqlx::query(
        "DELETE FROM classified_favorites
         WHERE listing_uri IN (SELECT uri FROM classified_listings WHERE author_did = $1)",
    )
    .bind(author_did)
    .execute(pool)
    .await?;
    let result = sqlx::query("DELETE FROM classified_listings WHERE author_did = $1")
        .bind(author_did)
        .execute(pool)
        .await?;
    Ok(result.rows_affected())
}

pub async fn uris_for_author(pool: &PgPool, author_did: &str) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar("SELECT uri FROM classified_listings WHERE author_did = $1")
        .bind(author_did)
        .fetch_all(pool)
        .await
}

// ── Listing comments (app-DB only: not an ATProto record, not federated) ──

#[derive(Debug, Clone, FromRow)]
pub struct CommentRow {
    pub id: Uuid,
    pub listing_uri: String,
    pub user_id: Uuid,
    pub author_did: String,
    pub author_handle: Option<String>,
    pub body: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub async fn insert_comment(
    pool: &PgPool,
    id: Uuid,
    listing_uri: &str,
    user_id: Uuid,
    author_did: &str,
    author_handle: Option<&str>,
    body: &str,
) -> sqlx::Result<CommentRow> {
    sqlx::query_as(
        r#"INSERT INTO classified_comments
             (id, listing_uri, user_id, author_did, author_handle, body)
           VALUES ($1,$2,$3,$4,$5,$6)
           RETURNING id, listing_uri, user_id, author_did, author_handle, body, created_at"#,
    )
    .bind(id)
    .bind(listing_uri)
    .bind(user_id)
    .bind(author_did)
    .bind(author_handle)
    .bind(body)
    .fetch_one(pool)
    .await
}

/// Oldest-first thread order. `limit` bounds a hostile thread; the count
/// endpoint keeps the total honest.
pub async fn comments_for_listing(
    pool: &PgPool,
    listing_uri: &str,
    limit: i64,
) -> sqlx::Result<Vec<CommentRow>> {
    sqlx::query_as(
        r#"SELECT id, listing_uri, user_id, author_did, author_handle, body, created_at
           FROM classified_comments
           WHERE listing_uri = $1 AND deleted_at IS NULL
           ORDER BY created_at ASC, id
           LIMIT $2"#,
    )
    .bind(listing_uri)
    .bind(limit.clamp(1, 200))
    .fetch_all(pool)
    .await
}

pub async fn count_comments(pool: &PgPool, listing_uri: &str) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT count(*) FROM classified_comments WHERE listing_uri = $1 AND deleted_at IS NULL",
    )
    .bind(listing_uri)
    .fetch_one(pool)
    .await
}

pub async fn find_comment(pool: &PgPool, id: Uuid) -> sqlx::Result<Option<CommentRow>> {
    sqlx::query_as(
        r#"SELECT id, listing_uri, user_id, author_did, author_handle, body, created_at
           FROM classified_comments
           WHERE id = $1 AND deleted_at IS NULL"#,
    )
    .bind(id)
    .fetch_optional(pool)
    .await
}

/// Soft-delete: the row stays for moderation history, the thread stops
/// showing it. Idempotent.
pub async fn delete_comment(pool: &PgPool, id: Uuid) -> sqlx::Result<bool> {
    let result = sqlx::query(
        "UPDATE classified_comments SET deleted_at = now() WHERE id = $1 AND deleted_at IS NULL",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(result.rows_affected() > 0)
}
