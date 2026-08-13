//! Custom-lexicon indexer for the AppView firehose consumer (BYTES-49).
//!
//! The generic consumer writes every firehose op into `pds_indexed_records`.
//! On top of that, this module maintains the denormalized lexicon tables
//! that power the vault/events/marketplace/groups queries (AD-02):
//!
//! | Collection                                | Table            | Screen    |
//! |-------------------------------------------|------------------|-----------|
//! | `com.bytescape.archive.post`              | `archive_posts`  | Vault     |
//! | `community.lexicon.calendar.event`        | `events`         | Events    |
//! | `community.lexicon.calendar.rsvp`         | `event_rsvps`    | Events    |
//! | `com.bytescape.exchange.listing`          | `exchange_listings` | Exchange |
//! | `space.bytescape.space`                   | `spaces`         | Groups    |
//! | `space.bytescape.member`                  | `space_members`  | Groups    |
//! | `space.bytescape.room`                    | `rooms`          | Groups    |
//! | `space.bytescape.message`                 | `room_messages`  | Groups    |
//!
//! Record field names follow the AT Protocol DAG-CBOR convention (camelCase,
//! `$type` + `createdAt`); the write path also stores JSON bytes so both
//! encodings are handled by the shared JSON representation.

use serde_json::Value;
use sqlx::PgConnection;

use crate::error::AppResult;

/// The collection → table mapping this indexer understands.
pub const INDEXED_COLLECTIONS: &[&str] = &[
    "com.bytescape.archive.post",
    "community.lexicon.calendar.event",
    "community.lexicon.calendar.rsvp",
    "com.bytescape.exchange.listing",
    "space.bytescape.space",
    "space.bytescape.member",
    "space.bytescape.room",
    "space.bytescape.message",
];

/// Returns true when the collection belongs to the custom-lexicon families
/// the AppView denormalizes (BYTES-49 scope).
pub fn is_lexicon_collection(collection: &str) -> bool {
    collection.starts_with("com.bytescape.archive.")
        || collection.starts_with("community.lexicon.calendar.")
        || collection.starts_with("com.bytescape.exchange.")
        || collection.starts_with("space.bytescape.")
}

/// Upsert a create/update op into the denormalized lexicon table for
/// `collection`. Unknown or malformed records are skipped with a warning —
/// the generic `pds_indexed_records` row is unaffected.
pub async fn index_record(
    tx: &mut PgConnection,
    did: &str,
    collection: &str,
    rkey: &str,
    cid: &str,
    value: &Value,
) -> AppResult<()> {
    match collection {
        "com.bytescape.archive.post" => index_archive_post(tx, did, collection, rkey, cid, value).await,
        "community.lexicon.calendar.event" => index_event(tx, did, collection, rkey, cid, value).await,
        "community.lexicon.calendar.rsvp" => index_event_rsvp(tx, did, collection, rkey, cid, value).await,
        "com.bytescape.exchange.listing" => index_exchange_listing(tx, did, collection, rkey, cid, value).await,
        "space.bytescape.space" => index_space(tx, did, collection, rkey, cid, value).await,
        "space.bytescape.member" => index_space_member(tx, did, collection, rkey, cid, value).await,
        "space.bytescape.room" => index_room(tx, did, collection, rkey, cid, value).await,
        "space.bytescape.message" => index_room_message(tx, did, collection, rkey, cid, value).await,
        other => {
            tracing::warn!(
                collection = other,
                "lexicon indexer: no denormalized table for collection"
            );
            Ok(())
        }
    }
}

/// Delete a record from the denormalized lexicon table for `collection`.
/// Ops for collections outside the custom-lexicon scope are no-ops.
pub async fn delete_record(
    tx: &mut PgConnection,
    did: &str,
    collection: &str,
    rkey: &str,
) -> AppResult<()> {
    let uri = format!("at://{did}/{collection}/{rkey}");
    match collection {
        "com.bytescape.archive.post" => {
            sqlx::query("DELETE FROM archive_posts WHERE uri = $1")
                .bind(&uri).execute(&mut *tx).await?;
        }
        "community.lexicon.calendar.event" => {
            sqlx::query("DELETE FROM events WHERE uri = $1")
                .bind(&uri).execute(&mut *tx).await?;
        }
        "community.lexicon.calendar.rsvp" => {
            sqlx::query("DELETE FROM event_rsvps WHERE uri = $1")
                .bind(&uri).execute(&mut *tx).await?;
        }
        "com.bytescape.exchange.listing" => {
            sqlx::query("DELETE FROM exchange_listings WHERE uri = $1")
                .bind(&uri).execute(&mut *tx).await?;
        }
        "space.bytescape.space" => {
            sqlx::query("DELETE FROM spaces WHERE uri = $1")
                .bind(&uri).execute(&mut *tx).await?;
        }
        "space.bytescape.member" => {
            sqlx::query("DELETE FROM space_members WHERE uri = $1")
                .bind(&uri).execute(&mut *tx).await?;
        }
        "space.bytescape.room" => {
            sqlx::query("DELETE FROM rooms WHERE uri = $1")
                .bind(&uri).execute(&mut *tx).await?;
        }
        "space.bytescape.message" => {
            sqlx::query("DELETE FROM room_messages WHERE uri = $1")
                .bind(&uri).execute(&mut *tx).await?;
        }
        other => {
            tracing::warn!(
                collection = other,
                "lexicon indexer: no denormalized table for collection delete"
            );
        }
    }
    Ok(())
}

// ── Field helpers ─────────────────────────────────────────────────────────

/// `createdAt` string or the caller's fallback (used when the record predates
/// timestamp fields).
fn created_at(value: &Value) -> Option<chrono::DateTime<chrono::Utc>> {
    value
        .get("createdAt")
        .and_then(Value::as_str)
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc))
}

/// `originalTs` (vault posts carry their original platform timestamp).
fn original_ts(value: &Value) -> Option<chrono::DateTime<chrono::Utc>> {
    value
        .get("originalTs")
        .and_then(Value::as_str)
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc))
}

/// Extract a string array field by trying each candidate key.
fn string_array(value: &Value, candidates: &[&str]) -> Option<Vec<String>> {
    for key in candidates {
        if let Some(arr) = value.get(key).and_then(Value::as_array) {
            let items: Vec<String> = arr
                .iter()
                .filter_map(|v| match v {
                    Value::String(s) => Some(s.clone()),
                    other => other.as_str().map(|s| s.to_string()),
                })
                .collect();
            if !items.is_empty() {
                return Some(items);
            }
        }
    }
    None
}

// ── Vault: com.bytescape.archive.post → archive_posts ─────────────────────

async fn index_archive_post(
    tx: &mut PgConnection,
    did: &str,
    collection: &str,
    rkey: &str,
    cid: &str,
    value: &Value,
) -> AppResult<()> {
    let uri = format!("at://{did}/{collection}/{rkey}");
    let source_platform = value
        .get("sourcePlatform")
        .or_else(|| value.get("platform"))
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();
    let media_urls = string_array(value, &["media", "mediaUrls"]);
    let created = created_at(value).unwrap_or_else(chrono::Utc::now);
    let content_hash = value
        .get("contentHash")
        .and_then(Value::as_str)
        .map(|s| s.to_string());
    // Firehose-indexed rows may lack an explicit content type; derive a
    // heuristic from media presence so the vault type filter still works.
    let content_type = value
        .get("contentType")
        .and_then(Value::as_str)
        .map(|s| s.to_string())
        .or_else(|| {
            media_urls.as_ref().map(|m| {
                if m.is_empty() {
                    "text".to_string()
                } else {
                    "image".to_string()
                }
            })
        });

    sqlx::query(
        "INSERT INTO archive_posts (uri, cid, author_did, source_platform, content_text, content_html, media_urls, original_ts, original_url, import_batch_id, content_hash, content_type, created_at, indexed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, NOW())
         ON CONFLICT (uri) DO UPDATE SET cid = $2, content_text = $5, content_html = $6, media_urls = COALESCE($7, archive_posts.media_urls), content_hash = $11, content_type = COALESCE($12, archive_posts.content_type), indexed_at = NOW()",
    )
    .bind(&uri)
    .bind(cid)
    .bind(did)
    .bind(&source_platform)
    .bind(value.get("text").and_then(Value::as_str))
    .bind(value.get("html").and_then(Value::as_str))
    .bind(&media_urls)
    .bind(original_ts(value))
    .bind(value.get("originalUrl").and_then(Value::as_str))
    .bind(value.get("importBatchId").and_then(Value::as_str))
    .bind(content_hash)
    .bind(content_type)
    .bind(created)
    .execute(&mut *tx)
    .await?;
    Ok(())
}

// ── Events: community.lexicon.calendar.event → events ─────────────────────

/// The atmo.rsvp / Smoke Signal event record uses `name`, `startsAt`, `endsAt`
/// and a `locations` array; older records used `title`/`startTime`/`endTime`/
/// a single `location` object. We accept both, preferring the canonical shape.
async fn index_event(
    tx: &mut PgConnection,
    did: &str,
    collection: &str,
    rkey: &str,
    cid: &str,
    value: &Value,
) -> AppResult<()> {
    let uri = format!("at://{did}/{collection}/{rkey}");
    let now = chrono::Utc::now();

    let title = value
        .get("name")
        .and_then(Value::as_str)
        .or_else(|| value.get("title").and_then(Value::as_str));
    let Some(title) = title else {
        tracing::warn!(did, path = format!("{collection}/{rkey}"), "event record missing name/title, skipping");
        return Ok(());
    };
    let description = value.get("description").and_then(Value::as_str);
    let start_time = parse_time(value, &["startsAt", "startTime"]).unwrap_or(now);
    let end_time = parse_time(value, &["endsAt", "endTime"]);
    let location = extract_location(value);
    let image_url = extract_image_url(value);

    sqlx::query(
        "INSERT INTO events (uri, cid, author_did, title, description, start_time, end_time, location, image_url, created_at, indexed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW())
         ON CONFLICT (uri) DO UPDATE SET cid = $2, title = $4, description = COALESCE($5, events.description), start_time = $6, end_time = $7, location = COALESCE($8, events.location), image_url = COALESCE($9, events.image_url), indexed_at = NOW()",
    )
    .bind(&uri)
    .bind(cid)
    .bind(did)
    .bind(title)
    .bind(description)
    .bind(start_time)
    .bind(end_time)
    .bind(location)
    .bind(image_url)
    .bind(created_at(value).unwrap_or(now))
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Parse the first present timestamp field among `candidates`.
fn parse_time(value: &Value, candidates: &[&str]) -> Option<chrono::DateTime<chrono::Utc>> {
    for key in candidates {
        if let Some(dt) = value
            .get(key)
            .and_then(Value::as_str)
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        {
            return Some(dt.with_timezone(&chrono::Utc));
        }
    }
    None
}

/// Extract a `{ name, address, lat, lng }` location object from either the
/// canonical `locations[]` array or the older single `location` object.
fn extract_location(value: &Value) -> Option<Value> {
    if let Some(arr) = value.get("locations").and_then(Value::as_array) {
        for entry in arr {
            if let Some(loc) = location_object(entry) {
                return Some(loc);
            }
        }
    }
    value.get("location").and_then(location_object)
}

/// Map a single location entry (address/geo/fsq/hthree/uri union) to the
/// internal `{ name, address, lat, lng }` JSONB shape. Returns `None` when
/// nothing useful can be extracted.
fn location_object(value: &Value) -> Option<Value> {
    let obj = value.as_object()?;
    let name = obj.get("name").and_then(Value::as_str);
    let address = obj.get("address").and_then(Value::as_str);
    let (lat, lng) = match obj.get("geo").and_then(Value::as_object) {
        Some(geo) => (
            geo.get("lat").or_else(|| geo.get("latitude")).and_then(Value::as_f64),
            geo.get("lng")
                .or_else(|| geo.get("lon"))
                .or_else(|| geo.get("longitude"))
                .and_then(Value::as_f64),
        ),
        None => (
            obj.get("lat").and_then(Value::as_f64),
            obj.get("lng").or_else(|| obj.get("lon")).and_then(Value::as_f64),
        ),
    };

    if name.is_none() && address.is_none() && lat.is_none() {
        return None;
    }
    let mut out = serde_json::Map::new();
    if let Some(v) = name {
        out.insert("name".into(), Value::String(v.to_string()));
    }
    if let Some(v) = address {
        out.insert("address".into(), Value::String(v.to_string()));
    }
    if let Some(v) = lat {
        out.insert("lat".into(), Value::from(v));
    }
    if let Some(v) = lng {
        out.insert("lng".into(), Value::from(v));
    }
    Some(Value::Object(out))
}

/// Extract an image URL: the Bytescape extension field `image`, or a `uris[]`
/// entry that looks like an http(s) URL.
fn extract_image_url(value: &Value) -> Option<String> {
    if let Some(s) = value.get("image").and_then(Value::as_str) {
        return Some(s.to_string());
    }
    if let Some(arr) = value.get("uris").and_then(Value::as_array) {
        for entry in arr {
            if let Some(uri) = entry.get("uri").and_then(Value::as_str) {
                if uri.starts_with("http://") || uri.starts_with("https://") {
                    return Some(uri.to_string());
                }
            }
        }
    }
    None
}

// ── RSVPs: community.lexicon.calendar.rsvp → event_rsvps ──────────────────

async fn index_event_rsvp(
    tx: &mut PgConnection,
    did: &str,
    collection: &str,
    rkey: &str,
    cid: &str,
    value: &Value,
) -> AppResult<()> {
    // The lexicon uses `subject` (a com.atproto.repo.strongRef); accept the
    // older `event` wrapper shape too.
    let event_uri = value
        .get("subject")
        .and_then(|s| s.get("uri"))
        .and_then(Value::as_str)
        .or_else(|| value.get("event").and_then(|e| e.get("uri")).and_then(Value::as_str));
    let Some(event_uri) = event_uri else {
        tracing::warn!(did, path = format!("{collection}/{rkey}"), "rsvp record missing subject.uri, skipping");
        return Ok(());
    };
    let uri = format!("at://{did}/{collection}/{rkey}");
    let status = normalize_rsvp_status(value.get("status").and_then(Value::as_str).unwrap_or("going"));

    sqlx::query(
        "INSERT INTO event_rsvps (uri, cid, actor_did, event_uri, status, created_at, indexed_at)
         VALUES ($1, $2, $3, $4, $5, $6, NOW())
         ON CONFLICT (actor_did, event_uri) DO UPDATE SET status = $5, cid = $2, indexed_at = NOW()",
    )
    .bind(&uri)
    .bind(cid)
    .bind(did)
    .bind(event_uri)
    .bind(&status)
    .bind(created_at(value).unwrap_or_else(chrono::Utc::now))
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// The community.lexicon.calendar.rsvp lexicon uses `going | interested | notgoing`.
/// Normalize common aliases (`not_going`, `notGoing`) to the canonical values.
fn normalize_rsvp_status(raw: &str) -> String {
    match raw {
        "interested" => "interested".to_string(),
        "notgoing" | "not_going" | "notGoing" | "not-going" => "notgoing".to_string(),
        _ => "going".to_string(),
    }
}

// ── Marketplace: com.bytescape.exchange.listing → exchange_listings ───────

async fn index_exchange_listing(
    tx: &mut PgConnection,
    did: &str,
    collection: &str,
    rkey: &str,
    cid: &str,
    value: &Value,
) -> AppResult<()> {
    let uri = format!("at://{did}/{collection}/{rkey}");
    let image_urls = string_array(value, &["images", "imageUrls"]);
    let status = value
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("active")
        .to_string();
    let now = chrono::Utc::now();

    sqlx::query(
        "INSERT INTO exchange_listings (uri, cid, author_did, title, description, price, category, image_urls, status, created_at, indexed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NOW())
         ON CONFLICT (uri) DO UPDATE SET cid = $2, title = COALESCE($4, exchange_listings.title), description = COALESCE($5, exchange_listings.description), price = COALESCE($6, exchange_listings.price), category = COALESCE($7, exchange_listings.category), image_urls = COALESCE($8, exchange_listings.image_urls), status = $9, indexed_at = NOW()",
    )
    .bind(&uri)
    .bind(cid)
    .bind(did)
    .bind(value.get("title").and_then(Value::as_str))
    .bind(value.get("description").and_then(Value::as_str))
    .bind(value.get("price").and_then(Value::as_str))
    .bind(value.get("category").and_then(Value::as_str))
    .bind(&image_urls)
    .bind(&status)
    .bind(created_at(value).unwrap_or(now))
    .execute(&mut *tx)
    .await?;
    Ok(())
}

// ── Groups: space.bytescape.* → spaces/space_members/rooms/room_messages ──

async fn index_space(
    tx: &mut PgConnection,
    did: &str,
    collection: &str,
    rkey: &str,
    cid: &str,
    value: &Value,
) -> AppResult<()> {
    let uri = format!("at://{did}/{collection}/{rkey}");
    let name = value
        .get("name")
        .or_else(|| value.get("title"))
        .and_then(Value::as_str)
        .unwrap_or(rkey)
        .to_string();
    let member_count = value
        .get("memberCount")
        .and_then(Value::as_i64)
        .unwrap_or(0) as i32;
    let now = chrono::Utc::now();

    sqlx::query(
        "INSERT INTO spaces (uri, cid, author_did, name, description, handle, member_count, created_at, indexed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW())
         ON CONFLICT (uri) DO UPDATE SET cid = $2, name = COALESCE($4, spaces.name), description = COALESCE($5, spaces.description), handle = COALESCE($6, spaces.handle), member_count = $7, indexed_at = NOW()",
    )
    .bind(&uri)
    .bind(cid)
    .bind(did)
    .bind(&name)
    .bind(value.get("description").and_then(Value::as_str))
    .bind(value.get("handle").and_then(Value::as_str))
    .bind(member_count)
    .bind(created_at(value).unwrap_or(now))
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn index_space_member(
    tx: &mut PgConnection,
    did: &str,
    collection: &str,
    rkey: &str,
    _cid: &str,
    value: &Value,
) -> AppResult<()> {
    let space_uri = value
        .get("space")
        .and_then(|e| e.get("uri"))
        .and_then(Value::as_str);
    let Some(space_uri) = space_uri else {
        tracing::warn!(did, path = format!("{collection}/{rkey}"), "space member record missing space.uri, skipping");
        return Ok(());
    };
    let uri = format!("at://{did}/{collection}/{rkey}");
    let role = value
        .get("role")
        .and_then(Value::as_str)
        .unwrap_or("member")
        .to_string();

    sqlx::query(
        "INSERT INTO space_members (uri, space_uri, member_did, role, joined_at)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (space_uri, member_did) DO UPDATE SET role = $4",
    )
    .bind(&uri)
    .bind(space_uri)
    .bind(did)
    .bind(&role)
    .bind(created_at(value).unwrap_or_else(chrono::Utc::now))
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn index_room(
    tx: &mut PgConnection,
    did: &str,
    collection: &str,
    rkey: &str,
    cid: &str,
    value: &Value,
) -> AppResult<()> {
    let space_uri = value
        .get("space")
        .and_then(|e| e.get("uri"))
        .and_then(Value::as_str);
    let Some(space_uri) = space_uri else {
        tracing::warn!(did, path = format!("{collection}/{rkey}"), "room record missing space.uri, skipping");
        return Ok(());
    };
    let uri = format!("at://{did}/{collection}/{rkey}");
    let name = value
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(rkey)
        .to_string();
    let now = chrono::Utc::now();

    sqlx::query(
        "INSERT INTO rooms (uri, cid, space_uri, author_did, name, description, created_at, indexed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
         ON CONFLICT (uri) DO UPDATE SET cid = $2, name = COALESCE($5, rooms.name), description = COALESCE($6, rooms.description), indexed_at = NOW()",
    )
    .bind(&uri)
    .bind(cid)
    .bind(space_uri)
    .bind(did)
    .bind(&name)
    .bind(value.get("description").and_then(Value::as_str))
    .bind(created_at(value).unwrap_or(now))
    .execute(&mut *tx)
    .await?;
    Ok(())
}

async fn index_room_message(
    tx: &mut PgConnection,
    did: &str,
    collection: &str,
    rkey: &str,
    cid: &str,
    value: &Value,
) -> AppResult<()> {
    let room_uri = value
        .get("room")
        .and_then(|e| e.get("uri"))
        .and_then(Value::as_str);
    let Some(room_uri) = room_uri else {
        tracing::warn!(did, path = format!("{collection}/{rkey}"), "room message record missing room.uri, skipping");
        return Ok(());
    };
    let uri = format!("at://{did}/{collection}/{rkey}");
    let content = value
        .get("text")
        .or_else(|| value.get("content"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let reply_to = value
        .get("replyTo")
        .and_then(|e| e.get("uri"))
        .and_then(Value::as_str);

    sqlx::query(
        "INSERT INTO room_messages (uri, cid, room_uri, author_did, content, reply_to, created_at, indexed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
         ON CONFLICT (uri) DO UPDATE SET cid = $2, content = $5, reply_to = COALESCE($6, room_messages.reply_to), indexed_at = NOW()",
    )
    .bind(&uri)
    .bind(cid)
    .bind(room_uri)
    .bind(did)
    .bind(&content)
    .bind(reply_to)
    .bind(created_at(value).unwrap_or_else(chrono::Utc::now))
    .execute(&mut *tx)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_lexicon_collection() {
        for c in INDEXED_COLLECTIONS {
            assert!(is_lexicon_collection(c), "{c} should be indexed");
        }
        assert!(is_lexicon_collection("com.bytescape.archive.photo"));
        assert!(is_lexicon_collection("space.bytescape.thread"));
        assert!(!is_lexicon_collection("app.bsky.feed.post"));
        assert!(!is_lexicon_collection("app.bsky.actor.profile"));
        assert!(!is_lexicon_collection("chat.bsky.convo.defs"));
        assert!(!is_lexicon_collection("com.whtwnd.blog.entry"));
    }

    #[test]
    fn test_string_array_helpers() {
        let v = serde_json::json!({
            "media": ["https://a/b.jpg", "https://a/c.jpg"],
            "createdAt": "2026-08-12T12:00:00Z",
            "originalTs": "2020-01-01T00:00:00Z"
        });
        assert_eq!(
            string_array(&v, &["media", "mediaUrls"]),
            Some(vec!["https://a/b.jpg".into(), "https://a/c.jpg".into()])
        );
        assert_eq!(
            created_at(&v).map(|dt| dt.to_rfc3339()),
            Some("2026-08-12T12:00:00+00:00".into())
        );
        assert_eq!(
            original_ts(&v).map(|dt| dt.to_rfc3339()),
            Some("2020-01-01T00:00:00+00:00".into())
        );
        // Missing arrays → None
        let empty = serde_json::json!({"text": "hi"});
        assert_eq!(string_array(&empty, &["media", "mediaUrls"]), None);
        assert_eq!(created_at(&empty), None);
    }
}
