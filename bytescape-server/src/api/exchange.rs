//! Marketplace API (FR-21, BYTES-64).
//!
//! The Exchange is a peer-to-peer listing board — Craigslist-meets-MySpace,
//! not a storefront (no checkout, no escrow, no payments). Listings are
//! `com.bytescape.exchange.listing` records on the author's PDS (AD-01,
//! AD-01c) with a derived index in the AppView for browse/filter/search.
//!
//! Write model (AD-01 / AD-01b): the listing record is committed to the
//! author's PDS first — a signed commit for Bytescape-hosted users, or an
//! XRPC write for Bluesky-hosted users — then fast-path indexed into
//! `exchange_listings` for read-after-write. The firehose consumer
//! reconciles the same table from the PDS commit (appview/lexicons.rs).
//! Status changes (sold/expired) rewrite the record with the same rkey;
//! stale active listings auto-expire after 30 days (spec §1.1).
//!
//! Endpoints:
//!   GET    /api/exchange/listings         — browse (search/category/sort/
//!                                           status/author/cursor)
//!   GET    /api/exchange/listings/{uri}   — single listing detail (+view)
//!   POST   /api/exchange/listings         — create a listing
//!   PATCH  /api/exchange/listings/{uri}   — edit a listing (owner only)
//!   POST   /api/exchange/listings/{uri}/status — set active|sold|expired
//!   DELETE /api/exchange/listings/{uri}   — delete a listing (owner only)
//!   GET    /api/exchange/categories       — seed category list

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::db::exchange::{
    expire_stale_listings, list_exchange_listings, ExchangeListingRow, NewExchangeListing,
};
use crate::error::{AppError, AppResult};
use crate::pds::atproto_client::{AtProtoClient, WriteAction, WriteRequest};
use crate::AppState;

/// The marketplace record collection (com.bytescape.exchange.listing).
const LISTING_COLLECTION: &str = "com.bytescape.exchange.listing";

/// Auto-expire period for active listings (spec §1.1).
const EXPIRE_AFTER_DAYS: i64 = 30;

pub const STATUS_ACTIVE: &str = "active";
pub const STATUS_SOLD: &str = "sold";
pub const STATUS_EXPIRED: &str = "expired";

/// Resolve the authenticated viewer's AT DID from the Bearer token.
/// Returns `None` for anonymous requests / accounts without a DID.
async fn viewer_did(state: &AppState, headers: &HeaderMap) -> Option<String> {
    let user_id = crate::api::profile::viewer_id_from_headers(state, headers)?;
    sqlx::query_scalar("SELECT did FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
}

/// The viewer's DID, or the shared placeholder for anonymous/dev calls
/// (same pattern as api/events.rs / api/feed.rs `actor_did`).
async fn actor_did(state: &AppState, headers: &HeaderMap) -> String {
    viewer_did(state, headers)
        .await
        .unwrap_or_else(|| "did:web:placeholder.bytescape.social".to_string())
}

/// Extract the rkey (last path segment) from an AT URI.
fn rkey_from_uri(uri: &str) -> Option<&str> {
    uri.rsplit('/').next().filter(|r| !r.is_empty())
}

fn is_valid_status(status: &str) -> bool {
    matches!(status, STATUS_ACTIVE | STATUS_SOLD | STATUS_EXPIRED)
}

fn default_limit() -> i64 {
    30
}

// ── Browse / detail ─────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct ListListingsParams {
    /// Free-text search across title + description (ILIKE, literal).
    pub search: Option<String>,
    /// Exact category match (e.g. "For Sale").
    pub category: Option<String>,
    /// Sort mode: "newest" (default) | "price-asc" | "price-desc" | "most-viewed".
    pub sort: Option<String>,
    /// Cursor: RFC3339 created_at of the last listing on the previous page.
    pub cursor: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: i64,
    /// Status filter: "active" (default) | "all" | "sold" | "expired".
    pub status: Option<String>,
    /// Restrict to one author's listings ("My Listings" tab sends the
    /// viewer's DID with status=all).
    pub author: Option<String>,
}

/// A single listing with author profile enrichment.
#[derive(Debug, Serialize)]
pub struct ListingEntry {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub author_handle: String,
    pub author_display_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub price: Option<String>,
    pub category: Option<String>,
    pub image_urls: Vec<String>,
    pub status: String,
    pub view_count: i32,
    pub created_at: String,
    /// Whether the authenticated viewer owns this listing.
    pub is_owner: bool,
}

async fn enrich_rows(
    state: &AppState,
    rows: Vec<ExchangeListingRow>,
    viewer: Option<&str>,
) -> Vec<ListingEntry> {
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let (handle, display_name, avatar_url) = match sqlx::query_as::<_, (Option<String>, Option<String>, Option<String>)>(
            "SELECT dh.handle, pr.display_name, pr.avatar_url
             FROM appview_did_handle dh
             LEFT JOIN appview_profiles pr ON pr.did = dh.did
             WHERE dh.did = $1",
        )
        .bind(&r.author_did)
        .fetch_optional(&state.db)
        .await
        {
            Ok(Some((h, d, a))) => (h, d, a),
            _ => (None, None, None),
        };
        out.push(ListingEntry {
            uri: r.uri,
            cid: r.cid,
            author_did: r.author_did.clone(),
            author_handle: handle.unwrap_or_else(|| r.author_did.clone()),
            author_display_name: display_name,
            author_avatar_url: avatar_url,
            title: r.title,
            description: r.description,
            price: r.price,
            category: r.category,
            image_urls: r.image_urls.unwrap_or_default(),
            status: r.status,
            view_count: r.view_count,
            created_at: r.created_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            is_owner: viewer.is_some_and(|v| v == r.author_did),
        });
    }
    out
}

/// GET /api/exchange/listings — browse listings with filters.
///
/// Active listings only by default; sold/expired are hidden from browse
/// (spec §1.1) unless explicitly requested. Stale active listings auto-expire
/// before the query so expired items never leak into the marketplace.
pub async fn list_listings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<ListListingsParams>,
) -> AppResult<Json<serde_json::Value>> {
    let limit = params.limit.clamp(1, 100);
    let fetch = limit + 1;
    let viewer = viewer_did(&state, &headers).await;
    let cursor = params
        .cursor
        .as_deref()
        .and_then(|c| chrono::DateTime::parse_from_rfc3339(c).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc));

    let search = params
        .search
        .as_deref()
        .map(|s| s.trim().replace(['%', '_'], ""))
        .filter(|s| !s.is_empty());
    let category = params
        .category
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    let sort = params
        .sort
        .as_deref()
        .unwrap_or("newest")
        .to_string();
    // Default browse = active only; "all" (My Listings) or explicit statuses
    // opt out. Invalid statuses fall back to active-only for safety.
    let status = match params.status.as_deref() {
        Some(s) if s == "all" => None,
        Some(s) if is_valid_status(s) => Some(s.to_string()),
        _ => Some(STATUS_ACTIVE.to_string()),
    };
    let author = params
        .author
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());

    // Auto-expire stale active listings (idempotent, spec §1.1).
    let _ = expire_stale_listings(&state.db, EXPIRE_AFTER_DAYS).await;

    let rows = list_exchange_listings(
        &state.db,
        search.as_deref(),
        category.as_deref(),
        status.as_deref(),
        author,
        &sort,
        cursor,
        fetch,
    )
    .await?;

    let has_more = rows.len() as i64 > limit;
    let page: Vec<ExchangeListingRow> = rows.into_iter().take(limit as usize).collect();
    let listings = enrich_rows(&state, page, viewer.as_deref()).await;

    let next_cursor = if has_more {
        listings
            .last()
            .map(|l| l.created_at.clone())
    } else {
        None
    };

    Ok(Json(serde_json::json!({
        "listings": listings,
        "cursor": next_cursor,
        "sort": sort,
    })))
}

/// GET /api/exchange/listings/{uri} — single listing detail.
///
/// Every detail view increments the listing's view counter (no dedup —
/// profile visitor counter philosophy, spec §1.2).
pub async fn get_listing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
) -> AppResult<Json<ListingEntry>> {
    let viewer = viewer_did(&state, &headers).await;

    // No view counting on the seller's own listing (editing your own card
    // shouldn't inflate your views), so fetch first, then count.
    let row: Option<ExchangeListingRow> = ExchangeListingRow::find_by_uri(&state.db, &uri).await?;
    let Some(row) = row else {
        return Err(AppError::NotFound(format!("listing {uri} not found")));
    };

    let is_owner = viewer.as_deref().is_some_and(|v| v == row.author_did);
    if !is_owner {
        ExchangeListingRow::increment_view_count(&state.db, &uri).await?;
        // Re-fetch so the response carries the post-increment count.
        let refreshed = ExchangeListingRow::find_by_uri(&state.db, &uri).await?;
        let Some(refreshed) = refreshed else {
            return Err(AppError::NotFound(format!("listing {uri} not found")));
        };
        let entry = enrich_rows(&state, vec![refreshed], viewer.as_deref())
            .await
            .into_iter()
            .next()
            .expect("enrich_rows preserves input rows");
        return Ok(Json(entry));
    }

    let entry = enrich_rows(&state, vec![row], viewer.as_deref())
        .await
        .into_iter()
        .next()
        .expect("enrich_rows preserves input rows");
    Ok(Json(entry))
}

// ── Categories ──────────────────────────────────────────────────────

/// GET /api/exchange/categories — the marketplace category seed set
/// (exchange_categories, admin-extendable).
pub async fn list_categories(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT name FROM exchange_categories ORDER BY position ASC, name ASC",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(serde_json::json!({
        "categories": rows.into_iter().map(|(n,)| n).collect::<Vec<_>>(),
    })))
}

// ── Create / update / status / delete ───────────────────────────────

#[derive(Debug, Deserialize)]
pub struct CreateListingRequest {
    pub title: String,
    pub description: Option<String>,
    /// Free-form price text — "Free", "Trade", "OBO", "$50" all valid (FR-21).
    pub price: Option<String>,
    pub category: Option<String>,
    /// Image URLs — `/api/blobs/{cid}` from POST /api/media/upload, or any
    /// absolute http(s) URL. Max 4.
    pub image_urls: Option<Vec<String>>,
}

fn validate_listing_fields(
    title: &str,
    description: Option<&str>,
    price: Option<&str>,
    category: Option<&str>,
    image_urls: Option<&[String]>,
) -> AppResult<()> {
    if title.trim().is_empty() {
        return Err(AppError::BadRequest("Listing title is required".into()));
    }
    if title.trim().chars().count() > 200 {
        return Err(AppError::BadRequest("Listing title is limited to 200 characters".into()));
    }
    if let Some(d) = description {
        if d.chars().count() > 3000 {
            return Err(AppError::BadRequest("Listing description is limited to 3000 characters".into()));
        }
    }
    if let Some(p) = price {
        if p.chars().count() > 100 {
            return Err(AppError::BadRequest("Listing price is limited to 100 characters".into()));
        }
    }
    if let Some(c) = category {
        if c.chars().count() > 100 {
            return Err(AppError::BadRequest("Listing category is limited to 100 characters".into()));
        }
    }
    if let Some(imgs) = image_urls {
        if imgs.len() > 4 {
            return Err(AppError::BadRequest("A listing can have at most 4 images".into()));
        }
        for u in imgs {
            if u.chars().count() > 2000 || !(u.starts_with("http://")
                || u.starts_with("https://")
                || u.starts_with("/api/blobs/"))
            {
                return Err(AppError::BadRequest(
                    "Image URLs must be http(s) or /api/blobs/ URLs".into(),
                ));
            }
        }
    }
    Ok(())
}

/// Build the `com.bytescape.exchange.listing` record value.
fn listing_record(
    title: &str,
    description: Option<&str>,
    price: Option<&str>,
    category: Option<&str>,
    image_urls: Option<&[String]>,
    status: &str,
    created_at: chrono::DateTime<chrono::Utc>,
) -> serde_json::Value {
    serde_json::json!({
        "$type": LISTING_COLLECTION,
        "title": title,
        "description": description.unwrap_or(""),
        "price": price.unwrap_or(""),
        "category": category.unwrap_or(""),
        "images": image_urls.unwrap_or(&[]),
        "status": status,
        "createdAt": created_at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    })
}

/// POST /api/exchange/listings — create a listing record on the author's PDS.
///
/// Write model: signed commit to the user's local PDS when Bytescape-hosted
/// (AD-01b), then a fast-path index insert for read-after-write. Bluesky-
/// hosted / placeholder accounts fall back to the direct index insert.
pub async fn create_listing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateListingRequest>,
) -> AppResult<Json<ListingEntry>> {
    let title = req.title.trim().to_string();
    let description = req
        .description
        .as_deref()
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty());
    let price = req
        .price
        .as_deref()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty());
    let category = req
        .category
        .as_deref()
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty());
    let image_urls = req
        .image_urls
        .map(|imgs| {
            imgs.into_iter()
                .map(|u| u.trim().to_string())
                .filter(|u| !u.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|imgs| !imgs.is_empty());

    validate_listing_fields(&title, description.as_deref(), price.as_deref(), category.as_deref(), image_urls.as_deref())?;

    let did = actor_did(&state, &headers).await;
    let now = chrono::Utc::now();
    let rkey = format!(
        "{}{}",
        now.timestamp_millis(),
        (now.timestamp_subsec_nanos() % 1000) as u16
    );

    let record = listing_record(
        &title,
        description.as_deref(),
        price.as_deref(),
        category.as_deref(),
        image_urls.as_deref(),
        STATUS_ACTIVE,
        now,
    );

    let (uri, cid) = match crate::api::import::build_local_client(&state.db, &did).await {
        Some(client) => {
            let result = client.create_record(LISTING_COLLECTION, Some(&rkey), &record).await?;
            (result.uri, result.cid)
        }
        None => {
            // No local PDS (Bluesky-hosted or anonymous dev) — derive the
            // URI/CID directly; the AppView index is the source of truth.
            let uri = format!("at://{did}/{LISTING_COLLECTION}/{rkey}");
            let cid = format!("bafy{}", &rkey[..12.min(rkey.len())]);
            (uri, cid)
        }
    };

    // ── Fast-path index insert (read-after-write, AD-01) ────────────
    ExchangeListingRow::upsert(
        &state.db,
        &NewExchangeListing {
            uri: uri.clone(),
            cid: cid.clone(),
            author_did: did.clone(),
            title: title.clone(),
            description: description.clone(),
            price: price.clone(),
            category: category.clone(),
            image_urls: image_urls.clone(),
            status: STATUS_ACTIVE.to_string(),
            created_at: now,
        },
    )
    .await?;

    let row = ExchangeListingRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::Internal("listing index insert failed".into()))?;
    let entry = enrich_rows(&state, vec![row], Some(&did))
        .await
        .into_iter()
        .next()
        .expect("enrich_rows preserves input rows");
    Ok(Json(entry))
}

/// POST /api/exchange/listings/{uri}/status — set active|sold|expired.
///
/// Owner only. The status is written back to the PDS record (same rkey) so
/// the firehose reconcile keeps the index in sync, then the index row is
/// updated for read-after-write.
pub async fn set_listing_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
    Json(req): Json<serde_json::Value>,
) -> AppResult<Json<ListingEntry>> {
    let status = req
        .get("status")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !is_valid_status(&status) {
        return Err(AppError::BadRequest(format!(
            "invalid listing status '{status}' — expected active, sold, or expired"
        )));
    }

    let did = actor_did(&state, &headers).await;
    let row = ExchangeListingRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("listing {uri} not found")))?;
    if row.author_did != did {
        return Err(AppError::Forbidden("only the listing owner can change its status".into()));
    }

    // Rewrite the PDS record (same rkey) when a write path exists.
    if let Some(rkey) = rkey_from_uri(&uri) {
        if let Some(client) = crate::api::import::build_local_client(&state.db, &did).await {
            let record = listing_record(
                &row.title,
                row.description.as_deref(),
                row.price.as_deref(),
                row.category.as_deref(),
                row.image_urls.as_deref(),
                &status,
                row.created_at,
            );
            client
                .apply_writes(vec![WriteRequest {
                    collection: LISTING_COLLECTION.to_string(),
                    rkey: Some(rkey.to_string()),
                    action: WriteAction::Update,
                    record: Some(record),
                }])
                .await?;
        }
    }

    ExchangeListingRow::set_status(&state.db, &uri, &status).await?;

    let row = ExchangeListingRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("listing {uri} not found")))?;
    let entry = enrich_rows(&state, vec![row], Some(&did))
        .await
        .into_iter()
        .next()
        .expect("enrich_rows preserves input rows");
    Ok(Json(entry))
}

/// PATCH /api/exchange/listings/{uri} — edit a listing's mutable fields.
/// Owner only. Field semantics match creation.
pub async fn update_listing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
    Json(req): Json<CreateListingRequest>,
) -> AppResult<Json<ListingEntry>> {
    let title = req.title.trim().to_string();
    let description = req
        .description
        .as_deref()
        .map(|d| d.trim().to_string())
        .filter(|d| !d.is_empty());
    let price = req
        .price
        .as_deref()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty());
    let category = req
        .category
        .as_deref()
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty());
    let image_urls = req
        .image_urls
        .map(|imgs| {
            imgs.into_iter()
                .map(|u| u.trim().to_string())
                .filter(|u| !u.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|imgs| !imgs.is_empty());

    validate_listing_fields(&title, description.as_deref(), price.as_deref(), category.as_deref(), image_urls.as_deref())?;

    let did = actor_did(&state, &headers).await;
    let row = ExchangeListingRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("listing {uri} not found")))?;
    if row.author_did != did {
        return Err(AppError::Forbidden("only the listing owner can edit it".into()));
    }

    // Rewrite the PDS record (same rkey) when a write path exists.
    if let Some(rkey) = rkey_from_uri(&uri) {
        if let Some(client) = crate::api::import::build_local_client(&state.db, &did).await {
            let record = listing_record(
                &title,
                description.as_deref(),
                price.as_deref(),
                category.as_deref(),
                image_urls.as_deref(),
                &row.status,
                row.created_at,
            );
            client
                .apply_writes(vec![WriteRequest {
                    collection: LISTING_COLLECTION.to_string(),
                    rkey: Some(rkey.to_string()),
                    action: WriteAction::Update,
                    record: Some(record),
                }])
                .await?;
        }
    }

    ExchangeListingRow::update_fields(
        &state.db,
        &uri,
        &title,
        description.as_deref(),
        price.as_deref(),
        category.as_deref(),
        image_urls.as_deref(),
    )
    .await?;

    let row = ExchangeListingRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("listing {uri} not found")))?;
    let entry = enrich_rows(&state, vec![row], Some(&did))
        .await
        .into_iter()
        .next()
        .expect("enrich_rows preserves input rows");
    Ok(Json(entry))
}

/// DELETE /api/exchange/listings/{uri} — delete a listing. Owner only.
/// Removes the PDS record (when a write path exists) and the index row.
pub async fn delete_listing(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let did = actor_did(&state, &headers).await;
    let row = ExchangeListingRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("listing {uri} not found")))?;
    if row.author_did != did {
        return Err(AppError::Forbidden("only the listing owner can delete it".into()));
    }

    if let Some(rkey) = rkey_from_uri(&uri) {
        if let Some(client) = crate::api::import::build_local_client(&state.db, &did).await {
            client.delete_record(LISTING_COLLECTION, rkey).await?;
        }
    }

    ExchangeListingRow::delete_by_uri(&state.db, &uri).await?;

    Ok(Json(serde_json::json!({ "deleted": uri })))
}
