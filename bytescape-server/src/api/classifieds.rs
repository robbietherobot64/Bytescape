//! Classifieds foundation: create + browse over the derived index.
//!
//! A free (or fee-disabled) listing writes `com.bytescape.exchange.listing`
//! to the author's repo and write-throughs the index. A fee-bearing category
//! creates a local draft instead; checkout/publish lands with the payments
//! slice. Federation and the full browse surface are later slices.

use axum::{
    body::Body,
    extract::{Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{Json, Response},
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::api::stories::{at_identity_for, record_cid, write_record, AtId};
use crate::config::ClassifiedFeeMode;
use crate::db::classifieds::{self, ListingRow, NewListing};
use crate::error::AppError;
use crate::AppState;

pub const LISTING_NSID: &str = "com.bytescape.exchange.listing";
pub const LISTING_LIFETIME_DAYS: i64 = 90;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/api/classifieds/categories",
            get(list_categories),
        )
        .route(
            "/api/classifieds/listings",
            get(list_listings).post(create_listing),
        )
        .route("/api/classifieds/listing", get(get_listing))
        .route("/api/classifieds/image", get(get_listing_image))
        .route(
            "/api/classifieds/favorites",
            get(list_favorites).post(add_favorite),
        )
        .route("/api/classifieds/mine", get(list_mine))
        .route(
            "/api/classifieds/favorites/remove",
            post(remove_favorite),
        )
        .route(
            "/api/classifieds/listing/status",
            post(update_listing_status),
        )
        .route("/api/classifieds/listing/renew", post(renew_listing))
        .route("/api/classifieds/listing/edit", post(edit_listing))
        .route("/api/classifieds/comments", post(create_comment))
        .route(
            "/api/classifieds/comments/delete",
            post(delete_comment),
        )
        .route("/api/classifieds/listing/delete", post(delete_listing))
        .route(
            "/api/classifieds/admin/rebuild",
            post(rebuild_index),
        )
        .route(
            "/api/classifieds/admin/housekeeping",
            post(run_housekeeping),
        )
        .route(
            "/api/classifieds/admin/import-ap",
            post(import_ap_listings),
        )
        .route(
            "/api/classifieds/admin/import-at",
            post(import_at_listings),
        )
}

fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, AppError> {
    let token = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;
    let claims = crate::auth::validate_token(token, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

#[derive(Debug, Deserialize)]
pub struct CreateListingRequest {
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub category: String,
    pub intent: String,
    #[serde(default)]
    pub price: Option<String>,
    #[serde(default)]
    pub currency: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    /// AT self-labels (`com.atproto.label.defs#selfLabels` values).
    #[serde(default)]
    pub labels: Vec<String>,
    /// Image URLs already uploaded through `/api/media/upload`.
    #[serde(default)]
    pub images: Vec<String>,
    /// Optional free-text location (venue or city) — geocoded at create.
    #[serde(default)]
    pub location: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ValidatedListing {
    pub title: String,
    pub description: String,
    pub category: String,
    pub intent: String,
    pub price: Option<String>,
    pub currency: Option<String>,
    pub tags: Vec<String>,
    pub labels: Vec<String>,
    pub images: Vec<String>,
    pub location: Option<String>,
}

fn clean(value: &str) -> String {
    value.replace('\0', "").trim().to_string()
}

/// Pure validation. The server enforces the hard rules; the client's
/// category×intent matrix only decides which fields are shown.
pub fn validate_listing(
    req: CreateListingRequest,
    category: &classifieds::CategoryRow,
) -> Result<ValidatedListing, AppError> {
    let title = clean(&req.title);
    if title.is_empty() || title.chars().count() > 200 {
        return Err(AppError::BadRequest("title must be 1-200 characters".into()));
    }
    let description = clean(&req.description);
    if description.chars().count() > 5000 {
        return Err(AppError::BadRequest("description must be at most 5000 characters".into()));
    }
    let intent = clean(&req.intent).to_ascii_lowercase();
    if intent != "offer" && intent != "request" {
        return Err(AppError::BadRequest("intent must be offer or request".into()));
    }
    if category.rkey == "iso" && intent != "request" {
        return Err(AppError::BadRequest("ISO listings must use intent=request".into()));
    }
    if intent == "offer" && !category.allows_offer {
        return Err(AppError::BadRequest("this category does not accept offers".into()));
    }
    if intent == "request" && !category.allows_request {
        return Err(AppError::BadRequest("this category does not accept requests".into()));
    }

    let price = req
        .price
        .as_deref()
        .map(clean)
        .filter(|p| !p.is_empty());
    if price.is_some() && !category.price_allowed {
        return Err(AppError::BadRequest(
            "this category does not accept a price".into(),
        ));
    }
    if price.is_some() && price.as_deref().map(|p| p.chars().count() > 50).unwrap_or(false) {
        return Err(AppError::BadRequest("price must be at most 50 characters".into()));
    }
    if price.is_some() && (category.rkey == "housing" || category.rkey == "services") && intent == "request" {
        return Err(AppError::BadRequest(
            "request listings in this category do not accept a price".into(),
        ));
    }

    let mut tags: Vec<String> = Vec::new();
    for tag in req.tags {
        let tag = clean(&tag).to_ascii_lowercase();
        if tag.is_empty() {
            continue;
        }
        if tag.chars().count() > 64 {
            return Err(AppError::BadRequest("each tag must be at most 64 characters".into()));
        }
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    if tags.len() > 10 {
        return Err(AppError::BadRequest("at most 10 tags are allowed".into()));
    }

    let mut labels = Vec::new();
    for label in req.labels {
        let label = clean(&label).to_ascii_lowercase();
        if label.is_empty() {
            continue;
        }
        if !matches!(label.as_str(), "nudity" | "sexual" | "graphic-media") {
            return Err(AppError::BadRequest(
                "labels must be nudity, sexual or graphic-media".into(),
            ));
        }
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    if labels.len() > 3 {
        return Err(AppError::BadRequest("at most 3 labels are allowed".into()));
    }

    let mut images: Vec<String> = Vec::new();
    for url in req.images {
        let url = clean(&url);
        let allowed = (url.starts_with("https://") || url.starts_with("http://") || url.starts_with("/uploads/"))
            && url.chars().count() <= 600;
        if !allowed {
            return Err(AppError::BadRequest("images must be uploaded media URLs".into()));
        }
        if !images.contains(&url) {
            images.push(url);
        }
    }
    if images.len() > 8 {
        return Err(AppError::BadRequest("at most 8 images are allowed".into()));
    }

    let currency = req
        .currency
        .map(|c| clean(&c))
        .filter(|c| !c.is_empty());
    if currency.as_ref().is_some_and(|c| c.chars().count() > 8) {
        return Err(AppError::BadRequest("currency must be at most 8 characters".into()));
    }

    // Optional free-text location (venue/city) — self-contained validation
    // (spec: Listing location capture). A listing stays valid without one;
    // empty input normalizes to None.
    let location = req.location.as_deref().map(clean).filter(|s| !s.is_empty());
    if let Some(loc) = &location {
        if loc.chars().count() > 200 {
            return Err(AppError::BadRequest(
                "location must be at most 200 characters".into(),
            ));
        }
    }

    Ok(ValidatedListing {
        title,
        description,
        category: category.rkey.clone(),
        intent,
        price,
        currency,
        tags,
        labels,
        images,
        location,
    })
}

/// Comment body validation: NUL-stripped, trimmed, 1-2000 characters.
pub fn validate_comment_body(body: &str) -> Result<String, AppError> {
    let body = clean(body);
    if body.is_empty() {
        return Err(AppError::BadRequest("comment must not be empty".into()));
    }
    if body.chars().count() > 2000 {
        return Err(AppError::BadRequest(
            "comment must be at most 2000 characters".into(),
        ));
    }
    Ok(body)
}

/// A comment is deletable by its author or by moderation (admin token).
pub fn can_delete_comment(
    comment_author: Uuid,
    caller: Option<Uuid>,
    is_admin: bool,
) -> bool {
    is_admin || caller == Some(comment_author)
}

/// Owned, parsed form of a listing record (from the repo write or firehose).
#[derive(Debug, Clone)]
pub struct IndexedListing {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub category: String,
    pub intent: String,
    pub title: String,
    pub description: Option<String>,
    pub price_text: Option<String>,
    pub currency: Option<String>,
    pub status: String,
    pub tags: Vec<String>,
    pub labels: Vec<String>,
    pub nsfw: bool,
    pub has_images: bool,
    pub image_urls: Vec<String>,
    pub image_cids: Vec<String>,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
    pub location_text: Option<String>,
    pub record_created_at: chrono::DateTime<chrono::Utc>,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

fn as_string(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Parse a record defensively: a malformed record is skipped, never fatal to
/// the firehose consumer. Categories are not validated against the local
/// config here — a record from another server must still be viewable.
pub fn parse_record(
    uri: &str,
    cid: &str,
    author_did: &str,
    record: &serde_json::Value,
) -> Option<IndexedListing> {
    let title = record.get("title").and_then(as_string).map(|t| clean(&t))?;
    if title.is_empty() || title.chars().count() > 200 {
        return None;
    }
    let category = record.get("category").and_then(as_string).map(|c| clean(&c))?;
    if category.is_empty() {
        return None;
    }
    let intent = record
        .get("intent")
        .and_then(as_string)
        .map(|i| clean(&i).to_ascii_lowercase())
        .filter(|i| i == "offer" || i == "request")?;
    let status = record
        .get("status")
        .and_then(as_string)
        .map(|s| clean(&s).to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "active" | "sold" | "withdrawn" | "expired"))
        .unwrap_or_else(|| "active".into());
    let now = chrono::Utc::now();
    let record_created_at = record
        .get("createdAt")
        .and_then(as_string)
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
        .map(|d| d.with_timezone(&chrono::Utc))
        .unwrap_or(now);
    let expires_at = record
        .get("expiresAt")
        .and_then(as_string)
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(&s).ok())
        .map(|d| d.with_timezone(&chrono::Utc))
        .unwrap_or(record_created_at + chrono::Duration::days(LISTING_LIFETIME_DAYS));

    let mut tags: Vec<String> = Vec::new();
    if let Some(items) = record.get("tags").and_then(|v| v.as_array()) {
        for item in items {
            if let Some(tag) = as_string(item) {
                let tag = clean(&tag).to_ascii_lowercase();
                if !tag.is_empty() && tag.chars().count() <= 64 && !tags.contains(&tag) {
                    tags.push(tag);
                }
            }
            if tags.len() == 10 {
                break;
            }
        }
    }

    let mut labels: Vec<String> = Vec::new();
    if let Some(values) = record
        .get("labels")
        .and_then(|v| v.get("values"))
        .and_then(|v| v.as_array())
    {
        for item in values {
            if let Some(label) = item.get("val").and_then(|v| v.as_str()) {
                let label = label.to_ascii_lowercase();
                if crate::api::feed::filter::NSFW_LABELS.contains(&label.as_str()) {
                    labels.push(label);
                }
            }
        }
        labels.sort();
        labels.dedup();
    }
    let nsfw = labels
        .iter()
        .any(|l| crate::api::feed::filter::NSFW_LABELS.contains(&l.as_str()));

    // Images: Bytescape media URLs (`{ "url": ... }`), spec blobs (`ref.$link`)
    // and direct URL arrays all land in one read model.
    let mut image_urls: Vec<String> = Vec::new();
    let mut image_cids: Vec<String> = Vec::new();
    if let Some(items) = record.get("images").and_then(|v| v.as_array()) {
        for item in items {
            if let Some(url) = item.get("url").and_then(|v| v.as_str()) {
                let url = clean(url);
                if (url.starts_with("https://") || url.starts_with("http://") || url.starts_with("/uploads/"))
                    && !image_urls.contains(&url)
                {
                    image_urls.push(url);
                }
            } else {
                let cid = item
                    .get("ref")
                    .and_then(|r| r.get("$link"))
                    .and_then(|v| v.as_str())
                    .or_else(|| item.get("cid").and_then(|v| v.as_str()));
                if let Some(cid) = cid {
                    if !image_cids.iter().any(|c| c == cid) {
                        image_cids.push(cid.to_string());
                    }
                }
            }
        }
    }
    if let Some(items) = record.get("imageUrls").and_then(|v| v.as_array()) {
        for item in items {
            if let Some(url) = item.as_str() {
                let url = clean(url);
                if (url.starts_with("https://") || url.starts_with("http://") || url.starts_with("/uploads/"))
                    && !image_urls.contains(&url)
                {
                    image_urls.push(url);
                }
            }
        }
    }
    image_urls.truncate(8);
    image_cids.truncate(8);
    let has_images = !image_urls.is_empty() || !image_cids.is_empty();

    let mut lat = None;
    let mut lng = None;
    let mut location_text = None;
    if let Some(locations) = record.get("locations").and_then(|v| v.as_array()) {
        for location in locations {
            let kind = location.get("$type").and_then(|v| v.as_str()).unwrap_or("");
            if kind.ends_with("location.geo") {
                lat = location
                    .get("latitude")
                    .and_then(as_string)
                    .and_then(|v| v.parse::<f64>().ok());
                lng = location
                    .get("longitude")
                    .and_then(as_string)
                    .and_then(|v| v.parse::<f64>().ok());
            }
            if location_text.is_none() {
                location_text = ["name", "locality", "region", "country"]
                    .iter()
                    .find_map(|key| location.get(*key).and_then(as_string))
                    .map(|v| clean(&v))
                    .filter(|v| !v.is_empty());
            }
        }
    }

    Some(IndexedListing {
        uri: uri.to_string(),
        cid: cid.to_string(),
        author_did: author_did.to_string(),
        category,
        intent,
        title,
        description: record
            .get("description")
            .and_then(as_string)
            .map(|d| clean(&d))
            .filter(|d| !d.is_empty()),
        price_text: record
            .get("price")
            .and_then(as_string)
            .map(|p| clean(&p))
            .filter(|p| !p.is_empty() && p.chars().count() <= 50),
        currency: record
            .get("currency")
            .and_then(as_string)
            .map(|c| clean(&c))
            .filter(|c| !c.is_empty() && c.chars().count() <= 8),
        status,
        tags,
        labels,
        nsfw,
        has_images,
        image_urls,
        image_cids,
        lat: lat.filter(|v| v.is_finite() && v.abs() <= 90.0),
        lng: lng.filter(|v| v.is_finite() && v.abs() <= 180.0),
        location_text,
        record_created_at,
        expires_at,
    })
}

/// Match a listing against the shared interest catalog. Only title, category
/// and author tags are searched: marketplace prose is full of words that are
/// also music genres ("metal chain", "garage sale"), and prose matches made
/// interest ordering confidently wrong. Bounded so one listing cannot claim
/// half the catalog.
pub fn derive_topics(
    title: &str,
    _description: Option<&str>,
    category: &str,
    tags: &[String],
) -> Vec<String> {
    let primary = format!(" {} {} {} ", title, category, tags.join(" "));
    let mut scored: Vec<(usize, String)> = Vec::new();
    for (idx, topic) in crate::api::feedgen::TOPICS.iter().enumerate() {
        let matched = topic
            .tags
            .iter()
            .chain(topic.keywords.iter())
            .any(|term| crate::tags::text_has_word(&primary, term));
        if matched {
            scored.push((idx, topic.rkey.to_string()));
        }
    }
    scored.sort_by_key(|(idx, _)| *idx);
    scored.into_iter().take(8).map(|(_, rkey)| rkey).collect()
}

/// One-shot repair for rows indexed before topics existed. Batched so the
/// startup task never holds a long transaction on a busy table. Keyset
/// pagination on `uri` guarantees progress: a row whose topics derive empty
/// stays `'{}'` and must never be re-selected within the same pass.
pub async fn backfill_topics(pool: &sqlx::PgPool) -> sqlx::Result<u64> {
    let mut total = 0u64;
    let mut cursor = String::new();
    loop {
        let rows: Vec<(String, String, Option<String>, String, Vec<String>)> = sqlx::query_as(
            "SELECT uri, title, description, category, tags
             FROM classified_listings
             WHERE topics = '{}' AND uri > $1
             ORDER BY uri
             LIMIT 500",
        )
        .bind(&cursor)
        .fetch_all(pool)
        .await?;
        if rows.is_empty() {
            break;
        }
        for (uri, title, description, category, tags) in &rows {
            let topics = derive_topics(title, description.as_deref(), category, tags);
            sqlx::query("UPDATE classified_listings SET topics = $2 WHERE uri = $1")
                .bind(uri)
                .bind(&topics)
                .execute(pool)
                .await?;
            total += 1;
        }
        cursor = rows.last().expect("non-empty").0.clone();
    }
    Ok(total)
}

/// Write-through / firehose index of one listing record.
pub async fn index_record(
    pool: &sqlx::PgPool,
    uri: &str,
    cid: &str,
    author_did: &str,
    record: &serde_json::Value,
    source: &str,
) -> Result<bool, AppError> {
    let Some(listing) = parse_record(uri, cid, author_did, record) else {
        return Ok(false);
    };
    let topics = derive_topics(
        &listing.title,
        listing.description.as_deref(),
        &listing.category,
        &listing.tags,
    );
    classifieds::insert_listing(
        pool,
        &NewListing {
            uri: &listing.uri,
            cid: &listing.cid,
            author_did: &listing.author_did,
            author_handle: None,
            category: &listing.category,
            intent: &listing.intent,
            title: &listing.title,
            description: listing.description.as_deref(),
            price_text: listing.price_text.as_deref(),
            currency: listing.currency.as_deref(),
            status: &listing.status,
            source,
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

#[derive(Debug, Serialize)]
struct CreateListingResponse {
    status: String,
    uri: Option<String>,
    draft_id: Option<Uuid>,
    requires_fee: bool,
    fee_cents: i32,
    currency: String,
}

/// The record's `locations` union for a listing's free-text location. When
/// geocoding resolved the point: `community.lexicon.location.geo` (WGS84
/// decimal strings per the lexicon) plus the venue/city name in a
/// `community.lexicon.location.address` entry (the union shape the appview
/// consumer fixtures use). When nothing resolved: the named address entry
/// alone — the listing is text-only, created without error. The listing
/// lexicon's `locations` union references exactly these types.
fn listing_locations(text: &str, geo: Option<(f64, f64)>) -> Vec<serde_json::Value> {
    let mut out = Vec::new();
    if let Some((lat, lng)) = geo {
        out.push(serde_json::json!({
            "$type": "community.lexicon.location.geo",
            "latitude": lat.to_string(),
            "longitude": lng.to_string(),
        }));
    }
    out.push(serde_json::json!({
        "$type": "community.lexicon.location.address",
        "name": text,
    }));
    out
}

/// Lexicon image pipeline shared by create and edit: the composer uploads to
/// /api/media/upload and sends URLs; those bytes become real AT blobs on the
/// author's PDS (native put_blob_internal / linked repo_upload_blob) and the
/// record carries blob refs — never URL objects. Returns the record-ready
/// blob objects plus the CIDs mirrored into the index for the image proxy.
async fn upload_image_blobs(
    state: &AppState,
    id: &AtId,
    images: &[String],
) -> Result<(Vec<serde_json::Value>, Vec<String>), AppError> {
    let mut blobs = Vec::with_capacity(images.len());
    let mut cids = Vec::with_capacity(images.len());
    for url in images {
        let (bytes, mime) = crate::api::stories::load_media_bytes(url).await?;
        let mime = mime
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if !matches!(mime.as_str(), "image/jpeg" | "image/png" | "image/webp") {
            return Err(AppError::BadRequest(
                "images must be jpeg, png or webp".into(),
            ));
        }
        if bytes.len() > 10_000_000 {
            return Err(AppError::BadRequest("images must be at most 10MB".into()));
        }
        let (cid, size) = crate::api::stories::upload_story_blob(&state.db, id, &bytes, &mime).await?;
        cids.push(cid.clone());
        blobs.push(json!({
            "$type": "blob",
            "ref": { "$link": cid },
            "mimeType": mime,
            "size": size,
        }));
    }
    Ok((blobs, cids))
}

async fn create_listing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateListingRequest>,
) -> Result<Json<CreateListingResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let category = classifieds::category(&state.db, body.category.trim())
        .await?
        .ok_or_else(|| AppError::BadRequest("unknown or inactive category".into()))?;
    let listing = validate_listing(body, &category)?;

    let fee_required = category.requires_fee
        && !matches!(state.config.classified_fee_mode, ClassifiedFeeMode::Off);
    if fee_required {
        let draft_id = Uuid::new_v4();
        let payload = json!({
            "title": listing.title,
            "description": listing.description,
            "category": listing.category,
            "intent": listing.intent,
            "price": listing.price,
            "currency": listing.currency,
            "tags": listing.tags,
            "images": listing.images,
            "location": listing.location,
        });
        classifieds::create_draft(
            &state.db,
            draft_id,
            user_id,
            &payload,
            &category.rkey,
            "pending_payment",
        )
        .await?;
        return Ok(Json(CreateListingResponse {
            status: "pending_payment".into(),
            uri: None,
            draft_id: Some(draft_id),
            requires_fee: true,
            fee_cents: category.fee_cents,
            currency: category.currency,
        }));
    }

    let id = at_identity_for(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("no AT identity linked to this account".into()))?;
    let author_did = match &id {
        AtId::Native(d) => d.clone(),
        AtId::Linked(a) => a.external_id.clone(),
    };
    if classifieds::has_recent_duplicate(
        &state.db,
        &author_did,
        &listing.category,
        &listing.title,
        Some(&listing.description).filter(|d| !d.is_empty()).map(|d| d.as_str()),
    )
    .await?
    {
        return Err(AppError::BadRequest(
            "you already have an active listing with the same title and description".into(),
        ));
    }

    let now = chrono::Utc::now();
    let expires = now + chrono::Duration::days(LISTING_LIFETIME_DAYS);

    let mut record = json!({
        "$type": LISTING_NSID,
        "title": &listing.title,
        "description": &listing.description,
        "category": &listing.category,
        "intent": &listing.intent,
        "status": "active",
        "tags": &listing.tags,
        "createdAt": now.to_rfc3339(),
        "expiresAt": expires.to_rfc3339(),
    });
    if let Some(price) = &listing.price {
        record["price"] = json!(price);
    }
    if let Some(currency) = &listing.currency {
        record["currency"] = json!(currency);
    }
    // Location (spec: Listing locations are geocoded at create time only):
    // one rate-limited forward-geocode call per creation. Resolved → the
    // structured place (geo + named address) travels in `locations`; failed
    // → the named address entry alone (text-only listing). Creation never
    // fails because of geocoding (spec: Geocode failure does not block
    // creation), and browse paths never geocode.
    let mut geo_point = None;
    if let Some(loc) = &listing.location {
        geo_point = crate::geo::geocode(loc).await;
        record["locations"] = serde_json::Value::Array(listing_locations(loc, geo_point));
    }
    // Lexicon-compliant images (blob refs, see upload_image_blobs).
    let mut image_cids: Vec<String> = Vec::new();
    if !listing.images.is_empty() {
        let (blobs, cids) = upload_image_blobs(&state, &id, &listing.images).await?;
        image_cids = cids;
        record["images"] = json!(blobs);
    }
    if !listing.labels.is_empty() {
        record["labels"] = json!({
            "$type": "com.atproto.label.defs#selfLabels",
            "values": listing.labels.iter().map(|val| json!({ "val": val })).collect::<Vec<_>>(),
        });
    }

    let rkey = {
        use rsky_common::tid::Ticker;
        Ticker::new().next(None).0
    };
    write_record(&state.db, &state, &id, LISTING_NSID, &rkey, &record, true).await?;
    let uri = format!("at://{}/{}/{}", author_did, LISTING_NSID, rkey);

    let author_handle: Option<String> = sqlx::query_scalar(
        "SELECT handle FROM appview_did_handle WHERE did = $1 AND handle IS NOT NULL",
    )
    .bind(&author_did)
    .fetch_optional(&state.db)
    .await?
    .flatten();

    let topics = derive_topics(
        &listing.title,
        Some(&listing.description),
        &listing.category,
        &listing.tags,
    );

    classifieds::insert_listing(
        &state.db,
        &NewListing {
            uri: &uri,
            cid: &record_cid(&record),
            author_did: &author_did,
            author_handle: author_handle.as_deref(),
            category: &listing.category,
            intent: &listing.intent,
            title: &listing.title,
            description: Some(&listing.description).filter(|d| !d.is_empty()).map(|d| d.as_str()),
            price_text: listing.price.as_deref(),
            currency: listing.currency.as_deref(),
            status: "active",
            source: "bytescape",
            tags: &listing.tags,
            topics: &topics,
            labels: &listing.labels,
            nsfw: listing
                .labels
                .iter()
                .any(|l| crate::api::feed::filter::NSFW_LABELS.contains(&l.as_str())),
            has_images: !listing.images.is_empty(),
            image_urls: &[],
            image_cids: &image_cids,
            lat: geo_point.map(|(lat, _)| lat),
            lng: geo_point.map(|(_, lng)| lng),
            location_text: listing.location.as_deref(),
            record_created_at: now,
            expires_at: expires,
        },
    )
    .await?;

    Ok(Json(CreateListingResponse {
        status: "active".into(),
        uri: Some(uri),
        draft_id: None,
        requires_fee: false,
        fee_cents: 0,
        currency: category.currency,
    }))
}

/// Ops rebuild: re-derive the index from the local PDS record store.
/// Keyset-paginated so a large archive does not load in one query.
async fn rebuild_index(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, AppError> {
    crate::api::auth::authorize_admin(&headers, &state)?;
    let (mut last_did, mut last_rkey) = (String::new(), String::new());
    let (mut scanned, mut indexed, mut skipped) = (0usize, 0usize, 0usize);
    loop {
        let rows: Vec<(String, String, String, sqlx::types::Json<serde_json::Value>)> = sqlx::query_as(
            r#"SELECT did, rkey, cid, value_json
               FROM pds_indexed_records
               WHERE collection = $1 AND (did, rkey) > ($2, $3)
               ORDER BY did, rkey
               LIMIT 500"#,
        )
        .bind(LISTING_NSID)
        .bind(&last_did)
        .bind(&last_rkey)
        .fetch_all(&state.db)
        .await?;
        if rows.is_empty() {
            break;
        }
        for (did, rkey, cid, sqlx::types::Json(value)) in &rows {
            scanned += 1;
            let uri = format!("at://{}/{}/{}", did, LISTING_NSID, rkey);
            match index_record(&state.db, &uri, cid, did, value, "bytescape").await {
                Ok(true) => indexed += 1,
                Ok(false) => skipped += 1,
                Err(e) => {
                    skipped += 1;
                    tracing::warn!("classifieds rebuild skipped {}: {}", uri, e);
                }
            }
        }
        let (did, rkey, _, _) = rows.last().expect("non-empty");
        last_did = did.clone();
        last_rkey = rkey.clone();
    }
    Ok(Json(json!({
        "scanned": scanned,
        "indexed": indexed,
        "skipped": skipped,
    })))
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    intent: Option<String>,
    #[serde(default)]
    q: Option<String>,
    /// Comma-separated; matches listings carrying any of the tags.
    #[serde(default)]
    tags: Option<String>,
    /// Feed-style scope tab: following | feeds | hashtags (absent = Home).
    #[serde(default)]
    scope: Option<String>,
    /// One selected hashtag (without `#`).
    #[serde(default)]
    scope_id: Option<String>,
    #[serde(default)]
    min_price: Option<f64>,
    #[serde(default)]
    max_price: Option<f64>,
    #[serde(default)]
    lat: Option<f64>,
    #[serde(default)]
    lng: Option<f64>,
    /// Only used with lat/lng; clamped to 1..500 km.
    #[serde(default)]
    radius_km: Option<f64>,
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    limit: Option<i64>,
    #[serde(default)]
    offset: Option<i64>,
}

/// Draft housekeeping: 7-day expiry, no protocol record involved. The draft
/// row is the only state an unpaid checkout can leave behind.
pub fn spawn_housekeeping(state: AppState) {
    crate::worker::spawn_supervised("classifieds-housekeeping", move || {
        let state = state.clone();
        async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(3600));
            loop {
                tick.tick().await;
                match classifieds::run_lifecycle(&state.db).await {
                    Ok((0, 0, 0)) => {}
                    Ok((reminded, expired, purged)) => tracing::info!(
                        "[classifieds] lifecycle: reminded {reminded}, expired {expired}, purged {purged}"
                    ),
                    Err(e) => tracing::warn!("[classifieds] lifecycle pass failed: {e}"),
                }
            }
        }
    });
}

async fn run_housekeeping(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, AppError> {
    crate::api::auth::authorize_admin(&headers, &state)?;
    let (reminded, expired, purged) = classifieds::run_lifecycle(&state.db).await?;
    Ok(Json(json!({
        "reminded": reminded,
        "expired": expired,
        "purged_drafts": purged,
    })))
}

#[derive(Debug, Deserialize)]
struct ImportApRequest {
    urls: Vec<String>,
}

/// Operator backfill for real fediverse marketplace objects. Flohmarkt does
/// not expose a public outbox, so historical items have to be fetched from
/// their canonical ActivityPub URLs. New items still arrive through the
/// normal inbox path. Admin-token gated; HTTPS only.
async fn import_ap_listings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ImportApRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    crate::api::auth::authorize_admin(&headers, &state)?;
    if req.urls.is_empty() || req.urls.len() > 50 {
        return Err(AppError::BadRequest(
            "provide between 1 and 50 ActivityPub URLs".into(),
        ));
    }
    let http = crate::api::feed::feed_http();
    let mut imported = Vec::new();
    let mut failed = Vec::new();

    for url in req.urls {
        if !url.starts_with("https://") {
            failed.push(json!({"url": url, "error": "https required"}));
            continue;
        }
        let response = match http
            .get(&url)
            .header(header::ACCEPT, "application/activity+json")
            .send()
            .await
        {
            Ok(response) => response,
            Err(error) => {
                failed.push(json!({"url": url, "error": error.to_string()}));
                continue;
            }
        };
        if !response.status().is_success() {
            failed.push(json!({
                "url": url,
                "error": format!("Upstream server returned an error ({})", response.status()),
            }));
            continue;
        }
        let value: serde_json::Value = match response.json().await {
            Ok(value) => value,
            Err(error) => {
                failed.push(json!({"url": url, "error": error.to_string()}));
                continue;
            }
        };
        let Some(mut listing) = crate::ap::market::parse_market_listing(&value) else {
            failed.push(json!({"url": url, "error": "not a marketplace object"}));
            continue;
        };

        if listing.actor_url.starts_with("https://")
            && let Ok(actor_response) = http
                .get(&listing.actor_url)
                .header(header::ACCEPT, "application/activity+json")
                .send()
                .await
        {
            if let Ok(actor) = actor_response.json::<serde_json::Value>().await {
                let username = actor.get("preferredUsername").and_then(|v| v.as_str());
                let host = url::Url::parse(&listing.actor_url)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_string));
                if let (Some(username), Some(host)) = (username, host) {
                    listing.author_handle = Some(if username.contains('@') {
                        username.to_string()
                    } else {
                        format!("{username}@{host}")
                    });
                }
            }
        }

        match crate::ap::market::ingest_listing(&state.db, &listing).await {
            Ok(()) => {
                if let Some(handle) = listing.author_handle.as_deref() {
                    sqlx::query(
                        "UPDATE classified_listings SET author_handle = $2 WHERE uri = $1",
                    )
                    .bind(&listing.object_url)
                    .bind(handle)
                    .execute(&state.db)
                    .await?;
                }
                imported.push(json!({
                    "url": listing.object_url,
                    "title": listing.title,
                }));
            }
            Err(error) => failed.push(json!({
                "url": listing.object_url,
                "error": error.to_string(),
            })),
        }
    }

    Ok(Json(json!({ "imported": imported, "failed": failed })))
}

#[derive(Debug, Deserialize)]
struct ImportAtRequest {
    uris: Vec<String>,
}

/// Operator backfill for AT Protocol marketplace records already on the
/// network. The relay firehose handles new/updated records automatically;
/// this endpoint lets an operator index a known at:// listing without waiting
/// for a replay. Admin-token gated.
async fn import_at_listings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ImportAtRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    crate::api::auth::authorize_admin(&headers, &state)?;
    if req.uris.is_empty() || req.uris.len() > 50 {
        return Err(AppError::BadRequest(
            "provide between 1 and 50 at:// listing URIs".into(),
        ));
    }
    let http = crate::api::feed::feed_http();
    let mut imported = Vec::new();
    let mut failed = Vec::new();

    for uri in req.uris {
        let Some(rest) = uri.strip_prefix("at://") else {
            failed.push(json!({"uri": uri, "error": "at:// URI required"}));
            continue;
        };
        let mut parts = rest.splitn(3, '/');
        let (Some(did), Some(collection), Some(rkey)) =
            (parts.next(), parts.next(), parts.next())
        else {
            failed.push(json!({"uri": uri, "error": "invalid at:// URI"}));
            continue;
        };
        if !crate::marketplace::NSIDS.contains(&collection) {
            failed.push(json!({"uri": uri, "error": "unsupported marketplace collection"}));
            continue;
        }
        let pds = match crate::oauth::bluesky::resolve_pds_endpoint(&http, did).await {
            Ok(pds) => pds,
            Err(error) => {
                failed.push(json!({"uri": uri, "error": error.to_string()}));
                continue;
            }
        };
        let response = match http
            .get(format!(
                "{}/xrpc/com.atproto.repo.getRecord",
                pds.trim_end_matches('/')
            ))
            .query(&[("repo", did), ("collection", collection), ("rkey", rkey)])
            .send()
            .await
        {
            Ok(response) => response,
            Err(error) => {
                failed.push(json!({"uri": uri, "error": error.to_string()}));
                continue;
            }
        };
        if !response.status().is_success() {
            failed.push(json!({
                "uri": uri,
                "error": format!("Upstream server returned an error ({})", response.status()),
            }));
            continue;
        }
        let body: serde_json::Value = match response.json().await {
            Ok(body) => body,
            Err(error) => {
                failed.push(json!({"uri": uri, "error": error.to_string()}));
                continue;
            }
        };
        let cid = body.get("cid").and_then(|v| v.as_str()).unwrap_or_default();
        let Some(record) = body.get("value") else {
            failed.push(json!({"uri": uri, "error": "getRecord returned no value"}));
            continue;
        };
        match crate::marketplace::index_at_record(
            &state.db, &uri, cid, did, collection, record,
        )
        .await
        {
            Ok(true) => imported.push(json!({
                "uri": uri,
                "title": record.get("title").and_then(|v| v.as_str()),
            })),
            Ok(false) => failed.push(json!({"uri": uri, "error": "unsupported or malformed listing"})),
            Err(error) => failed.push(json!({"uri": uri, "error": error.to_string()})),
        }
    }

    Ok(Json(json!({ "imported": imported, "failed": failed })))
}

#[derive(Debug, Deserialize)]
struct StatusRequest {
    uri: String,
    status: String,
}

#[derive(Debug, Deserialize)]
struct UriRequest {
    uri: String,
}

fn uri_parts(uri: &str) -> Option<(&str, &str, &str)> {
    let rest = uri.strip_prefix("at://")?;
    let mut parts = rest.splitn(3, '/');
    let did = parts.next()?;
    let collection = parts.next()?;
    let rkey = parts.next()?;
    if did.is_empty() || collection != LISTING_NSID || rkey.is_empty() {
        return None;
    }
    Some((did, collection, rkey))
}

/// Resolve the local identity that owns `did` (native PDS first, then the
/// linked Bluesky account). This is deliberately per-DID: a user may have a
/// native identity and a linked one, and the listing belongs to one repo.
async fn identity_for_did(db: &sqlx::PgPool, user_id: Uuid, did: &str) -> Result<Option<AtId>, AppError> {
    let native: Option<(String,)> =
        sqlx::query_as("SELECT did FROM pds_accounts WHERE user_id = $1 AND did = $2")
            .bind(user_id)
            .bind(did)
            .fetch_optional(db)
            .await?;
    if let Some((did,)) = native {
        return Ok(Some(AtId::Native(did)));
    }
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(db, user_id).await?;
    Ok(accounts
        .into_iter()
        .find(|a| a.provider == "bluesky" && a.external_id == did)
        .map(AtId::Linked))
}

/// Load the authoritative record so status/renew edits preserve fields the
/// index does not retain (images, locations, contact).
async fn load_listing_record(
    state: &AppState,
    id: &AtId,
    author_did: &str,
    uri: &str,
) -> Result<serde_json::Value, AppError> {
    let (_, collection, rkey) =
        uri_parts(uri).ok_or_else(|| AppError::BadRequest("invalid listing uri".into()))?;
    match id {
        AtId::Native(did) => {
            let value: Option<serde_json::Value> = sqlx::query_scalar(
                "SELECT value_json FROM pds_indexed_records
                 WHERE did = $1 AND collection = $2 AND rkey = $3",
            )
            .bind(did)
            .bind(collection)
            .bind(rkey)
            .fetch_optional(&state.db)
            .await?;
            value.ok_or_else(|| AppError::BadRequest("listing record not available for edit".into()))
        }
        AtId::Linked(acct) => {
            // `author_did` is the repo the row names; linked accounts write to
            // their own repo, so a mismatch would be a corrupt index row.
            if acct.external_id != author_did {
                return Err(AppError::Forbidden("listing belongs to another repo".into()));
            }
            let resp = crate::oauth::bluesky::repo_get(&state.db, acct, collection, rkey)
                .await
                .map_err(AppError::Internal)?;
            resp.get("value")
                .cloned()
                .ok_or_else(|| AppError::Internal("getRecord returned no value".into()))
        }
    }
}

async fn owner_listing(
    state: &AppState,
    headers: &HeaderMap,
    uri: &str,
) -> Result<(Uuid, AtId, classifieds::ListingRow), AppError> {
    let user_id = extract_user_id(headers, &state.config.jwt_secret)?;
    let listing = classifieds::find_listing(&state.db, uri)
        .await?
        .ok_or_else(|| AppError::NotFound("listing not found".into()))?;
    let id = identity_for_did(&state.db, user_id, &listing.author_did)
        .await?
        .ok_or_else(|| AppError::Forbidden("only the author can change this listing".into()))?;
    Ok((user_id, id, listing))
}

async fn update_listing_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<StatusRequest>,
) -> Result<Json<ListingView>, AppError> {
    let new_status = body.status.trim().to_ascii_lowercase();
    if !matches!(new_status.as_str(), "active" | "sold" | "withdrawn") {
        return Err(AppError::BadRequest("status must be active, sold or withdrawn".into()));
    }
    let (_user_id, id, listing) = owner_listing(&state, &headers, &body.uri).await?;
    let mut record = load_listing_record(&state, &id, &listing.author_did, &body.uri).await?;
    record["status"] = json!(new_status);

    write_record(&state.db, &state, &id, LISTING_NSID, uri_parts(&body.uri).unwrap().2, &record, true)
        .await?;
    index_record(
        &state.db,
        &body.uri,
        listing.cid.as_str(),
        &listing.author_did,
        &record,
        &listing.source,
    )
    .await?;
    let updated = classifieds::find_listing(&state.db, &body.uri)
        .await?
        .ok_or_else(|| AppError::Internal("listing vanished after status update".into()))?;
    let pref = listing_nsfw_pref(
        &state,
        extract_user_id(&headers, &state.config.jwt_secret).ok(),
    )
    .await;
    let mut view = ListingView::from(updated);
    // Owner keeps their row under every preference; Show unmarks it so the
    // author's own view matches what Show means everywhere else.
    apply_listing_nsfw_pref(&mut view, pref, true);
    Ok(Json(view))
}

#[derive(Debug, Deserialize)]
struct EditListingRequest {
    uri: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    description: Option<String>,
    /// `Some("")` clears the price; `None` leaves it untouched.
    #[serde(default)]
    price: Option<String>,
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
    #[serde(default)]
    labels: Option<Vec<String>>,
    /// Full image replacement (blob swap): `None` leaves images untouched,
    /// `Some([])` clears them, `Some(urls)` re-uploads as AT blobs.
    #[serde(default)]
    images: Option<Vec<String>>,
}

/// Edit fields without re-charging and without touching expiry. Withdrawn and
/// expired listings are immutable until renewed; republishing them is the
/// renewal path, not an edit.
async fn edit_listing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<EditListingRequest>,
) -> Result<Json<ListingView>, AppError> {
    let (_user_id, id, listing) = owner_listing(&state, &headers, &body.uri).await?;
    if matches!(listing.status.as_str(), "withdrawn" | "expired") {
        return Err(AppError::BadRequest(
            "renew this listing before editing it".into(),
        ));
    }
    let category = classifieds::category(&state.db, &listing.category)
        .await?
        .ok_or_else(|| AppError::BadRequest("category is no longer active".into()))?;

    let mut record = load_listing_record(&state, &id, &listing.author_did, &body.uri).await?;
    let current_price = record.get("price").and_then(|v| v.as_str()).map(str::to_string);
    let current_labels: Vec<String> = record
        .get("labels")
        .and_then(|v| v.get("values"))
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.get("val").and_then(|x| x.as_str()).map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let current_tags = record
        .get("tags")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let validated = validate_listing(
        CreateListingRequest {
            title: body.title.unwrap_or_else(|| listing.title.clone()),
            description: body
                .description
                .unwrap_or_else(|| listing.description.clone().unwrap_or_default()),
            category: listing.category.clone(),
            intent: listing.intent.clone(),
            price: body.price.clone().or(current_price),
            currency: body.currency.clone().or_else(|| listing.currency.clone()),
            tags: body.tags.unwrap_or(current_tags),
            labels: body.labels.unwrap_or(current_labels),
            images: body.images.clone().unwrap_or_default(),
            // Location edits are out of scope — the record's `locations`
            // entries stay as authored (re-indexed from the record on save).
            location: None,
        },
        &category,
    )?;

    record["title"] = json!(validated.title);
    record["description"] = json!(validated.description);
    record["tags"] = json!(validated.tags);
    if validated.labels.is_empty() {
        record.as_object_mut().map(|o| o.remove("labels"));
    } else {
        record["labels"] = json!({
            "$type": "com.atproto.label.defs#selfLabels",
            "values": validated.labels.iter().map(|val| json!({ "val": val })).collect::<Vec<_>>(),
        });
    }
    match &validated.price {
        Some(price) => record["price"] = json!(price),
        None => {
            record.as_object_mut().map(|o| o.remove("price"));
        }
    }
    match &validated.currency {
        Some(currency) => record["currency"] = json!(currency),
        None => {
            record.as_object_mut().map(|o| o.remove("currency"));
        }
    }
    // Image replacement is a blob swap: untouched when the field is absent,
    // the key is dropped when the replacement list validates empty, and a
    // non-empty list becomes fresh blobs (re-uploaded, then written once).
    if body.images.is_some() {
        if validated.images.is_empty() {
            record.as_object_mut().map(|o| o.remove("images"));
        } else {
            let (blobs, _cids) = upload_image_blobs(&state, &id, &validated.images).await?;
            record["images"] = json!(blobs);
        }
    }

    write_record(&state.db, &state, &id, LISTING_NSID, uri_parts(&body.uri).unwrap().2, &record, true)
        .await?;
    index_record(
        &state.db,
        &body.uri,
        listing.cid.as_str(),
        &listing.author_did,
        &record,
        &listing.source,
    )
    .await?;
    let updated = classifieds::find_listing(&state.db, &body.uri)
        .await?
        .ok_or_else(|| AppError::Internal("listing vanished after edit".into()))?;
    let pref = listing_nsfw_pref(
        &state,
        extract_user_id(&headers, &state.config.jwt_secret).ok(),
    )
    .await;
    let mut view = ListingView::from(updated);
    apply_listing_nsfw_pref(&mut view, pref, true);
    Ok(Json(view))
}

async fn renew_listing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<UriRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let (user_id, id, listing) = owner_listing(&state, &headers, &body.uri).await?;
    let category = classifieds::category(&state.db, &listing.category)
        .await?
        .ok_or_else(|| AppError::BadRequest("category is no longer active".into()))?;
    let expires = chrono::Utc::now() + chrono::Duration::days(LISTING_LIFETIME_DAYS);

    if category.requires_fee && !matches!(state.config.classified_fee_mode, ClassifiedFeeMode::Off) {
        let payload = json!({
            "renewal_of": body.uri,
            "title": listing.title,
            "description": listing.description,
            "category": listing.category,
            "intent": listing.intent,
            "price": listing.price_text,
            "currency": listing.currency,
            "tags": listing.tags,
            "images": listing.image_urls,
            "image_cids": listing.image_cids,
        });
        let draft_id = Uuid::new_v4();
        classifieds::create_draft(
            &state.db,
            draft_id,
            user_id,
            &payload,
            &category.rkey,
            "pending_payment",
        )
        .await?;
        return Ok(Json(json!({
            "status": "pending_payment",
            "draft_id": draft_id,
            "requires_fee": true,
            "fee_cents": category.fee_cents,
            "currency": category.currency,
        })));
    }

    let mut record = load_listing_record(&state, &id, &listing.author_did, &body.uri).await?;
    record["status"] = json!("active");
    record["expiresAt"] = json!(expires.to_rfc3339());
    write_record(&state.db, &state, &id, LISTING_NSID, uri_parts(&body.uri).unwrap().2, &record, true)
        .await?;
    index_record(
        &state.db,
        &body.uri,
        listing.cid.as_str(),
        &listing.author_did,
        &record,
        &listing.source,
    )
    .await?;
    let updated = classifieds::find_listing(&state.db, &body.uri)
        .await?
        .ok_or_else(|| AppError::Internal("listing vanished after renew".into()))?;
    let pref = listing_nsfw_pref(
        &state,
        extract_user_id(&headers, &state.config.jwt_secret).ok(),
    )
    .await;
    let mut view = ListingView::from(updated);
    apply_listing_nsfw_pref(&mut view, pref, true);
    Ok(Json(json!({ "status": "active", "listing": view })))
}

async fn delete_listing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<UriRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let (_user_id, id, listing) = owner_listing(&state, &headers, &body.uri).await?;
    let (_, collection, rkey) =
        uri_parts(&body.uri).ok_or_else(|| AppError::BadRequest("invalid listing uri".into()))?;
    match &id {
        AtId::Native(did) => {
            crate::pds::delete_record_internal(&state.db, did, collection, rkey).await?;
        }
        AtId::Linked(acct) => {
            crate::oauth::bluesky::repo_write(
                &state.db,
                acct,
                "com.atproto.repo.deleteRecord",
                &json!({
                    "repo": acct.external_id,
                    "collection": collection,
                    "rkey": rkey,
                }),
            )
            .await
            .map_err(AppError::Internal)?;
        }
    }
    classifieds::delete_listing(&state.db, &body.uri).await?;
    Ok(Json(json!({ "deleted": true, "uri": body.uri })))
}

#[derive(Debug, Deserialize)]
struct CommentRequest {
    uri: String,
    body: String,
}

#[derive(Debug, Deserialize)]
struct CommentIdRequest {
    id: Uuid,
}

/// POST /api/classifieds/comments — signed-in only. Comments are app-DB
/// state (not an ATProto record, not federated; see migration 112).
async fn create_comment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CommentRequest>,
) -> Result<Json<CommentView>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let text = validate_comment_body(&body.body)?;
    let uri = body.uri.trim().to_string();
    let listing = classifieds::find_listing(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound("listing not found".into()))?;
    // Signed-in is enough to comment (the thread is app-DB state, not a
    // record): a user without an AT identity comments under their local
    // account identity instead of being turned away. `author_did` is NOT
    // NULL, so it falls back to the AP actor URL, then the username.
    let (username, ap_actor_id): (String, Option<String>) =
        sqlx::query_as("SELECT username, ap_actor_id FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(&state.db)
            .await?;
    let at_did = match at_identity_for(&state.db, user_id).await? {
        Some(AtId::Native(d)) => Some(d),
        Some(AtId::Linked(a)) => Some(a.external_id),
        None => None,
    };
    let author_did = at_did.or(ap_actor_id).unwrap_or_else(|| username.clone());
    let author_handle: Option<String> = sqlx::query_scalar(
        "SELECT handle FROM appview_did_handle WHERE did = $1 AND handle IS NOT NULL",
    )
    .bind(&author_did)
    .fetch_optional(&state.db)
    .await?
    .flatten()
    .or(Some(username));

    let comment = classifieds::insert_comment(
        &state.db,
        Uuid::new_v4(),
        &uri,
        user_id,
        &author_did,
        author_handle.as_deref(),
        &text,
    )
    .await?;

    // Owner notification (local users only; never self-notify).
    if let Some(owner_user) = classifieds::user_for_did(&state.db, &listing.author_did).await?
        && owner_user != user_id
    {
        let excerpt: String = text.chars().take(140).collect();
        crate::db::notifications::NotificationRow::create_deduped(
            &state.db,
            owner_user,
            "listing_comment",
            "New comment on your listing",
            Some(&format!("“{}”: {}", listing.title, excerpt)),
            Some(json!({
                "uri": listing.uri,
                // Provenance display: the notification lists show the
                // commenter's handle, never the raw actor id.
                "actor_handle": author_handle.clone().unwrap_or_else(|| author_did.clone()),
            })),
            &format!("listing-comment:{}", comment.id),
            Some(&author_did),
            "local",
        )
        .await?;
    }
    Ok(Json(CommentView::from(comment, Some(user_id))))
}

/// POST /api/classifieds/comments/delete — the comment's author or
/// moderation (admin token). Soft-delete only.
async fn delete_comment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CommentIdRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let is_admin = crate::api::auth::authorize_admin(&headers, &state).is_ok();
    let caller = match extract_user_id(&headers, &state.config.jwt_secret) {
        Ok(user_id) => Some(user_id),
        Err(e) if !is_admin => return Err(e),
        Err(_) => None,
    };
    let comment = classifieds::find_comment(&state.db, body.id)
        .await?
        .ok_or_else(|| AppError::NotFound("comment not found".into()))?;
    if !can_delete_comment(comment.user_id, caller, is_admin) {
        return Err(AppError::Forbidden(
            "only the author or moderation can delete this comment".into(),
        ));
    }
    classifieds::delete_comment(&state.db, body.id).await?;
    Ok(Json(json!({ "deleted": true, "id": body.id })))
}

async fn list_mine(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let rows = classifieds::list_mine(
        &state.db,
        user_id,
        query.limit.unwrap_or(50),
        query.offset.unwrap_or(0),
    )
    .await?;
    let items: Vec<ListingView> = rows.into_iter().map(ListingView::from).collect();
    Ok(Json(json!({ "items": items })))
}

async fn require_listing(state: &AppState, uri: &str) -> Result<(), AppError> {
    if !uri.starts_with("at://") || uri_parts(uri).is_none() {
        return Err(AppError::BadRequest("uri must be a listing at:// URI".into()));
    }
    if classifieds::find_listing(&state.db, uri).await?.is_none() {
        return Err(AppError::NotFound("listing not found".into()));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Viewer-facing NSFW pass for listing payloads. Mirrors the feed's
// `apply_nsfw_policy`: Exclude drops marked rows for everyone but the
// author (the author keeps their own rows - the web still blurs them
// until revealed), Blur keeps rows marked, Show keeps rows and unmarks
// them. `ListingView::nsfw` already folds in `NSFW_LABELS`, so a pass
// over the view cannot be fooled by a stale `nsfw` column.
fn apply_listing_nsfw_pref(
    view: &mut ListingView,
    pref: crate::db::users::NsfwPref,
    own: bool,
) -> bool {
    use crate::db::users::NsfwPref;
    match pref {
        // Author rows pass through under Exclude; the web blurs them
        // until revealed (PostCard contract).
        NsfwPref::Exclude => !(view.nsfw && !own),
        NsfwPref::Blur => true,
        NsfwPref::Show => {
            view.nsfw = false;
            true
        }
    }
}

/// Which DIDs the viewer controls - used to test per-row ownership under
/// the Exclude preference (native `did:plc:` rows plus linked-account
/// external IDs for federated listings).
async fn viewer_listing_dids(pool: &sqlx::PgPool, user_id: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT did FROM pds_accounts WHERE user_id = $1 \
         UNION SELECT external_id FROM linked_accounts WHERE user_id = $1 AND external_id IS NOT NULL",
    )
    .bind(user_id)
    .fetch_all(pool)
    .await
    .unwrap_or_default()
}

/// Viewer preference, defaulting to `Exclude` (anonymous or unreadable).
async fn listing_nsfw_pref(state: &AppState, viewer: Option<Uuid>) -> crate::db::users::NsfwPref {
    match viewer {
        Some(uid) => crate::db::users::UserRow::find_by_id(&state.db, uid)
            .await
            .ok()
            .flatten()
            .map(|u| crate::db::users::NsfwPref::from_db(&u.nsfw_pref))
            .unwrap_or(crate::db::users::NsfwPref::Exclude),
        None => crate::db::users::NsfwPref::Exclude,
    }
}

async fn add_favorite(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<UriRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    require_listing(&state, &body.uri).await?;
    let created = classifieds::add_favorite(&state.db, user_id, &body.uri).await?;
    Ok(Json(json!({ "favorited": true, "created": created })))
}

async fn remove_favorite(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<UriRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let removed = classifieds::remove_favorite(&state.db, user_id, &body.uri).await?;
    Ok(Json(json!({ "favorited": false, "removed": removed })))
}

async fn list_favorites(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let pref = listing_nsfw_pref(&state, Some(user_id)).await;
    // Favorites are browsed, not authored: ownership only rescues rows
    // under Exclude.
    let dids = match pref {
        crate::db::users::NsfwPref::Exclude => viewer_listing_dids(&state.db, user_id).await,
        _ => Vec::new(),
    };
    let rows = classifieds::list_favorites(
        &state.db,
        user_id,
        query.limit.unwrap_or(50),
        query.offset.unwrap_or(0),
    )
    .await?;
    let items: Vec<ListingView> = rows
        .into_iter()
        .filter_map(|row| {
            // `author_did` on native rows is the local `did:plc:`; federated
            // rows carry their canonical actor URL, which never matches a DID.
            let own = dids.contains(&row.author_did);
            let mut view = ListingView::from(row);
            apply_listing_nsfw_pref(&mut view, pref, own).then_some(view)
        })
        .collect();
    Ok(Json(json!({ "items": items })))
}

/// Account deletion: remove the author's listing records (linked accounts)
/// and the local index. Native repos are wiped by `purge_native_repo`, so the
/// per-record delete is only attempted for a linked Bluesky account.
pub async fn purge_author(state: &AppState, did: &str) {
    let uris = classifieds::uris_for_author(&state.db, did)
        .await
        .unwrap_or_default();
    if let Ok(accounts) = sqlx::query_as::<_, crate::db::accounts::LinkedAccountRow>(
        "SELECT * FROM linked_accounts WHERE provider = 'bluesky' AND external_id = $1 LIMIT 1",
    )
    .bind(did)
    .fetch_all(&state.db)
    .await
    {
        if let Some(acct) = accounts.into_iter().next() {
            for uri in &uris {
                if let Some((_, _, rkey)) = uri_parts(uri) {
                    let _ = crate::oauth::bluesky::repo_write(
                        &state.db,
                        &acct,
                        "com.atproto.repo.deleteRecord",
                        &json!({
                            "repo": did,
                            "collection": LISTING_NSID,
                            "rkey": rkey,
                        }),
                    )
                    .await;
                }
            }
        }
    }
    match classifieds::purge_author_listings(&state.db, did).await {
        Ok(n) => tracing::info!("[delete] purged {n} classified listing(s) for {did}"),
        Err(e) => tracing::warn!("[delete] classified purge for {did} failed: {e}"),
    }
}

#[derive(Debug, Deserialize)]
struct ListingQuery {
    uri: String,
}

#[derive(Debug, Serialize)]
struct CommentView {
    id: Uuid,
    author: String,
    body: String,
    created_at: String,
    /// Viewer owns this comment (drives the UI's delete affordance).
    mine: bool,
}

impl CommentView {
    fn from(row: classifieds::CommentRow, viewer: Option<Uuid>) -> Self {
        Self {
            id: row.id,
            author: row.author_handle.unwrap_or(row.author_did),
            body: row.body,
            created_at: row.created_at.to_rfc3339(),
            mine: viewer.is_some_and(|u| u == row.user_id),
        }
    }
}

#[derive(Debug, Serialize)]
struct ListingView {
    uri: String,
    author: String,
    /// Canonical actor URL for federated rows (AP source identity); the
    /// frontend opens this directly instead of guessing a profile route.
    #[serde(skip_serializing_if = "Option::is_none")]
    author_url: Option<String>,
    category: String,
    intent: String,
    title: String,
    description: Option<String>,
    price: Option<String>,
    currency: Option<String>,
    status: String,
    /// `bytescape` for native records; adapter name for federated rows.
    source: String,
    tags: Vec<String>,
    labels: Vec<String>,
    nsfw: bool,
    has_images: bool,
    images: Vec<String>,
    location_text: Option<String>,
    lat: Option<f64>,
    lng: Option<f64>,
    view_count: i32,
    created_at: Option<String>,
    expires_at: Option<String>,
    /// Detail-only: comment thread (None on browse cards).
    #[serde(skip_serializing_if = "Option::is_none")]
    comments: Option<Vec<CommentView>>,
    comments_count: i64,
}

impl From<ListingRow> for ListingView {
    fn from(r: ListingRow) -> Self {
        let mut images = r.image_urls.clone();
        images.extend(
            r.image_cids
                .iter()
                .enumerate()
                .map(|(i, _)| format!("/api/classifieds/image?uri={}&i={}", r.uri, i)),
        );
        let is_free = r.price_text.as_deref().is_some_and(|price| {
            price
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_matches(|c: char| !c.is_ascii_digit() && c != '.')
                .parse::<f64>()
                == Ok(0.0)
        });
        // Federated rows carry their actor URL in `author_did`; native rows
        // resolve through the profile route instead.
        let author_url = r
            .author_did
            .starts_with("http")
            .then(|| r.author_did.clone());
        Self {
            uri: r.uri,
            author: r.author_handle.unwrap_or(r.author_did),
            author_url,
            category: r.category,
            intent: r.intent,
            title: r.title,
            description: r.description,
            price: if is_free {
                Some("Free".into())
            } else {
                r.price_text
            },
            currency: if is_free { None } else { r.currency },
            status: r.status,
            source: r.source,
            tags: r.tags,
            labels: r.labels,
            nsfw: r.nsfw,
            has_images: r.has_images,
            images,
            location_text: r.location_text,
            lat: r.lat,
            lng: r.lng,
            view_count: r.view_count,
            created_at: r.record_created_at.map(|d| d.to_rfc3339()),
            expires_at: r.expires_at.map(|d| d.to_rfc3339()),
            comments: None,
            comments_count: 0,
        }
    }
}

async fn list_categories(State(state): State<AppState>) -> Result<Json<serde_json::Value>, AppError> {
    let rows = classifieds::categories(&state.db, true).await?;
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|c| {
            json!({
                "rkey": c.rkey,
                "label": c.label,
                "requires_fee": c.requires_fee,
                "fee_cents": c.fee_cents,
                "currency": c.currency,
                "price_allowed": c.price_allowed,
                "allows_offer": c.allows_offer,
                "allows_request": c.allows_request,
            })
        })
        .collect();
    Ok(Json(json!({ "items": items, "fee_mode": state.config.classified_fee_mode.as_str() })))
}

fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

async fn list_listings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<serde_json::Value>, AppError> {
    let tags = query.tags.as_deref().map(|raw| {
        raw.split(',')
            .map(|t| t.trim().to_ascii_lowercase())
            .filter(|t| !t.is_empty())
            .take(10)
            .collect::<Vec<_>>()
    });
    let (lat_min, lat_max, lng_min, lng_max) = match (query.lat, query.lng) {
        (Some(lat), Some(lng)) if lat.is_finite() && lng.is_finite() && lat.abs() <= 90.0 && lng.abs() <= 180.0 => {
            let radius = query.radius_km.unwrap_or(50.0).clamp(1.0, 500.0);
            let dlat = radius / 111.0;
            let dlng = radius / (111.0 * lat.to_radians().cos().abs().max(0.01));
            (Some(lat - dlat), Some(lat + dlat), Some(lng - dlng), Some(lng + dlng))
        }
        _ => (None, None, None, None),
    };
    let viewer_id = extract_user_id(&headers, &state.config.jwt_secret).ok();
    let pref = listing_nsfw_pref(&state, viewer_id).await;
    let include_nsfw = pref != crate::db::users::NsfwPref::Exclude;
    let sort = match query.sort.as_deref() {
        Some("price_asc") => "price_asc",
        Some("price_desc") => "price_desc",
        Some("newest") => "newest",
        _ if viewer_id.is_some() => "interests",
        _ => "newest",
    };
    let filter = classifieds::ListingFilter {
        category: non_empty(query.category),
        intent: non_empty(query.intent).map(|i| i.to_ascii_lowercase()),
        q: non_empty(query.q),
        tags: tags.filter(|t| !t.is_empty()),
        include_nsfw,
        scope: non_empty(query.scope)
            .map(|s| s.to_ascii_lowercase())
            .filter(|s| matches!(s.as_str(), "following" | "feeds" | "hashtags")),
        viewer_id,
        scope_id: non_empty(query.scope_id).map(|s| {
            let without_hash = s.trim_start_matches('#').to_ascii_lowercase();
            // Source rail ids look like `mastodon:cats` or
            // `hashtag:mastodon:cats`; listing tags are stored as `cats`.
            without_hash
                .rsplit_once(':')
                .map(|(_, tag)| tag.to_string())
                .unwrap_or(without_hash)
        }),
        min_price: query.min_price.filter(|v| v.is_finite() && *v >= 0.0),
        max_price: query.max_price.filter(|v| v.is_finite() && *v >= 0.0),
        lat_min,
        lat_max,
        lng_min,
        lng_max,
        sort: sort.into(),
        limit: query.limit.unwrap_or(30),
        offset: query.offset.unwrap_or(0),
    };
    let rows = classifieds::search(&state.db, &filter).await?;
    // SQL gates on the `nsfw` column only; `ListingView` also folds in
    // `labels`, so re-apply the preference over the final view. Ownership
    // rescues the author's own rows under Exclude.
    let dids = match (pref, viewer_id) {
        (crate::db::users::NsfwPref::Exclude, Some(uid)) => {
            viewer_listing_dids(&state.db, uid).await
        }
        _ => Vec::new(),
    };
    let items: Vec<ListingView> = rows
        .into_iter()
        .filter_map(|row| {
            let own = dids.contains(&row.author_did);
            let mut view = ListingView::from(row);
            apply_listing_nsfw_pref(&mut view, pref, own).then_some(view)
        })
        .collect();
    Ok(Json(json!({ "items": items })))
}

#[derive(Debug, Deserialize)]
struct ImageQuery {
    uri: String,
    #[serde(default)]
    i: usize,
}

/// The blob fetch target is the DID document's `#atproto_pds` service
/// endpoint, which is attacker-influenced for any firehose-indexed author.
/// Only well-known public HTTPS endpoints are fetched. This is a static
/// check — private ranges reached through DNS rebinding are out of scope
/// for this proxy.
fn is_public_https_endpoint(endpoint: &str) -> bool {
    let Ok(parsed) = url::Url::parse(endpoint) else {
        return false;
    };
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    if host.eq_ignore_ascii_case("localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.ends_with(".home")
    {
        return false;
    }
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        let blocked = match ip {
            std::net::IpAddr::V4(v4) => {
                v4.is_loopback()
                    || v4.is_private()
                    || v4.is_link_local()
                    || v4.is_unspecified()
                    || v4.is_broadcast()
            }
            std::net::IpAddr::V6(v6) => {
                v6.is_loopback() || v6.is_unspecified() || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
        if blocked {
            return false;
        }
    }
    true
}

/// Serve an AT blob image for an indexed listing. Public read; only CIDs
/// recorded on that listing are reachable, so this is not an open blob
/// proxy. The response content type is forced into the lexicon's image
/// allowlist with `nosniff`, so a hostile upstream can never smuggle active
/// content through the Bytescape origin.
async fn get_listing_image(
    State(state): State<AppState>,
    Query(query): Query<ImageQuery>,
) -> Result<Response, AppError> {
    let uri = query.uri.trim();
    // Any indexed record URI is addressable here — foreign marketplace
    // collections (openmkt, gifthood, ...) share this proxy. Reachability is
    // scoped by the DB lookup below: only CIDs recorded on that exact row.
    let well_formed = uri
        .strip_prefix("at://")
        .map(|rest| {
            let parts: Vec<&str> = rest.splitn(3, '/').collect();
            parts.len() == 3 && parts.iter().all(|p| !p.is_empty())
        })
        .unwrap_or(false);
    if !well_formed {
        return Err(AppError::BadRequest("uri must be an at:// record URI".into()));
    }
    let row: Option<(String, Vec<String>)> = sqlx::query_as(
        "SELECT author_did, image_cids FROM classified_listings WHERE uri = $1",
    )
    .bind(uri)
    .fetch_optional(&state.db)
    .await?;
    let (did, cids) = row.ok_or_else(|| AppError::NotFound("listing not found".into()))?;
    let cid = cids
        .get(query.i)
        .ok_or_else(|| AppError::NotFound("image not found".into()))?;

    let http = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(5))
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .unwrap_or_default();
    let pds = crate::oauth::bluesky::resolve_pds_endpoint(&http, &did)
        .await
        .map_err(|e| AppError::Internal(format!("could not resolve the author's PDS: {e}")))?;
    if !is_public_https_endpoint(&pds) {
        return Err(AppError::Internal("author's PDS endpoint is not usable".into()));
    }
    let upstream = http
        .get(format!(
            "{}/xrpc/com.atproto.sync.getBlob",
            pds.trim_end_matches('/')
        ))
        .query(&[("did", did.as_str()), ("cid", cid.as_str())])
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("blob fetch failed: {e}")))?;
    if !upstream.status().is_success() {
        return Err(AppError::NotFound("image not found".into()));
    }
    // Never reflect the upstream content type: only the three lexicon
    // image types are served, verbatim.
    let content_type = upstream
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .map(|v| v.trim().to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(
        content_type.as_str(),
        "image/jpeg" | "image/png" | "image/webp"
    ) {
        return Err(AppError::BadRequest("unsupported image type".into()));
    }
    // The 15 MB cap bounds memory too: the body is accumulated with a hard
    // stop, never fully buffered before the check.
    const MAX_IMAGE_BYTES: usize = 15 * 1024 * 1024;
    if upstream
        .content_length()
        .is_some_and(|len| len > MAX_IMAGE_BYTES as u64)
    {
        return Err(AppError::BadRequest("image exceeds the 15 MB limit".into()));
    }
    use futures::StreamExt;
    let mut bytes: Vec<u8> = Vec::new();
    let mut stream = upstream.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| AppError::Internal(format!("blob read failed: {e}")))?;
        if bytes.len() + chunk.len() > MAX_IMAGE_BYTES {
            return Err(AppError::BadRequest("image exceeds the 15 MB limit".into()));
        }
        bytes.extend_from_slice(&chunk);
    }
    let mut response = Response::new(Body::from(bytes));
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&content_type).unwrap_or_else(|_| HeaderValue::from_static("image/jpeg")),
    );
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=86400"),
    );
    response.headers_mut().insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    response.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("inline"),
    );
    *response.status_mut() = StatusCode::OK;
    Ok(response)
}

async fn get_listing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListingQuery>,
) -> Result<Json<ListingView>, AppError> {
    let uri = query.uri.trim();
    if !uri.starts_with("at://") && !uri.starts_with("https://") {
        return Err(AppError::BadRequest(
            "uri must be an at:// or https:// URI".into(),
        ));
    }
    let row = classifieds::find_listing(&state.db, uri)
        .await?
        .ok_or_else(|| AppError::NotFound("listing not found".into()))?;
    // Reads are the view signal; the increment is best-effort so a hot row
    // can never fail the detail request.
    let _ = sqlx::query(
        "UPDATE classified_listings SET view_count = view_count + 1 WHERE uri = $1",
    )
    .bind(uri)
    .execute(&state.db)
    .await;
    // Comment thread rides in the detail payload (bounded list + honest
    // count). Viewer is optional: signed-out detail still renders.
    let viewer = extract_user_id(&headers, &state.config.jwt_secret).ok();
    let comments = classifieds::comments_for_listing(&state.db, uri, 200).await?;
    let comments_count = classifieds::count_comments(&state.db, uri).await?;
    let author_did = row.author_did.clone();
    let mut view = ListingView::from(row);
    view.view_count += 1;
    view.comments = Some(
        comments
            .into_iter()
            .map(|c| CommentView::from(c, viewer))
            .collect(),
    );
    view.comments_count = comments_count;
    // Detail reads the row directly (no SQL NSFW gate), so enforce the
    // preference here: Exclude hides marked listings from anyone but the
    // author with a 403 (the browse surface already drops them).
    let pref = listing_nsfw_pref(&state, viewer).await;
    let own = match viewer {
        Some(uid) => viewer_listing_dids(&state.db, uid)
            .await
            .contains(&author_did),
        None => false,
    };
    if !apply_listing_nsfw_pref(&mut view, pref, own) {
        return Err(AppError::Forbidden(
            "NSFW listing hidden by your preference".into(),
        ));
    }
    Ok(Json(view))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat(rkey: &str, price: bool, offer: bool, request: bool) -> classifieds::CategoryRow {
        classifieds::CategoryRow {
            rkey: rkey.into(),
            label: rkey.into(),
            sort_order: 0,
            is_active: true,
            requires_fee: false,
            fee_cents: 0,
            currency: "USD".into(),
            price_allowed: price,
            allows_offer: offer,
            allows_request: request,
        }
    }

    fn req(category: &str, intent: &str, price: Option<&str>) -> CreateListingRequest {
        CreateListingRequest {
            title: "  Thing  ".into(),
            description: " desc ".into(),
            category: category.into(),
            intent: intent.into(),
            price: price.map(str::to_string),
            currency: None,
            tags: vec!["Music".into(), " music ".into()],
            labels: vec![],
            images: vec![],
            location: None,
        }
    }

    #[test]
    fn comment_body_is_validated() {
        assert!(validate_comment_body("").is_err());
        assert!(validate_comment_body("   ").is_err());
        assert!(validate_comment_body(&"x".repeat(2001)).is_err());
        assert_eq!(validate_comment_body("  hello\0  ").unwrap(), "hello");
        assert_eq!(validate_comment_body(&"x".repeat(2000)).unwrap().len(), 2000);
    }

    #[test]
    fn comment_delete_is_author_or_moderation() {
        let author = Uuid::new_v4();
        let other = Uuid::new_v4();
        assert!(can_delete_comment(author, Some(author), false));
        assert!(!can_delete_comment(author, Some(other), false));
        assert!(!can_delete_comment(author, None, false));
        assert!(can_delete_comment(author, Some(other), true));
        assert!(can_delete_comment(author, None, true));
    }

    #[test]
    fn parses_record_with_geo_tags_images() {
        let record = json!({
            "$type": LISTING_NSID,
            "title": " Desk ",
            "description": "oak",
            "category": "for-sale",
            "intent": "offer",
            "price": "$40",
            "tags": ["Furniture", "furniture", "wood"],
            "images": [
                { "$type": "blob", "ref": { "$link": "bafyimagecid" }, "mimeType": "image/jpeg" },
                { "url": "/uploads/media/x/desk.jpg" }
            ],
            "locations": [
                { "$type": "community.lexicon.location.geo", "latitude": "52.52", "longitude": "13.405" },
                { "$type": "community.lexicon.location.address", "name": "Berlin" }
            ],
            "createdAt": "2026-11-01T00:00:00Z",
        });
        let parsed = parse_record("at://did:plc:x/com.bytescape.exchange.listing/1", "bafy", "did:plc:x", &record)
            .expect("valid record");
        assert_eq!(parsed.title, "Desk");
        assert_eq!(parsed.tags, vec!["furniture", "wood"]);
        assert!(parsed.has_images);
        assert_eq!(parsed.image_cids, vec!["bafyimagecid"]);
        assert_eq!(parsed.image_urls, vec!["/uploads/media/x/desk.jpg"]);
        assert_eq!(parsed.lat, Some(52.52));
        assert_eq!(parsed.lng, Some(13.405));
        assert_eq!(parsed.location_text.as_deref(), Some("Berlin"));
        assert_eq!(parsed.expires_at, parsed.record_created_at + chrono::Duration::days(LISTING_LIFETIME_DAYS));
    }

    #[test]
    fn parses_self_labels_and_sets_nsfw() {
        let record = json!({
            "title": "Life drawing",
            "category": "community",
            "intent": "offer",
            "labels": { "$type": "com.atproto.label.defs#selfLabels", "values": [{ "val": "nudity" }] },
        });
        let parsed = parse_record("at://did:plc:x/com.bytescape.exchange.listing/1", "b", "did:plc:x", &record)
            .expect("valid");
        assert_eq!(parsed.labels, vec!["nudity"]);
        assert!(parsed.nsfw);
    }

    fn listing_view(nsfw: bool) -> ListingView {
        ListingView {
            uri: "at://did:plc:x/com.bytescape.exchange.listing/1".into(),
            author: "x".into(),
            author_url: None,
            category: "free".into(),
            intent: "offer".into(),
            title: "Thing".into(),
            description: None,
            price: None,
            currency: None,
            status: "active".into(),
            source: "bytescape".into(),
            tags: vec![],
            labels: if nsfw { vec!["nudity".into()] } else { vec![] },
            nsfw,
            has_images: false,
            images: vec![],
            location_text: None,
            lat: None,
            lng: None,
            view_count: 0,
            created_at: None,
            expires_at: None,
            comments: None,
            comments_count: 0,
        }
    }

    #[test]
    fn listing_nsfw_pref_matches_feed_policy() {
        use crate::db::users::NsfwPref;

        // Exclude: marked rows drop for everyone but the author.
        let mut view = listing_view(true);
        assert!(!apply_listing_nsfw_pref(&mut view, NsfwPref::Exclude, false));
        assert!(view.nsfw, "dropped row is not mutated");

        let mut view = listing_view(true);
        assert!(apply_listing_nsfw_pref(&mut view, NsfwPref::Exclude, true));
        assert!(view.nsfw, "author keeps the row still marked");

        // Exclude: unmarked rows always pass.
        let mut view = listing_view(false);
        assert!(apply_listing_nsfw_pref(&mut view, NsfwPref::Exclude, false));
        assert!(!view.nsfw);

        // Blur: marked rows pass, still marked (the web blurs them).
        let mut view = listing_view(true);
        assert!(apply_listing_nsfw_pref(&mut view, NsfwPref::Blur, false));
        assert!(view.nsfw);

        // Show: marked rows pass and are unmarked (the web renders plain).
        let mut view = listing_view(true);
        assert!(apply_listing_nsfw_pref(&mut view, NsfwPref::Show, false));
        assert!(!view.nsfw);
    }

    #[test]
    fn rejects_unknown_self_label() {
        let mut req = req("free", "offer", None);
        req.labels = vec!["gore".into()];
        assert!(validate_listing(req, &cat("free", false, true, true)).is_err());
    }

    #[test]
    fn skips_malformed_records() {
        for record in [
            json!({ "category": "free", "intent": "offer" }),
            json!({ "title": "x", "category": "free", "intent": "barter" }),
            json!({ "title": "  ", "category": "free", "intent": "offer" }),
            json!({ "title": "x", "intent": "offer" }),
        ] {
            assert!(parse_record("at://did:plc:x/com.bytescape.exchange.listing/1", "bafy", "did:plc:x", &record).is_none());
        }
    }

    #[test]
    fn trims_and_dedupes_tags() {
        let v = validate_listing(req("for-sale", "offer", Some("$5")), &cat("for-sale", true, true, true)).unwrap();
        assert_eq!(v.title, "Thing");
        assert_eq!(v.tags, vec!["music"]);
        assert_eq!(v.price.as_deref(), Some("$5"));
    }

    #[test]
    fn rejects_price_on_no_price_categories() {
        for c in ["free", "jobs", "gigs", "community", "musicians"] {
            let err = validate_listing(req(c, "offer", Some("5")), &cat(c, false, true, true));
            assert!(err.is_err(), "{c} must reject a price");
        }
    }

    #[test]
    fn iso_requires_request() {
        assert!(validate_listing(req("iso", "offer", None), &cat("iso", false, false, true)).is_err());
        assert!(validate_listing(req("iso", "request", None), &cat("iso", false, false, true)).is_ok());
    }

    #[test]
    fn housing_request_has_no_price() {
        let err = validate_listing(req("housing", "request", Some("900")), &cat("housing", true, true, true));
        assert!(err.is_err());
        assert!(validate_listing(req("housing", "offer", Some("900")), &cat("housing", true, true, true)).is_ok());
    }

    // ── Location capture + create-time geocoding (spec: classifieds) ─────

    #[test]
    fn validate_accepts_optional_location() {
        let mut r = req("for-sale", "offer", None);
        r.location = Some("  Neue Nationalgalerie,\u{0} Berlin  ".into());
        let v = validate_listing(r, &cat("for-sale", true, true, true)).expect("valid");
        assert_eq!(v.location.as_deref(), Some("Neue Nationalgalerie, Berlin"));

        let none = validate_listing(req("for-sale", "offer", None), &cat("for-sale", true, true, true))
            .expect("valid");
        assert_eq!(none.location, None, "a listing stays valid without a location");

        let mut empty = req("for-sale", "offer", None);
        empty.location = Some("   ".into());
        let v = validate_listing(empty, &cat("for-sale", true, true, true)).expect("valid");
        assert_eq!(v.location, None, "empty input normalizes to None");
    }

    #[test]
    fn validate_caps_location_at_200_chars() {
        let mut ok = req("for-sale", "offer", None);
        ok.location = Some("x".repeat(200));
        assert!(validate_listing(ok, &cat("for-sale", true, true, true)).is_ok());

        let mut too_long = req("for-sale", "offer", None);
        too_long.location = Some("x".repeat(201));
        assert!(validate_listing(too_long, &cat("for-sale", true, true, true)).is_err());
    }

    #[test]
    fn listing_location_shapes_round_trip() {
        // Geocode success: geo + named address entries — the union shape the
        // events create path writes too; parse_record reads the point and the
        // text back out for the index columns.
        let entries = listing_locations("Neue Nationalgalerie, Berlin", Some((52.516275, 13.377704)));
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0]["$type"], "community.lexicon.location.geo");
        assert_eq!(entries[0]["latitude"], "52.516275");
        assert_eq!(entries[0]["longitude"], "13.377704");
        assert_eq!(entries[1]["$type"], "community.lexicon.location.address");
        assert_eq!(entries[1]["name"], "Neue Nationalgalerie, Berlin");

        let mut record = json!({
            "$type": LISTING_NSID,
            "title": "Desk",
            "category": "for-sale",
            "intent": "offer",
            "createdAt": "2026-11-19T12:00:00Z",
        });
        record["locations"] = serde_json::Value::Array(entries);
        let parsed =
            parse_record("at://did:plc:x/com.bytescape.exchange.listing/1", "bafy", "did:plc:x", &record)
                .expect("valid record");
        assert_eq!(parsed.lat, Some(52.516275));
        assert_eq!(parsed.lng, Some(13.377704));
        assert_eq!(parsed.location_text.as_deref(), Some("Neue Nationalgalerie, Berlin"));

        // Geocode failure: text-only — created without error, null coordinates.
        let entries = listing_locations("Atlantis", None);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["$type"], "community.lexicon.location.address");
        record["locations"] = serde_json::Value::Array(entries);
        let parsed =
            parse_record("at://did:plc:x/com.bytescape.exchange.listing/1", "bafy", "did:plc:x", &record)
                .expect("valid record");
        assert_eq!((parsed.lat, parsed.lng), (None, None));
        assert_eq!(parsed.location_text.as_deref(), Some("Atlantis"));
    }

    #[tokio::test]
    async fn geocoded_listing_is_browsable_by_radius_without_geocoding() {
        // Spec: Geocode succeeds — the row carries the geocoded coordinates
        // and the existing lat/lng/radius browse parameters match it. Browse
        // never geocodes — the geocode call counter must not move.
        let Ok(url) = std::env::var("DATABASE_URL") else {
            eprintln!("DATABASE_URL unset — skipping DB integration test");
            return;
        };
        let pool = sqlx::PgPool::connect(&url).await.expect("db connect");
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let did = format!("did:plc:geobrowse{stamp}");
        let uri = format!("at://{did}/{LISTING_NSID}/r1");

        let mut record = json!({
            "$type": LISTING_NSID,
            "title": "Geo Browse Check",
            "category": "for-sale",
            "intent": "offer",
            "createdAt": "2026-11-19T12:00:00Z",
        });
        record["locations"] = serde_json::Value::Array(listing_locations(
            "Neue Nationalgalerie, Berlin",
            Some((52.516275, 13.377704)),
        ));
        index_record(&pool, &uri, "bafygeo", &did, &record, "bytescape")
            .await
            .expect("index write");

        let row = classifieds::find_listing(&pool, &uri).await.expect("query").expect("row");
        assert_eq!(row.lat, Some(52.516275));
        assert_eq!(row.lng, Some(13.377704));
        assert_eq!(
            row.geohash.as_deref(),
            Some(crate::geo::geohash(52.516275, 13.377704, 7).as_str())
        );
        assert_eq!(row.location_text.as_deref(), Some("Neue Nationalgalerie, Berlin"));

        let calls_before = crate::geo::test_hooks::geocode_calls();
        let hits = classifieds::search(
            &pool,
            &classifieds::ListingFilter {
                lat_min: Some(52.4),
                lat_max: Some(52.6),
                lng_min: Some(13.3),
                lng_max: Some(13.5),
                limit: 50,
                ..Default::default()
            },
        )
        .await
        .expect("search");
        assert!(
            hits.iter().any(|l| l.uri == uri),
            "existing lat/lng/radius browse parameters match the geocoded listing"
        );
        assert_eq!(
            crate::geo::test_hooks::geocode_calls(),
            calls_before,
            "browse/search issue zero geocoder calls"
        );

        let _ = sqlx::query("DELETE FROM classified_listings WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await;
    }
}

#[cfg(test)]
mod comment_api_tests {
    //! API-path coverage for the listing comment thread: create (signed-in
    //! only — no AT identity required), list via the detail payload, delete
    //! (author or moderation), and the owner notification. Skips loudly
    //! without DATABASE_URL, matching the rest of the DB-backed suite.

    use super::*;
    use crate::ap::testutil::{connect_pool, make_local_actor, test_state, unique};
    use axum::body::{to_bytes, Body};
    use axum::http::Request;
    use tower::ServiceExt;

    async fn call(
        app: &axum::Router,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<serde_json::Value>,
    ) -> (u16, serde_json::Value) {
        let mut req = Request::builder().method(method).uri(path).header("host", "test");
        if let Some(t) = token {
            req = req.header("Authorization", format!("Bearer {t}"));
        }
        let req = match body {
            Some(b) => req
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&b).unwrap())),
            None => req.body(Body::empty()),
        }
        .expect("request");
        let resp = app.clone().oneshot(req).await.expect("oneshot");
        let status = resp.status().as_u16();
        let bytes = to_bytes(resp.into_body(), 4 * 1024 * 1024).await.expect("body");
        let json = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
        (status, json)
    }

    /// A listing whose author DID resolves to `owner_user`, so the comment
    /// notification can route home (`user_for_did` walks the linked-account
    /// identities).
    async fn seed_listing(pool: &sqlx::PgPool, owner_user: Uuid, owner_did: &str, s: &str) -> String {
        sqlx::query(
            "INSERT INTO linked_accounts (user_id, provider, external_id, external_username, access_token) \
             VALUES ($1, 'bluesky', $2, $2, 'test') \
             ON CONFLICT (user_id, provider, external_id) DO NOTHING",
        )
        .bind(owner_user)
        .bind(owner_did)
        .execute(pool)
        .await
        .expect("linked identity");
        let uri = format!("at://{owner_did}/{LISTING_NSID}/{s}");
        let record = json!({
            "$type": LISTING_NSID,
            "title": "Comment Thread Lamp",
            "category": "for-sale",
            "intent": "offer",
            "createdAt": "2026-11-19T12:00:00Z",
        });
        index_record(pool, &uri, "bafycmt", owner_did, &record, "bytescape")
            .await
            .expect("index fixture");
        uri
    }

    async fn detail(app: &axum::Router, uri: &str, token: Option<&str>) -> serde_json::Value {
        let (status, body) = call(app, "GET", &format!("/api/classifieds/listing?uri={uri}"), token, None).await;
        assert_eq!(status, 200, "GET detail: {body}");
        body
    }

    #[tokio::test]
    async fn comment_api_create_lists_notifies_and_deletes() {
        let Some(pool) = connect_pool().await else { return };
        let Some(state) = test_state(&pool) else { return };
        let app = routes().with_state(state.clone());
        let s = unique();
        let owner = make_local_actor(&pool, &state.config.domain).await;
        let commenter = make_local_actor(&pool, &state.config.domain).await;
        let stranger = make_local_actor(&pool, &state.config.domain).await;
        let owner_did = format!("did:plc:own{s}");
        let uri = seed_listing(&pool, owner.user.id, &owner_did, &s).await;

        let token = |a: &crate::ap::testutil::TestLocalActor| {
            crate::auth::create_token(a.user.id, &a.username, &state.config.jwt_secret).expect("token")
        };
        let owner_token = token(&owner);
        let commenter_token = token(&commenter);
        let stranger_token = token(&stranger);

        // (a) create: signed-in only — the commenter has NO AT identity and
        // still comments under their local account identity.
        let (status, created) = call(
            &app,
            "POST",
            "/api/classifieds/comments",
            Some(&commenter_token),
            Some(json!({ "uri": uri, "body": "  Is this still available?\u{0}  " })),
        )
        .await;
        assert_eq!(status, 200, "create: {created}");
        let comment_id = created["id"].as_str().expect("comment id").to_string();
        assert_eq!(created["body"], "Is this still available?", "NUL-stripped + trimmed");
        assert_eq!(created["author"], commenter.username, "handle falls back to the local username");
        assert_eq!(created["mine"], true);

        // (b) auth + validation paths.
        let (status, _) = call(&app, "POST", "/api/classifieds/comments", None, Some(json!({ "uri": uri, "body": "x" }))).await;
        assert_eq!(status, 401, "anonymous create is refused");
        let (status, _) = call(&app, "POST", "/api/classifieds/comments", Some(&commenter_token), Some(json!({ "uri": uri, "body": "   " }))).await;
        assert_eq!(status, 400, "empty body is refused");
        let (status, _) = call(
            &app,
            "POST",
            "/api/classifieds/comments",
            Some(&commenter_token),
            Some(json!({ "uri": "at://did:plc:missing/com.bytescape.exchange.listing/x", "body": "x" })),
        )
        .await;
        assert_eq!(status, 404, "unknown listing is refused");

        // (c) the detail payload lists the thread with an honest total.
        let detail_json = detail(&app, &uri, Some(&owner_token)).await;
        assert_eq!(detail_json["comments_count"], 1);
        let thread = detail_json["comments"].as_array().expect("comments array");
        assert_eq!(thread.len(), 1);
        assert_eq!(thread[0]["author"], commenter.username);
        assert_eq!(thread[0]["mine"], false, "owner does not own the comment");

        // (d) owner notification: one row, typed + deduped per comment.
        let notif: Option<(String,)> = sqlx::query_as(
            "SELECT type FROM notifications WHERE user_id = $1 AND dedupe_key = $2",
        )
        .bind(owner.user.id)
        .bind(format!("listing-comment:{comment_id}"))
        .fetch_optional(&pool)
        .await
        .expect("notification query");
        assert_eq!(notif, Some(("listing_comment".to_string(),)));

        // (e) delete: stranger 403, author 200, thread count drops (soft
        // delete keeps the row for moderation history).
        let (status, _) = call(&app, "POST", "/api/classifieds/comments/delete", Some(&stranger_token), Some(json!({ "id": comment_id }))).await;
        assert_eq!(status, 403, "a stranger cannot delete the comment");
        let (status, _) = call(&app, "POST", "/api/classifieds/comments/delete", Some(&commenter_token), Some(json!({ "id": comment_id }))).await;
        assert_eq!(status, 200, "the author deletes their comment");
        let detail_json = detail(&app, &uri, Some(&owner_token)).await;
        assert_eq!(detail_json["comments_count"], 0, "soft-deleted comments leave the thread");
        assert!(detail_json["comments"].as_array().expect("comments").is_empty());
        let kept: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM classified_comments WHERE id = $1")
            .bind(Uuid::parse_str(&comment_id).expect("comment uuid"))
            .fetch_one(&pool)
            .await
            .expect("tombstone");
        assert_eq!(kept, 1, "the soft-deleted row is kept as a tombstone");

        // (f) moderation (admin token) removes someone else's comment.
        let mod_state = crate::AppState {
            config: std::sync::Arc::new(crate::config::AppConfig {
                admin_token: Some(format!("modtok-{s}")),
                ..(*state.config).clone()
            }),
            db: pool.clone(),
            og_cache: state.og_cache.clone(),
        };
        let mod_app = routes().with_state(mod_state);
        let (_, second) = call(
            &app,
            "POST",
            "/api/classifieds/comments",
            Some(&commenter_token),
            Some(json!({ "uri": uri, "body": "second" })),
        )
        .await;
        let second_id = second["id"].as_str().expect("second id");
        let (status, _) = call(
            &mod_app,
            "POST",
            "/api/classifieds/comments/delete",
            Some(&format!("modtok-{s}")),
            Some(json!({ "id": second_id })),
        )
        .await;
        assert_eq!(status, 200, "moderation deletes any comment");
        let detail_json = detail(&app, &uri, Some(&owner_token)).await;
        assert_eq!(detail_json["comments_count"], 0);

        // (g) cleanup: the thread dies with its listing (FK cascade); the
        // fixtures' users take their notifications with them.
        sqlx::query("DELETE FROM classified_listings WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("listing cleanup");
        let commenters = [owner.user.id, commenter.user.id, stranger.user.id];
        sqlx::query("DELETE FROM users WHERE id = ANY($1)")
            .bind(&commenters[..])
            .execute(&pool)
            .await
            .expect("user cleanup");
    }
}
