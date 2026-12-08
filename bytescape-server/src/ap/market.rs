//! Inbound marketplace listings (FEP-0837 `Proposal`, with a `flohmarkt:data`
//! compatibility fallback). Mapped into the shared classifieds read model with
//! `source = 'activitypub'` and the raw object kept in `source_record` for
//! provenance; the remote object URL is the row URI so updates/deletes are
//! idempotent.

use chrono::{DateTime, Duration, Utc};
use serde_json::{json, Value};
use sqlx::PgExecutor;

use crate::api::import_mastodon::html_to_text;

#[derive(Debug, Clone)]
pub struct ApListing {
    pub object_url: String,
    pub actor_url: String,
    pub author_handle: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub category: String,
    pub intent: String,
    pub price: Option<String>,
    pub currency: Option<String>,
    pub tags: Vec<String>,
    pub media_urls: Vec<String>,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
    pub location_text: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub source_record: String,
}

fn unwrap_object(v: &Value) -> &Value {
    if v.get("type").and_then(|t| t.as_str()) == Some("Create") {
        v.get("object").unwrap_or(v)
    } else {
        v
    }
}

fn string_of(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn first_string(obj: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| obj.get(*k).and_then(string_of))
}

fn flohmarkt_data(obj: &Value) -> Option<&Value> {
    obj.get("flohmarkt:data")
        .or_else(|| obj.get("flohmarkt").and_then(|f| f.get("data")))
        .filter(|v| v.is_object())
}

fn category_of(raw: Option<&str>, title: &str) -> &'static str {
    let hay = format!("{} {}", raw.unwrap_or(""), title).to_ascii_lowercase();
    if hay.contains("job") || hay.contains("hiring") || hay.contains("employment") {
        "jobs"
    } else if hay.contains("gig") || hay.contains("band") || hay.contains("musician") {
        "gigs"
    } else if hay.contains("housing") || hay.contains("rent") || hay.contains("room")
        || hay.contains("flat") || hay.contains("apartment")
    {
        "housing"
    } else if hay.contains("free") || hay.contains("giveaway") || hay.contains("gift") {
        "free"
    } else if hay.contains("service") || hay.contains("repair") || hay.contains("lesson") {
        "services"
    } else if hay.contains("event") || hay.contains("community") || hay.contains("meet") {
        "community"
    } else if hay.contains("wanted") || hay.contains("looking for") || hay.contains("iso") {
        "iso"
    } else {
        "for-sale"
    }
}

fn parse_expiry(v: Option<&Value>, now: DateTime<Utc>) -> DateTime<Utc> {
    v.and_then(string_of)
        .and_then(|s| DateTime::parse_from_rfc3339(&s).ok())
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or(now + Duration::days(90))
}

/// Return a listing only when the object really is a marketplace item:
/// FEP-0837 `Proposal`, a `flohmarkt:data` blob, or a `Want`-typed object.
pub fn parse_market_listing(v: &Value) -> Option<ApListing> {
    let obj = unwrap_object(v);
    let kind = obj.get("type").and_then(|t| t.as_str()).unwrap_or("");
    let data = flohmarkt_data(obj);
    let is_proposal = kind.eq_ignore_ascii_case("Proposal");
    let is_want = kind.eq_ignore_ascii_case("Want")
        || data
            .and_then(|d| d.get("type"))
            .and_then(|t| t.as_str())
            .map(|t| t.eq_ignore_ascii_case("want") || t.eq_ignore_ascii_case("request"))
            .unwrap_or(false);
    if !is_proposal && !is_want && data.is_none() {
        return None;
    }

    let object_url = obj
        .get("id")
        .and_then(|v| v.as_str())
        .or_else(|| obj.get("url").and_then(|v| v.as_str()))?
        .to_string();
    if !object_url.starts_with("http") {
        return None;
    }
    let actor_url = obj
        .get("attributedTo")
        .and_then(|v| match v {
            Value::String(s) => Some(s.clone()),
            Value::Object(_) => v.get("id").and_then(|i| i.as_str()).map(str::to_string),
            _ => None,
        })
        .or_else(|| v.get("actor").and_then(|a| a.as_str()).map(str::to_string))?;

    let raw_title = first_string(obj, &["name", "title"])
        .or_else(|| data.and_then(|d| first_string(d, &["title", "name"])))
        .unwrap_or_default();
    let title = html_to_text(&raw_title).trim().to_string();
    if title.is_empty() {
        return None;
    }
    let description = data
        .and_then(|d| first_string(d, &["description", "content"]))
        .or_else(|| first_string(obj, &["content", "summary"]))
        .map(|s| html_to_text(&s).trim().to_string())
        .filter(|s| !s.is_empty());

    let price = data
        .and_then(|d| d.get("price"))
        .or_else(|| obj.get("price"))
        .and_then(|p| match p {
            Value::Object(_) => p.get("amount").and_then(string_of),
            other => string_of(other),
        });
    let currency = data
        .and_then(|d| d.get("currency"))
        .or_else(|| obj.get("currency"))
        .or_else(|| obj.get("price").and_then(|p| p.get("currency")))
        .and_then(string_of)
        .filter(|c| c.len() <= 8);
    let raw_category = data
        .and_then(|d| first_string(d, &["category", "type"]))
        .or_else(|| first_string(obj, &["category"]));
    let category = category_of(raw_category.as_deref(), &title);
    let intent = if is_want { "request" } else { "offer" };

    let mut tags: Vec<String> = Vec::new();
    if let Some(arr) = obj.get("tag").and_then(|t| t.as_array()) {
        for tag in arr {
            if tag.get("type").and_then(|t| t.as_str()) == Some("Hashtag") {
                if let Some(name) = tag.get("name").and_then(|n| n.as_str()) {
                    let name = name.trim_start_matches('#').to_ascii_lowercase();
                    if !name.is_empty() && !tags.contains(&name) {
                        tags.push(name);
                    }
                }
            }
        }
    }
    if let Some(arr) = data.and_then(|d| d.get("tags")).and_then(|t| t.as_array()) {
        for tag in arr {
            if let Some(name) = string_of(tag) {
                let name = name.trim_start_matches('#').to_ascii_lowercase();
                if !name.is_empty() && !tags.contains(&name) {
                    tags.push(name);
                }
            }
        }
    }
    tags.truncate(10);

    let media_urls: Vec<String> = obj
        .get("attachment")
        .and_then(|a| a.as_array())
        .map(|attachments| {
            attachments
                .iter()
                .filter(|a| {
                    a.get("mediaType")
                        .and_then(|m| m.as_str())
                        .map(|m| m.starts_with("image/"))
                        .unwrap_or(false)
                })
                .filter_map(|a| a.get("url").and_then(|u| u.as_str()).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    let (mut lat, mut lng, mut location_text) = (None, None, None);
    if let Some(loc) = obj.get("location").filter(|l| l.is_object()) {
        location_text = first_string(loc, &["name", "streetAddress", "address"]);
        lat = loc.get("latitude").and_then(string_of).and_then(|v| v.parse().ok());
        lng = loc.get("longitude").and_then(string_of).and_then(|v| v.parse().ok());
    }
    if location_text.is_none() {
        location_text = data
            .and_then(|d| first_string(d, &["location", "place"]))
            .filter(|s| !s.is_empty());
    }

    let now = Utc::now();
    let expires_at = parse_expiry(
        obj.get("endTime")
            .or_else(|| obj.get("validUntil"))
            .or_else(|| data.and_then(|d| d.get("expires"))),
        now,
    );

    Some(ApListing {
        object_url,
        actor_url,
        author_handle: None,
        title,
        description,
        category: category.to_string(),
        intent: intent.to_string(),
        price,
        currency,
        tags,
        media_urls,
        lat,
        lng,
        location_text,
        expires_at,
        source_record: serde_json::to_string(obj).unwrap_or_else(|_| "{}".to_string()),
    })
}

pub async fn ingest_listing<'e, E>(pool: E, listing: &ApListing) -> Result<(), sqlx::Error>
where
    E: PgExecutor<'e>,
{
    let topics = crate::api::classifieds::derive_topics(
        &listing.title,
        listing.description.as_deref(),
        &listing.category,
        &listing.tags,
    );
    sqlx::query(
        r#"INSERT INTO classified_listings
             (uri, cid, author_did, category, intent, title, description, price_text,
              currency, status, source, source_record, lat, lng, location_text, tags,
              topics, has_images, image_urls, record_created_at, expires_at, indexed_at)
           VALUES ($1,'',$2,$3,$4,$5,$6,$7,$8,'active','activitypub',$9,$10,$11,$12,$13,$14,$15,$16,now(),$17,now())
           ON CONFLICT (uri) DO UPDATE SET
             author_did = EXCLUDED.author_did,
             category = EXCLUDED.category, intent = EXCLUDED.intent,
             title = EXCLUDED.title, description = EXCLUDED.description,
             price_text = EXCLUDED.price_text, currency = EXCLUDED.currency,
             status = EXCLUDED.status, source = EXCLUDED.source,
             source_record = EXCLUDED.source_record, lat = EXCLUDED.lat,
             lng = EXCLUDED.lng, location_text = EXCLUDED.location_text,
             tags = EXCLUDED.tags, topics = EXCLUDED.topics,
             has_images = EXCLUDED.has_images,
             image_urls = EXCLUDED.image_urls,
             expires_at = EXCLUDED.expires_at, indexed_at = now()"#,
    )
    .bind(&listing.object_url)
    .bind(&listing.actor_url)
    .bind(&listing.category)
    .bind(&listing.intent)
    .bind(&listing.title)
    .bind(listing.description.as_deref())
    .bind(listing.price.as_deref())
    .bind(listing.currency.as_deref())
    .bind(&listing.source_record)
    .bind(listing.lat)
    .bind(listing.lng)
    .bind(listing.location_text.as_deref())
    .bind(&listing.tags)
    .bind(&topics)
    .bind(!listing.media_urls.is_empty())
    .bind(&listing.media_urls)
    .bind(listing.expires_at)
    .execute(pool)
    .await?;
    Ok(())
}

/// Delete by object URL; only AP-sourced rows are touched so an AT record
/// with a colliding URI can never be removed from here.
pub async fn ingest_delete<'e, E>(pool: E, object_url: &str) -> Result<u64, sqlx::Error>
where
    E: PgExecutor<'e>,
{
    let result = sqlx::query(
        "DELETE FROM classified_listings WHERE uri = $1 AND source = 'activitypub'",
    )
    .bind(object_url)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proposal() -> Value {
        json!({
            "type": "Create",
            "actor": "https://floh.example/users/ana",
            "object": {
                "type": "Proposal",
                "id": "https://floh.example/proposals/1",
                "attributedTo": "https://floh.example/users/ana",
                "name": "Walnut desk",
                "content": "<p>Solid walnut, 140cm</p>",
                "price": { "amount": "120", "currency": "EUR" },
                "endTime": "2027-02-10T10:00:00Z",
                "category": "furniture",
                "tag": [{ "type": "Hashtag", "name": "#wood" }],
                "attachment": [{ "type": "Document", "mediaType": "image/jpeg", "url": "https://floh.example/media/1.jpg" }],
                "location": { "type": "Place", "name": "Berlin", "latitude": 52.5, "longitude": 13.4 }
            }
        })
    }

    #[test]
    fn parses_proposal_fields() {
        let l = parse_market_listing(&proposal()).expect("proposal");
        assert_eq!(l.title, "Walnut desk");
        assert_eq!(l.description.as_deref(), Some("Solid walnut, 140cm"));
        assert_eq!(l.price.as_deref(), Some("120"));
        assert_eq!(l.currency.as_deref(), Some("EUR"));
        assert_eq!(l.category, "for-sale");
        assert_eq!(l.intent, "offer");
        assert_eq!(l.tags, vec!["wood"]);
        assert!(l.media_urls.len() == 1);
        assert_eq!(l.lat, Some(52.5));
        assert_eq!(l.location_text.as_deref(), Some("Berlin"));
    }

    #[test]
    fn parses_flohmarkt_want_fallback() {
        let v = json!({
            "type": "Note",
            "id": "https://floh.example/notes/2",
            "attributedTo": "https://floh.example/users/bo",
            "name": "Looking for a mixer",
            "flohmarkt:data": { "type": "want", "category": "audio", "price": "50", "currency": "EUR" }
        });
        let l = parse_market_listing(&v).expect("flohmarkt want");
        assert_eq!(l.intent, "request");
        assert_eq!(l.price.as_deref(), Some("50"));
    }

    #[tokio::test]
    async fn ingest_is_idempotent_and_delete_is_ap_scoped() {
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping AP market DB test");
            return;
        };
        let pool = sqlx::PgPool::connect(&config.database_url)
            .await
            .expect("connect DATABASE_URL");
        let suffix = uuid::Uuid::new_v4().simple().to_string();
        let mut value = proposal();
        value["object"]["id"] = json!(format!("https://floh.example/proposals/{suffix}"));
        let listing = parse_market_listing(&value).expect("proposal");
        let uri = listing.object_url.clone();

        ingest_listing(&pool, &listing).await.expect("first ingest");
        ingest_listing(&pool, &listing).await.expect("second ingest");
        let count: i64 =
            sqlx::query_scalar("SELECT count(*) FROM classified_listings WHERE uri = $1")
                .bind(&uri)
                .fetch_one(&pool)
                .await
                .expect("count");
        assert_eq!(count, 1, "duplicate deliveries produce one row");
        let source: String =
            sqlx::query_scalar("SELECT source FROM classified_listings WHERE uri = $1")
                .bind(&uri)
                .fetch_one(&pool)
                .await
                .expect("source");
        assert_eq!(source, "activitypub");

        // Scope tabs: federated rows are the Feeds scope; an anonymous
        // Following scope can never claim rows.
        let feeds = crate::db::classifieds::search(
            &pool,
            &crate::db::classifieds::ListingFilter {
                scope: Some("feeds".into()),
                limit: 100,
                ..Default::default()
            },
        )
        .await
        .expect("feeds scope");
        assert!(feeds.iter().any(|r| r.uri == uri), "AP row appears under Feeds");
        let anon_following = crate::db::classifieds::search(
            &pool,
            &crate::db::classifieds::ListingFilter {
                scope: Some("following".into()),
                limit: 100,
                ..Default::default()
            },
        )
        .await
        .expect("following scope");
        assert!(
            !anon_following.iter().any(|r| r.uri == uri),
            "anonymous Following scope yields nothing"
        );

        // Stale AP rows (no successful refresh for 90 days) leave browse while
        // the row itself stays until an explicit delete.
        sqlx::query("UPDATE classified_listings SET indexed_at = now() - INTERVAL '91 days' WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("age row");
        let visible = crate::db::classifieds::search(
            &pool,
            &crate::db::classifieds::ListingFilter {
                limit: 100,
                ..Default::default()
            },
        )
        .await
        .expect("browse");
        assert!(
            !visible.iter().any(|r| r.uri == uri),
            "a 91-day-stale AP row must not appear in browse"
        );

        assert_eq!(ingest_delete(&pool, &uri).await.expect("delete"), 1);
        let left: i64 =
            sqlx::query_scalar("SELECT count(*) FROM classified_listings WHERE uri = $1")
                .bind(&uri)
                .fetch_one(&pool)
                .await
                .expect("count after delete");
        assert_eq!(left, 0);
    }

    #[test]
    fn ignores_plain_notes() {
        let v = json!({ "type": "Note", "id": "https://m.example/1", "content": "hi" });
        assert!(parse_market_listing(&v).is_none());
    }
}
