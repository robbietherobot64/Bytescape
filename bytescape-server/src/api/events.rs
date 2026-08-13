//! Events API (FR-17, BYTES-62).
//!
//! Browse, create, and RSVP to events using the community lexicons
//! `community.lexicon.calendar.event` + `community.lexicon.calendar.rsvp`
//! (AD-01c) — interoperable with atmo.rsvp and Smoke Signal.
//!
//! Write model (AD-01 / AD-01b): the event/RSVP record is committed to the
//! author's PDS first — a signed commit for Bytescape-hosted users, or an
//! XRPC write for Bluesky-hosted users — then fast-path indexed into the
//! AppView (`events` / `event_rsvps`) for read-after-write. The firehose
//! consumer reconciles the same tables from the PDS commit (appview/lexicons).
//!
//! Endpoints:
//!   GET    /api/events              — browse (sort/search/location/cursor)
//!   GET    /api/events/{uri}        — single event detail (+ viewer RSVP)
//!   POST   /api/events              — create an event
//!   POST   /api/events/{uri}/rsvp   — set RSVP (going|interested|not_going)
//!   DELETE /api/events/{uri}/rsvp   — clear the viewer's RSVP
//!
//! Comments on events are `app.bsky.feed.post` replies to the event URI and
//! reactions reuse the feed engagement records — both served by api/feed.rs
//! (subject checks extended to accept event URIs).

use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::db::events::{EventRow, EventRsvpRow, NewEvent};
use crate::error::{AppError, AppResult};
use crate::pds::atproto_client::AtProtoClient;
use crate::AppState;

/// Canonical RSVP statuses (community.lexicon.calendar.rsvp values).
pub const RSVP_GOING: &str = "going";
pub const RSVP_INTERESTED: &str = "interested";
pub const RSVP_NOT_GOING: &str = "not_going";

/// The event record collection (community.lexicon.calendar.event).
const EVENT_COLLECTION: &str = "community.lexicon.calendar.event";
/// The RSVP record collection (community.lexicon.calendar.rsvp).
const RSVP_COLLECTION: &str = "community.lexicon.calendar.rsvp";

fn is_valid_status(status: &str) -> bool {
    matches!(status, RSVP_GOING | RSVP_INTERESTED | RSVP_NOT_GOING)
}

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
/// (same pattern as api/feed.rs `actor_did`).
async fn actor_did(state: &AppState, headers: &HeaderMap) -> String {
    viewer_did(state, headers)
        .await
        .unwrap_or_else(|| "did:web:placeholder.bytescape.social".to_string())
}

// ── Browse / detail ─────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct ListEventsParams {
    /// Sort mode: "upcoming" (default) | "past" | "all".
    pub sort: Option<String>,
    /// Free-text search across title + description (ILIKE, literal).
    pub search: Option<String>,
    /// Free-text filter across location name + address (ILIKE, literal).
    pub location: Option<String>,
    /// Cursor: RFC3339 start_time of the last event on the previous page.
    pub cursor: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: i64,
}

fn default_limit() -> i64 {
    30
}

/// A single event with author profile + RSVP counts + the viewer's RSVP.
#[derive(Debug, Serialize)]
pub struct EventEntry {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub author_handle: String,
    pub author_display_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub start_time: String,
    pub end_time: Option<String>,
    pub location: Option<serde_json::Value>,
    pub image_url: Option<String>,
    pub created_at: String,
    pub going_count: i64,
    pub interested_count: i64,
    pub not_going_count: i64,
    /// The viewer's RSVP status (going|interested|not_going), if any.
    pub viewer_rsvp: Option<String>,
}

/// Enriched event row (events + author profile + RSVP counts + viewer RSVP).
/// Column aliases in the SELECT must match these field names.
#[derive(Debug, sqlx::FromRow)]
struct EventQueryRow {
    uri: String,
    cid: String,
    author_did: String,
    author_handle: String,
    author_display_name: Option<String>,
    author_avatar_url: Option<String>,
    title: String,
    description: Option<String>,
    start_time: chrono::DateTime<chrono::Utc>,
    end_time: Option<chrono::DateTime<chrono::Utc>>,
    location: Option<serde_json::Value>,
    image_url: Option<String>,
    created_at: chrono::DateTime<chrono::Utc>,
    going_count: i64,
    interested_count: i64,
    not_going_count: i64,
    viewer_rsvp: Option<String>,
}

/// GET /api/events — browse events with filters.
pub async fn list_events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<ListEventsParams>,
) -> AppResult<Json<serde_json::Value>> {
    let sort = params
        .sort
        .as_deref()
        .unwrap_or("upcoming")
        .to_string();
    let limit = params.limit.clamp(1, 100);
    let fetch = limit + 1;
    let viewer = viewer_did(&state, &headers).await;
    let cursor_ts = params
        .cursor
        .as_deref()
        .and_then(|c| chrono::DateTime::parse_from_rfc3339(c).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc));

    let search = params.search.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty());
    let location = params.location.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty());

    let rows = match sort.as_str() {
        "past" => {
            let cursor = cursor_ts;
            sqlx::query_as::<_, EventQueryRow>(
                "SELECT e.uri AS uri, e.cid AS cid, e.author_did AS author_did,
                        COALESCE(dh.handle, e.author_did) AS author_handle,
                        pr.display_name AS author_display_name, pr.avatar_url AS author_avatar_url,
                        e.title AS title, e.description AS description, e.start_time AS start_time,
                        e.end_time AS end_time, e.location AS location, e.image_url AS image_url,
                        e.created_at AS created_at,
                        COALESCE((SELECT COUNT(*) FROM event_rsvps r WHERE r.event_uri = e.uri AND r.status = 'going'), 0)::int8 AS going_count,
                        COALESCE((SELECT COUNT(*) FROM event_rsvps r WHERE r.event_uri = e.uri AND r.status = 'interested'), 0)::int8 AS interested_count,
                        COALESCE((SELECT COUNT(*) FROM event_rsvps r WHERE r.event_uri = e.uri AND r.status = 'not_going'), 0)::int8 AS not_going_count,
                        (SELECT r.status FROM event_rsvps r WHERE r.event_uri = e.uri AND r.actor_did = $5) AS viewer_rsvp
                 FROM events e
                 LEFT JOIN appview_did_handle dh ON e.author_did = dh.did
                 LEFT JOIN appview_profiles pr ON e.author_did = pr.did
                 WHERE e.start_time < NOW()
                   AND ($1::text IS NULL OR e.title ILIKE '%' || $1 || '%' OR e.description ILIKE '%' || $1 || '%')
                   AND ($2::text IS NULL OR e.location->>'name' ILIKE '%' || $2 || '%' OR e.location->>'address' ILIKE '%' || $2 || '%')
                   AND ($3::timestamptz IS NULL OR e.start_time < $3::timestamptz)
                 ORDER BY e.start_time DESC
                 LIMIT $4",
            )
            .bind(search)
            .bind(location)
            .bind(cursor)
            .bind(fetch)
            .bind(viewer.as_deref())
            .fetch_all(&state.db)
            .await?
        }
        "all" => {
            let cursor = cursor_ts;
            sqlx::query_as::<_, EventQueryRow>(
                "SELECT e.uri AS uri, e.cid AS cid, e.author_did AS author_did,
                        COALESCE(dh.handle, e.author_did) AS author_handle,
                        pr.display_name AS author_display_name, pr.avatar_url AS author_avatar_url,
                        e.title AS title, e.description AS description, e.start_time AS start_time,
                        e.end_time AS end_time, e.location AS location, e.image_url AS image_url,
                        e.created_at AS created_at,
                        COALESCE((SELECT COUNT(*) FROM event_rsvps r WHERE r.event_uri = e.uri AND r.status = 'going'), 0)::int8 AS going_count,
                        COALESCE((SELECT COUNT(*) FROM event_rsvps r WHERE r.event_uri = e.uri AND r.status = 'interested'), 0)::int8 AS interested_count,
                        COALESCE((SELECT COUNT(*) FROM event_rsvps r WHERE r.event_uri = e.uri AND r.status = 'not_going'), 0)::int8 AS not_going_count,
                        (SELECT r.status FROM event_rsvps r WHERE r.event_uri = e.uri AND r.actor_did = $5) AS viewer_rsvp
                 FROM events e
                 LEFT JOIN appview_did_handle dh ON e.author_did = dh.did
                 LEFT JOIN appview_profiles pr ON e.author_did = pr.did
                 WHERE ($1::text IS NULL OR e.title ILIKE '%' || $1 || '%' OR e.description ILIKE '%' || $1 || '%')
                   AND ($2::text IS NULL OR e.location->>'name' ILIKE '%' || $2 || '%' OR e.location->>'address' ILIKE '%' || $2 || '%')
                   AND ($3::timestamptz IS NULL OR e.start_time > $3::timestamptz)
                 ORDER BY e.start_time ASC
                 LIMIT $4",
            )
            .bind(search)
            .bind(location)
            .bind(cursor)
            .bind(fetch)
            .bind(viewer.as_deref())
            .fetch_all(&state.db)
            .await?
        }
        _ => {
            let cursor = cursor_ts;
            sqlx::query_as::<_, EventQueryRow>(
                "SELECT e.uri AS uri, e.cid AS cid, e.author_did AS author_did,
                        COALESCE(dh.handle, e.author_did) AS author_handle,
                        pr.display_name AS author_display_name, pr.avatar_url AS author_avatar_url,
                        e.title AS title, e.description AS description, e.start_time AS start_time,
                        e.end_time AS end_time, e.location AS location, e.image_url AS image_url,
                        e.created_at AS created_at,
                        COALESCE((SELECT COUNT(*) FROM event_rsvps r WHERE r.event_uri = e.uri AND r.status = 'going'), 0)::int8 AS going_count,
                        COALESCE((SELECT COUNT(*) FROM event_rsvps r WHERE r.event_uri = e.uri AND r.status = 'interested'), 0)::int8 AS interested_count,
                        COALESCE((SELECT COUNT(*) FROM event_rsvps r WHERE r.event_uri = e.uri AND r.status = 'not_going'), 0)::int8 AS not_going_count,
                        (SELECT r.status FROM event_rsvps r WHERE r.event_uri = e.uri AND r.actor_did = $5) AS viewer_rsvp
                 FROM events e
                 LEFT JOIN appview_did_handle dh ON e.author_did = dh.did
                 LEFT JOIN appview_profiles pr ON e.author_did = pr.did
                 WHERE e.start_time >= NOW()
                   AND ($1::text IS NULL OR e.title ILIKE '%' || $1 || '%' OR e.description ILIKE '%' || $1 || '%')
                   AND ($2::text IS NULL OR e.location->>'name' ILIKE '%' || $2 || '%' OR e.location->>'address' ILIKE '%' || $2 || '%')
                   AND ($3::timestamptz IS NULL OR e.start_time > $3::timestamptz)
                 ORDER BY e.start_time ASC
                 LIMIT $4",
            )
            .bind(search)
            .bind(location)
            .bind(cursor)
            .bind(fetch)
            .bind(viewer.as_deref())
            .fetch_all(&state.db)
            .await?
        }
    };

    let has_more = rows.len() as i64 > limit;
    let events: Vec<EventEntry> = rows
        .into_iter()
        .take(limit as usize)
        .map(|r| event_entry(r))
        .collect();

    let cursor = if has_more {
        events.last().map(|e| e.start_time.clone())
    } else {
        None
    };

    Ok(Json(serde_json::json!({
        "events": events,
        "cursor": cursor,
        "sort": sort,
    })))
}

/// Map an enriched query row to the public `EventEntry` shape.
fn event_entry(r: EventQueryRow) -> EventEntry {
    EventEntry {
        uri: r.uri,
        cid: r.cid,
        author_did: r.author_did,
        author_handle: r.author_handle,
        author_display_name: r.author_display_name,
        author_avatar_url: r.author_avatar_url,
        title: r.title,
        description: r.description,
        start_time: r.start_time.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        end_time: r.end_time.map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
        location: r.location,
        image_url: r.image_url,
        created_at: r.created_at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        going_count: r.going_count,
        interested_count: r.interested_count,
        not_going_count: r.not_going_count,
        viewer_rsvp: r.viewer_rsvp,
    }
}

/// GET /api/events/{uri} — single event detail (URI is percent-encoded in
/// the path segment; axum decodes it). 404 when the event is not indexed.
pub async fn get_event(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
) -> AppResult<Json<EventEntry>> {
    let viewer = viewer_did(&state, &headers).await;
    let row: Option<EventQueryRow> = sqlx::query_as(
        "SELECT e.uri AS uri, e.cid AS cid, e.author_did AS author_did,
                COALESCE(dh.handle, e.author_did) AS author_handle,
                pr.display_name AS author_display_name, pr.avatar_url AS author_avatar_url,
                e.title AS title, e.description AS description, e.start_time AS start_time,
                e.end_time AS end_time, e.location AS location, e.image_url AS image_url,
                e.created_at AS created_at,
                COALESCE((SELECT COUNT(*) FROM event_rsvps r WHERE r.event_uri = e.uri AND r.status = 'going'), 0)::int8 AS going_count,
                COALESCE((SELECT COUNT(*) FROM event_rsvps r WHERE r.event_uri = e.uri AND r.status = 'interested'), 0)::int8 AS interested_count,
                COALESCE((SELECT COUNT(*) FROM event_rsvps r WHERE r.event_uri = e.uri AND r.status = 'not_going'), 0)::int8 AS not_going_count,
                (SELECT r.status FROM event_rsvps r WHERE r.event_uri = e.uri AND r.actor_did = $2) AS viewer_rsvp
         FROM events e
         LEFT JOIN appview_did_handle dh ON e.author_did = dh.did
         LEFT JOIN appview_profiles pr ON e.author_did = pr.did
         WHERE e.uri = $1",
    )
    .bind(&uri)
    .bind(viewer.as_deref())
    .fetch_optional(&state.db)
    .await?;

    let Some(row) = row else {
        return Err(AppError::NotFound(format!("event {uri} not found")));
    };
    Ok(Json(event_entry(row)))
}

// ── Create ─────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct LocationInput {
    pub name: Option<String>,
    pub address: Option<String>,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateEventRequest {
    pub title: String,
    pub description: Option<String>,
    /// RFC3339 start timestamp (required; must be in the future for
    /// "upcoming" events — past events allowed for import scenarios).
    pub start_time: String,
    pub end_time: Option<String>,
    pub location: Option<LocationInput>,
    /// Event image — an `/api/blobs/{cid}` URL from POST /api/media/upload
    /// (or any absolute http(s) URL).
    pub image_url: Option<String>,
}

/// POST /api/events — create a `community.lexicon.calendar.event` record.
///
/// Write model: signed commit to the user's local PDS when they are
/// Bytescape-hosted (AD-01b), then a fast-path index insert into `events`
/// for read-after-write. Bluesky-hosted / placeholder accounts fall back to
/// the direct index insert (the PDS commit still fires via the firehose when
/// the write path exists).
pub async fn create_event(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CreateEventRequest>,
) -> AppResult<Json<EventEntry>> {
    let title = req.title.trim().to_string();
    if title.is_empty() {
        return Err(AppError::BadRequest("Event title is required".into()));
    }
    if title.chars().count() > 300 {
        return Err(AppError::BadRequest("Event title is limited to 300 characters".into()));
    }
    if let Some(d) = &req.description {
        if d.chars().count() > 3000 {
            return Err(AppError::BadRequest("Event description is limited to 3000 characters".into()));
        }
    }
    let start_time = chrono::DateTime::parse_from_rfc3339(&req.start_time)
        .map_err(|_| AppError::BadRequest("start_time must be an RFC3339 timestamp".into()))?
        .with_timezone(&chrono::Utc);
    let end_time = req
        .end_time
        .as_deref()
        .map(|e| {
            chrono::DateTime::parse_from_rfc3339(e)
                .map(|dt| dt.with_timezone(&chrono::Utc))
                .map_err(|_| AppError::BadRequest("end_time must be an RFC3339 timestamp".into()))
        })
        .transpose()?;
    if let Some(end) = end_time {
        if end <= start_time {
            return Err(AppError::BadRequest("end_time must be after start_time".into()));
        }
    }

    let did = actor_did(&state, &headers).await;
    let now = chrono::Utc::now();
    let rkey = format!(
        "{}{}",
        now.timestamp_millis(),
        (now.timestamp_subsec_nanos() % 1000) as u16
    );

    let location = req
        .location
        .map(|l| {
            let mut obj = serde_json::Map::new();
            if let Some(name) = l.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
                obj.insert("name".to_string(), serde_json::json!(name));
            }
            if let Some(address) = l.address.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
                obj.insert("address".to_string(), serde_json::json!(address));
            }
            if let Some(lat) = l.lat {
                obj.insert("lat".to_string(), serde_json::json!(lat));
            }
            if let Some(lng) = l.lng {
                obj.insert("lng".to_string(), serde_json::json!(lng));
            }
            if obj.is_empty() {
                None
            } else {
                Some(serde_json::Value::Object(obj))
            }
        })
        .flatten();

    // ── Commit the community.lexicon.calendar.event record ──────────
    let record = serde_json::json!({
        "$type": EVENT_COLLECTION,
        "title": title,
        "description": req.description.as_deref().unwrap_or(""),
        "startTime": start_time.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        "endTime": end_time.map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
        "location": location.clone(),
        "image": req.image_url.as_deref().unwrap_or(""),
        "createdAt": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    });

    let (uri, cid) = match crate::api::import::build_local_client(&state.db, &did).await {
        Some(client) => {
            let result = client
                .create_record(EVENT_COLLECTION, Some(&rkey), &record)
                .await?;
            (result.uri, result.cid)
        }
        None => {
            // No local PDS (Bluesky-hosted or anonymous dev) — derive the
            // URI/CID directly; the AppView index is the source of truth.
            let uri = format!("at://{did}/{EVENT_COLLECTION}/{rkey}");
            let cid = format!("bafy{}", &rkey[..12.min(rkey.len())]);
            (uri, cid)
        }
    };

    // ── Fast-path index insert (read-after-write, AD-01) ────────────
    EventRow::upsert(
        &state.db,
        &NewEvent {
            uri: uri.clone(),
            cid: cid.clone(),
            author_did: did.clone(),
            title: title.clone(),
            description: req
                .description
                .as_deref()
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty()),
            start_time,
            end_time,
            location: location.clone(),
            image_url: req
                .image_url
                .as_deref()
                .map(|u| u.trim().to_string())
                .filter(|u| !u.is_empty()),
            created_at: now,
        },
    )
    .await?;

    // Author handle for the response (may be absent for placeholder DIDs).
    let author_handle = sqlx::query_scalar::<_, Option<String>>(
        "SELECT handle FROM appview_did_handle WHERE did = $1",
    )
    .bind(&did)
    .fetch_optional(&state.db)
    .await?
    .flatten()
    .unwrap_or_else(|| did.clone());

    Ok(Json(EventEntry {
        uri,
        cid,
        author_did: did,
        author_handle,
        author_display_name: None,
        author_avatar_url: None,
        title,
        description: req.description.as_deref().map(|d| d.trim().to_string()).filter(|d| !d.is_empty()),
        start_time: start_time.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        end_time: end_time.map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
        location: location.clone(),
        image_url: req.image_url.as_deref().map(|u| u.trim().to_string()).filter(|u| !u.is_empty()),
        created_at: now.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        going_count: 0,
        interested_count: 0,
        not_going_count: 0,
        viewer_rsvp: None,
    }))
}

// ── RSVP ────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct RsvpRequest {
    /// going | interested | not_going
    pub status: String,
}

/// POST /api/events/{uri}/rsvp — set the viewer's RSVP. Upserts the
/// `community.lexicon.calendar.rsvp` record (one per user per event) and
/// notifies the event author (`event_rsvp`, FR-25 / OQ-7).
pub async fn set_rsvp(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
    Json(req): Json<RsvpRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let status = req.status.trim().to_string();
    if !is_valid_status(&status) {
        return Err(AppError::BadRequest(format!(
            "invalid RSVP status '{status}' — expected going, interested, or not_going"
        )));
    }
    // The event must be indexed.
    let event = EventRow::find_by_uri(&state.db, &uri)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("event {uri} not found")))?;

    let actor = actor_did(&state, &headers).await;

    // A status change supersedes the previous RSVP record: remove the old
    // PDS record (one live record per user per event) so the firehose index
    // never accumulates duplicates that break the migration 013 backfill.
    let existing = EventRsvpRow::find_by_actor_event(&state.db, &actor, &uri).await?;
    if let Some(row) = &existing {
        if let Some(client) = crate::api::import::build_local_client(&state.db, &actor).await {
            let rkey = row.uri.rsplit('/').next().unwrap_or("").to_string();
            if !rkey.is_empty() {
                let _ = client.delete_record(RSVP_COLLECTION, &rkey).await;
            }
        }
    }

    let now = chrono::Utc::now();
    let rkey = format!(
        "{}{}",
        now.timestamp_millis(),
        (now.timestamp_subsec_nanos() % 1000) as u16
    );

    // ── Commit the community.lexicon.calendar.rsvp record ───────────
    let record = serde_json::json!({
        "$type": RSVP_COLLECTION,
        "event": { "uri": event.uri, "cid": event.cid },
        "status": status,
        "createdAt": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
    });

    let (rsvp_uri, rsvp_cid) = match crate::api::import::build_local_client(&state.db, &actor).await {
        Some(client) => {
            let result = client.create_record(RSVP_COLLECTION, Some(&rkey), &record).await?;
            (result.uri, result.cid)
        }
        None => {
            let uri = format!("at://{actor}/{RSVP_COLLECTION}/{rkey}");
            let cid = format!("bafy{}", &rkey[..12.min(rkey.len())]);
            (uri, cid)
        }
    };

    // ── Fast-path index upsert (read-after-write) ───────────────────
    EventRsvpRow::upsert(&state.db, &rsvp_uri, &rsvp_cid, &actor, &uri, &status, now).await?;

    // ── Notify the event author (FR-25 / OQ-7: event_rsvp) — only when
    // the status actually changed (no spam on re-tapping the same status).
    let changed = existing
        .as_ref()
        .map(|r| r.status != status)
        .unwrap_or(true);
    if changed {
        crate::api::notifications::insert_notification(
            &state,
            &event.author_did,
            crate::api::notifications::NT_EVENT_RSVP,
            &actor,
            Some(&uri),
            Some(&event.title),
        )
        .await;
    }

    let counts = rsvp_counts(&state, &uri).await;
    Ok(Json(serde_json::json!({
        "uri": rsvp_uri,
        "event_uri": uri,
        "status": status,
        "viewer_rsvp": status,
        "going_count": counts.0,
        "interested_count": counts.1,
        "not_going_count": counts.2,
    })))
}

/// DELETE /api/events/{uri}/rsvp — clear the viewer's RSVP (removes the
/// `community.lexicon.calendar.rsvp` record from the PDS + index).
pub async fn clear_rsvp(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(uri): Path<String>,
) -> AppResult<Json<serde_json::Value>> {
    let actor = actor_did(&state, &headers).await;
    let existing = EventRsvpRow::find_by_actor_event(&state.db, &actor, &uri).await?;

    if let Some(row) = existing {
        // Remove the PDS record when the actor owns a local PDS.
        if let Some(client) = crate::api::import::build_local_client(&state.db, &actor).await {
            let rkey = row.uri.rsplit('/').next().unwrap_or("").to_string();
            if !rkey.is_empty() {
                let _ = client.delete_record(RSVP_COLLECTION, &rkey).await;
            }
        }
        EventRsvpRow::delete_by_actor_event(&state.db, &actor, &uri).await?;
    }

    let counts = rsvp_counts(&state, &uri).await;
    Ok(Json(serde_json::json!({
        "event_uri": uri,
        "viewer_rsvp": null,
        "going_count": counts.0,
        "interested_count": counts.1,
        "not_going_count": counts.2,
    })))
}

/// Per-status RSVP counts for one event.
async fn rsvp_counts(state: &AppState, event_uri: &str) -> (i64, i64, i64) {
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT status, COUNT(*)::int8 FROM event_rsvps WHERE event_uri = $1 GROUP BY status",
    )
    .bind(event_uri)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();
    let mut going = 0;
    let mut interested = 0;
    let mut not_going = 0;
    for (status, count) in rows {
        match status.as_str() {
            RSVP_GOING => going = count,
            RSVP_INTERESTED => interested = count,
            RSVP_NOT_GOING => not_going = count,
            _ => {}
        }
    }
    (going, interested, not_going)
}

/// Whether a URI references an indexed event (used by the feed comment and
/// reaction handlers to accept event subjects).
pub async fn is_event_uri(state: &AppState, uri: &str) -> bool {
    let result = sqlx::query_as::<_, (bool,)>(
        "SELECT EXISTS(SELECT 1 FROM events WHERE uri = $1)",
    )
    .bind(uri)
    .fetch_one(&state.db)
    .await;
    result.map(|r| r.0).unwrap_or(false)
}
