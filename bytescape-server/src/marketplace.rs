//! AT Protocol marketplace records to classifieds read model.

use serde_json::{json, Value};
use sqlx::PgPool;

use crate::api::classifieds::{self, IndexedListing};
use crate::db::classifieds::{self as db_classifieds, NewListing};
use crate::error::AppError;

pub const NSIDS: &[&str] = &[
    "app.openmkt.marketplace.listing",
    "community.gifthood.listing",
    "community.buynothing.listing",
    "us.off-the-clock.listing",
    "camera.swap.listing",
    "org.swappulse.tradeListing",
];

pub fn is_marketplace_path(path: &str) -> bool {
    path.split('/')
        .next()
        .is_some_and(|collection| NSIDS.contains(&collection))
}

pub fn parse_at_listing(
    uri: &str,
    cid: &str,
    author_did: &str,
    collection: &str,
    record: &Value,
) -> Option<IndexedListing> {
    let mut description = first_string(
        record,
        &["description", "notes", "body", "summary", "details", "content"],
    )
    .map(|s| clean_text(&s))
    .filter(|s| !s.is_empty());
    let intent = listing_intent(record, collection);
    let price_text = price_string(record);
    let free_market = matches!(
        collection,
        "community.gifthood.listing" | "community.buynothing.listing"
    );
    let price_is_free = free_market
        || price_text
            .as_deref()
            .is_some_and(|p| p.eq_ignore_ascii_case("free") || p.trim() == "0");

    let mut title = first_string(record, &["title", "name", "headline", "itemName"])
        .map(|s| clean_text(&s))
        .filter(|s| !s.is_empty());
    if title.is_none() && collection == "org.swappulse.tradeListing" {
        let names = string_array(record.get("offerCardNames"));
        if !names.is_empty() {
            title = Some(clean_text(&names.join(" / ")));
        }
    }
    if title.is_none() {
        title = description
            .as_ref()
            .map(|d| d.chars().take(120).collect::<String>());
    }
    let title = title?;
    if title.chars().count() > 200 {
        return None;
    }

    let raw_category = first_string(
        record,
        &["category", "subcategory", "listingType", "kind"],
    )
    .unwrap_or_default();
    let category = classify_category(collection, &raw_category, price_is_free, &intent);
    let status = listing_status(record);
    let tags = collect_tags(record, &raw_category);
    let labels = collect_labels(record);
    let nsfw = labels.iter().any(|label| {
        crate::api::feed::filter::NSFW_LABELS.contains(&label.as_str())
    });
    let (image_urls, image_cids) = collect_images(record);
    let (location_text, lat, lng) = collect_location(record);
    let record_created_at = first_string(record, &["createdAt", "publishedAt", "created"])
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
        .map(|d| d.with_timezone(&chrono::Utc))
        .unwrap_or_else(chrono::Utc::now);
    // AT marketplace records are authoritative until deleted or marked
    // sold/withdrawn. A short synthetic expiry would hide every older record
    // on the network; the firehose delete is the removal signal.
    let expires_at = first_string(record, &["expiresAt", "expires"])
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
        .map(|d| d.with_timezone(&chrono::Utc))
        .unwrap_or_else(|| chrono::Utc::now() + chrono::Duration::days(3650));

    Some(IndexedListing {
        uri: uri.to_string(),
        cid: cid.to_string(),
        author_did: author_did.to_string(),
        category,
        intent,
        title,
        description: description.take(),
        price_text: if free_market && price_text.is_none() {
            Some("Free".to_string())
        } else {
            price_text
        },
        currency: first_string(record, &["currency", "preferredCurrency"])
            .map(|c| clean_text(&c))
            .filter(|c| !c.is_empty() && c.chars().count() <= 8),
        status,
        tags,
        labels,
        nsfw,
        has_images: !image_urls.is_empty() || !image_cids.is_empty(),
        image_urls,
        image_cids,
        lat,
        lng,
        location_text,
        record_created_at,
        expires_at,
    })
}

fn listing_intent(record: &Value, collection: &str) -> String {
    let raw = first_string(record, &["intent", "listingType", "exchangeType"])
        .unwrap_or_default()
        .to_ascii_lowercase();
    if raw == "request"
        || raw.contains("want")
        || raw.contains("seek")
        || raw.contains("iso")
        || (collection == "community.buynothing.listing"
            && record.get("request").and_then(Value::as_bool) == Some(true))
    {
        "request".to_string()
    } else {
        "offer".to_string()
    }
}

fn listing_status(record: &Value) -> String {
    if record.get("paused").and_then(Value::as_bool) == Some(true) {
        return "withdrawn".to_string();
    }
    let raw = first_string(record, &["status", "state", "availability"])
        .unwrap_or_default()
        .to_ascii_lowercase();
    match raw.as_str() {
        "sold" | "completed" | "gone" | "claimed" | "exchanged" => "sold",
        "withdrawn" | "cancelled" | "canceled" | "paused" | "hidden" | "deleted" => "withdrawn",
        "expired" => "expired",
        _ => "active",
    }
    .to_string()
}

fn classify_category(collection: &str, raw: &str, free: bool, intent: &str) -> String {
    let category = raw.trim().to_ascii_lowercase();
    if matches!(
        category.as_str(),
        "for-sale" | "free" | "housing" | "jobs" | "gigs" | "services" | "community"
            | "musicians" | "iso"
    ) {
        return category;
    }
    if matches!(collection, "community.gifthood.listing" | "community.buynothing.listing") || free {
        return "free".to_string();
    }
    if intent == "request" && !category.contains("sale") {
        return "iso".to_string();
    }
    if category.contains("housing")
        || category.contains("rent")
        || category.contains("apartment")
        || category.contains("room")
        || category.contains("sublet")
    {
        return "housing".to_string();
    }
    if category.contains("job") || category.contains("career") {
        return "jobs".to_string();
    }
    if category.contains("gig") || category.contains("freelance") {
        return "gigs".to_string();
    }
    if category.contains("service") || category.contains("repair") {
        return "services".to_string();
    }
    if category.contains("music") || category.contains("instrument") {
        return "musicians".to_string();
    }
    if category.contains("community") || category.contains("event") {
        return "community".to_string();
    }
    "for-sale".to_string()
}

fn collect_tags(record: &Value, raw_category: &str) -> Vec<String> {
    let mut tags = Vec::new();
    for key in ["tags", "keywords", "hashtags"] {
        for tag in string_array(record.get(key)) {
            push_tag(&mut tags, &tag);
        }
    }
    for key in ["category", "subcategory", "condition"] {
        if let Some(value) = first_string(record, &[key]) {
            push_tag(&mut tags, &value);
        }
    }
    if !raw_category.trim().eq_ignore_ascii_case("other") {
        push_tag(&mut tags, raw_category);
    }
    tags.truncate(10);
    tags
}

fn push_tag(tags: &mut Vec<String>, value: &str) {
    let tag = clean_text(value).trim_start_matches('#').to_ascii_lowercase();
    if !tag.is_empty() && tag.chars().count() <= 64 && !tags.iter().any(|t| t == &tag) {
        tags.push(tag);
    }
}

fn collect_labels(record: &Value) -> Vec<String> {
    let mut labels = Vec::new();
    if let Some(values) = record
        .get("labels")
        .and_then(|labels| labels.get("values"))
        .and_then(Value::as_array)
    {
        for value in values {
            if let Some(label) = value.get("val").and_then(Value::as_str) {
                let label = label.to_ascii_lowercase();
                if crate::api::feed::filter::NSFW_LABELS.contains(&label.as_str())
                    && !labels.contains(&label)
                {
                    labels.push(label);
                }
            }
        }
    }
    labels
}

fn collect_images(record: &Value) -> (Vec<String>, Vec<String>) {
    let mut urls = Vec::new();
    let mut cids = Vec::new();
    for key in ["images", "photos", "media"] {
        if let Some(items) = record.get(key).and_then(Value::as_array) {
            for item in items {
                if let Some(url) = item.as_str() {
                    push_image_url(&mut urls, url);
                } else if let Some(url) = item.get("url").and_then(Value::as_str) {
                    push_image_url(&mut urls, url);
                } else {
                    let cid = item
                        .get("ref")
                        .and_then(|r| r.get("$link"))
                        .and_then(Value::as_str)
                        .or_else(|| item.get("cid").and_then(Value::as_str));
                    if let Some(cid) = cid {
                        if !cids.iter().any(|c| c == cid) {
                            cids.push(cid.to_string());
                        }
                    }
                }
            }
        }
    }
    for key in ["imageUrls", "offerCardImages"] {
        for url in string_array(record.get(key)) {
            push_image_url(&mut urls, &url);
        }
    }
    urls.truncate(8);
    cids.truncate(8);
    (urls, cids)
}

fn push_image_url(urls: &mut Vec<String>, url: &str) {
    let url = clean_text(url);
    if (url.starts_with("https://") || url.starts_with("http://"))
        && !urls.iter().any(|u| u == &url)
    {
        urls.push(url);
    }
}

fn collect_location(record: &Value) -> (Option<String>, Option<f64>, Option<f64>) {
    let mut text = first_string(record, &["locationName", "locationText"])
        .map(|s| clean_text(&s))
        .filter(|s| !s.is_empty());
    let mut lat = None;
    let mut lng = None;
    if let Some(location) = record.get("location") {
        if let Some(value) = location.as_str() {
            if text.is_none() {
                text = Some(clean_text(value));
            }
        } else if location.is_object() {
            if location.get("isOnlineStore").and_then(Value::as_bool) == Some(true) {
                text = Some("Online".to_string());
            } else if text.is_none() {
                text = ["name", "locality", "region", "state", "county", "country"]
                    .iter()
                    .find_map(|key| first_string(location, &[key]))
                    .map(|s| clean_text(&s))
                    .filter(|s| !s.is_empty());
            }
            lat = numeric_field(location, "latitude");
            lng = numeric_field(location, "longitude");
        }
    }
    lat = lat.or_else(|| numeric_field(record, "lat"));
    lng = lng.or_else(|| numeric_field(record, "lng"));
    (
        text,
        lat.filter(|v| v.is_finite() && v.abs() <= 90.0),
        lng.filter(|v| v.is_finite() && v.abs() <= 180.0),
    )
}

fn numeric_field(value: &Value, key: &str) -> Option<f64> {
    value
        .get(key)
        .and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse::<f64>().ok()))
}

fn first_string(record: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        record.get(*key).and_then(|value| match value {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
    })
}

fn string_array(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn price_string(record: &Value) -> Option<String> {
    for key in ["price", "priceAmount", "amount"] {
        let Some(value) = record.get(key) else {
            continue;
        };
        let text = match value {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            Value::Object(_) => value
                .get("amount")
                .or_else(|| value.get("value"))
                .and_then(|v| match v {
                    Value::String(s) => Some(s.clone()),
                    Value::Number(n) => Some(n.to_string()),
                    _ => None,
                }),
            _ => None,
        };
        if let Some(text) = text.map(|s| clean_text(&s)).filter(|s| !s.is_empty()) {
            return Some(text.chars().take(50).collect());
        }
    }
    None
}

fn clean_text(value: &str) -> String {
    value.replace('\0', "").trim().to_string()
}

pub async fn index_at_record(
    pool: &PgPool,
    uri: &str,
    cid: &str,
    author_did: &str,
    collection: &str,
    record: &Value,
) -> Result<bool, AppError> {
    let Some(listing) = parse_at_listing(uri, cid, author_did, collection, record) else {
        return Ok(false);
    };
    let topics = classifieds::derive_topics(
        &listing.title,
        listing.description.as_deref(),
        &listing.category,
        &listing.tags,
    );
    let author_handle: Option<String> = sqlx::query_scalar(
        "SELECT handle FROM appview_did_handle WHERE did = $1 AND handle IS NOT NULL",
    )
    .bind(author_did)
    .fetch_optional(pool)
    .await?
    .flatten();
    db_classifieds::insert_listing(
        pool,
        &NewListing {
            uri: &listing.uri,
            cid: &listing.cid,
            author_did: &listing.author_did,
            author_handle: author_handle.as_deref(),
            category: &listing.category,
            intent: &listing.intent,
            title: &listing.title,
            description: listing.description.as_deref(),
            price_text: listing.price_text.as_deref(),
            currency: listing.currency.as_deref(),
            status: &listing.status,
            source: "atproto",
            tags: &listing.tags,
            topics: &topics,
            labels: &listing.labels,
            nsfw: listing.nsfw,
            has_images: listing.has_images,
            image_urls: &listing.image_urls,
            image_cids: &listing.image_cids,
            lat: listing.lat,
            lng: listing.lng,
            location_text: listing.location_text.as_deref(),
            record_created_at: listing.record_created_at,
            expires_at: listing.expires_at,
        },
    )
    .await?;
    Ok(true)
}

pub async fn delete_at_record(pool: &PgPool, uri: &str) -> Result<u64, AppError> {
    let result = sqlx::query(
        "DELETE FROM classified_listings WHERE uri = $1 AND source = 'atproto'",
    )
    .bind(uri)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

/// DAG-CBOR record conversion that preserves CID links as `{ "$link": ... }`.
/// `calendar::cbor_to_json` deliberately flattens bytes for events; marketplace
/// blobs need the CID intact so the image proxy can fetch them.
pub fn cbor_to_json(value: &serde_cbor::Value) -> Value {
    use serde_cbor::Value as C;
    match value {
        C::Null => Value::Null,
        C::Bool(value) => Value::Bool(*value),
        C::Integer(value) => i64::try_from(*value)
            .map(Value::from)
            .unwrap_or_else(|_| Value::String(value.to_string())),
        C::Float(value) => serde_json::Number::from_f64(*value)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        C::Text(value) => Value::String(value.clone()),
        C::Bytes(bytes) => Value::String(hex::encode(bytes)),
        C::Array(items) => Value::Array(items.iter().map(cbor_to_json).collect()),
        C::Map(entries) => Value::Object(
            entries
                .iter()
                .filter_map(|(key, value)| match key {
                    C::Text(key) => Some((key.clone(), cbor_to_json(value))),
                    _ => None,
                })
                .collect(),
        ),
        C::Tag(42, inner) => match inner.as_ref() {
            C::Bytes(bytes) => json!({
                "$link": crate::oauth::bluesky::cid_from_bytes(bytes)
                    .unwrap_or_else(|| hex::encode(bytes))
            }),
            other => cbor_to_json(other),
        },
        C::Tag(_, inner) => cbor_to_json(inner),
        _ => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openmkt_record_maps_to_listing() {
        let record = json!({
            "$type": "app.openmkt.marketplace.listing",
            "title": "Bat Earrings",
            "description": "Handmade polymer clay earrings.",
            "price": "3.00",
            "currency": "USD",
            "category": "other",
            "createdAt": "2026-06-06T08:10:54.765Z",
            "images": [
                {"$type": "blob", "ref": {"$link": "bafkreifjbuxu3vh5hwdowlp74pqndfbi5rxjpye65ecuukzzyg2fmb4pfy"}, "mimeType": "image/webp"}
            ],
            "location": {"locality": "Online Store", "isOnlineStore": true}
        });
        let listing = parse_at_listing(
            "at://did:plc:x/app.openmkt.marketplace.listing/1",
            "bafy",
            "did:plc:x",
            "app.openmkt.marketplace.listing",
            &record,
        )
        .expect("openmkt listing");
        assert_eq!(listing.title, "Bat Earrings");
        assert_eq!(listing.category, "for-sale");
        assert_eq!(listing.intent, "offer");
        assert_eq!(listing.price_text.as_deref(), Some("3.00"));
        assert_eq!(listing.image_cids.len(), 1);
        assert_eq!(listing.location_text.as_deref(), Some("Online"));
    }

    #[test]
    fn gifthood_gift_is_free_and_request_intent() {
        let record = json!({
            "$type": "community.gifthood.listing",
            "title": "Desk lamp",
            "description": "Working lamp, free to a good home.",
            "category": "electronics",
            "intent": "request",
            "status": "gone",
            "createdAt": "2026-11-01T00:00:00Z"
        });
        let listing = parse_at_listing(
            "at://did:plc:y/community.gifthood.listing/1",
            "bafy",
            "did:plc:y",
            "community.gifthood.listing",
            &record,
        )
        .expect("gifthood listing");
        assert_eq!(listing.category, "free");
        assert_eq!(listing.intent, "request");
        assert_eq!(listing.status, "sold");
        assert_eq!(listing.price_text.as_deref(), Some("Free"));
    }

    #[test]
    fn swappulse_uses_card_name_as_title() {
        let record = json!({
            "$type": "org.swappulse.tradeListing",
            "offerCardNames": ["Pikachu", "Eevee"],
            "wantedCardNames": ["Charizard"],
            "notes": "Both near mint.",
            "offerCardImages": ["https://example.com/card.webp"],
            "status": "completed",
            "createdAt": "2026-11-01T00:00:00Z"
        });
        let listing = parse_at_listing(
            "at://did:plc:z/org.swappulse.tradeListing/1",
            "bafy",
            "did:plc:z",
            "org.swappulse.tradeListing",
            &record,
        )
        .expect("swappulse listing");
        assert_eq!(listing.title, "Pikachu / Eevee");
        assert_eq!(listing.status, "sold");
        assert_eq!(listing.image_urls, vec!["https://example.com/card.webp"]);
    }

    #[test]
    fn interest_topics_ignore_marketplace_prose() {
        let topics = classifieds::derive_topics(
            "Hummingbirds Necklace",
            Some("metal chain, handmade"),
            "for-sale",
            &[],
        );
        assert!(!topics.contains(&"metal".to_string()), "topics={topics:?}");
        assert!(!topics.contains(&"pottery".to_string()), "topics={topics:?}");
    }

    #[test]
    fn interest_topics_use_author_tags() {
        let topics = classifieds::derive_topics(
            "Gaming headset",
            None,
            "for-sale",
            &["hardware".into(), "pc".into()],
        );
        assert!(topics.contains(&"hardware".to_string()), "topics={topics:?}");
    }
}



