use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime};
use uuid::Uuid;

use crate::api::event_sources;
use crate::db;
use crate::error::AppError;
use crate::{auth, AppState};

static LAST_AP_FETCH: LazyLock<Mutex<Option<SystemTime>>> = LazyLock::new(|| Mutex::new(None));

#[derive(Debug, Deserialize)]
pub struct EventsQuery {
    status: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
    q: Option<String>,
    date_from: Option<String>,
    date_to: Option<String>,
    location: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LocationView {
    pub name: Option<String>,
    pub address: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct EventResponse {
    pub id: String,
    pub name: String,
    pub content: Option<String>,
    pub content_html: Option<String>,
    pub start_time: String,
    pub end_time: Option<String>,
    pub location: Option<LocationView>,
    pub attributed_to: String,
    pub source_url: Option<String>,
    pub picture_url: Option<String>,
    pub source: String,
    pub is_upcoming: bool,
    pub rsvp_status: Option<String>,
    pub likes_count: u32,
    pub shares_count: u32,
    pub replies_count: u32,
    pub reaction_counts: Option<HashMap<String, u32>>,
    pub user_reaction: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct EventsFeedResponse {
    pub items: Vec<EventResponse>,
    pub has_more: bool,
}

#[derive(Debug, Deserialize)]
pub struct RsvpRequest {
    status: String,
}

#[derive(Debug, Serialize)]
pub struct RsvpResponse {
    pub id: String,
    pub event_id: String,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct AuthorView {
    pub handle: String,
    pub display_name: String,
    pub avatar: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct EventCommentView {
    pub id: String,
    pub content: String,
    pub created_at: String,
    pub author: AuthorView,
}

#[derive(Debug, Deserialize)]
pub struct CommentsQuery {
    limit: Option<i64>,
    offset: Option<i64>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/events", get(list_events))
        .route("/api/events/discover", get(discover_events))
        .route("/api/events/my-rsvps", get(my_rsvps))
        .route("/api/events/{event_id}/rsvp", post(rsvp_event).delete(remove_rsvp))
        .route("/api/events/{event_id}/reaction", post(add_reaction).delete(remove_reaction))
        .route("/api/events/{event_id}/comments", get(list_comments).post(post_comment))
        .route("/api/events/{event_id}/comments/{comment_id}", delete(delete_comment))
}

fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, AppError> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;

    let claims = auth::validate_token(auth, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

fn extract_location(location: &serde_json::Value) -> LocationView {
    if let Some(name) = location.get("name").and_then(|v| v.as_str()) {
        LocationView {
            name: Some(name.to_string()),
            address: location.get("address").and_then(|v| v.as_str()).map(|s| s.to_string()),
            latitude: location.get("latitude").and_then(|v| v.as_f64()),
            longitude: location.get("longitude").and_then(|v| v.as_f64()),
        }
    } else if let Some(name) = location.as_str() {
        LocationView {
            name: Some(name.to_string()),
            address: None,
            latitude: None,
            longitude: None,
        }
    } else {
        LocationView {
            name: None,
            address: None,
            latitude: None,
            longitude: None,
        }
    }
}

fn event_to_response(
    e: &db::events::EventRow,
    now: chrono::DateTime<chrono::Utc>,
    reaction_counts: &HashMap<String, i64>,
    user_reaction: Option<String>,
    replies_count: u32,
) -> EventResponse {
    let location = e.location.as_ref().map(|l| extract_location(l));
    let total_likes: u32 = reaction_counts.values().sum::<i64>() as u32;
    let counts_map: Option<HashMap<String, u32>> = if reaction_counts.is_empty() {
        None
    } else {
        Some(reaction_counts.iter().map(|(k, v)| (k.clone(), *v as u32)).collect())
    };
    EventResponse {
        id: e.id.to_string(),
        name: e.name.clone(),
        content: e.content.clone(),
        content_html: e.content_html.clone(),
        start_time: e.start_time.to_rfc3339(),
        end_time: e.end_time.map(|t| t.to_rfc3339()),
        location,
        attributed_to: e.attributed_to.clone(),
        source_url: e.source_url.clone(),
        picture_url: e.picture_url.clone(),
        source: e.source.clone(),
        is_upcoming: e.start_time > now,
        rsvp_status: None,
        likes_count: total_likes,
        shares_count: 0,
        replies_count,
        reaction_counts: counts_map,
        user_reaction,
    }
}

async fn list_events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<EventsQuery>,
) -> Result<Json<EventsFeedResponse>, AppError> {
    let status = query.status.as_deref().unwrap_or("upcoming");
    let limit = query.limit.unwrap_or(20).min(100);
    let offset = query.offset.unwrap_or(0);

    let maybe_user_id = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(|token| auth::validate_token(token, &state.config.jwt_secret).ok())
        .and_then(|claims| Uuid::parse_str(&claims.sub).ok());

    let events = db::events::EventRow::feed(
        &state.db,
        status,
        limit,
        offset,
        query.q.as_deref(),
        query.date_from.as_deref(),
        query.date_to.as_deref(),
        query.location.as_deref(),
    )
    .await?;

    let total = db::events::EventRow::feed_count(
        &state.db,
        status,
        query.q.as_deref(),
        query.date_from.as_deref(),
        query.date_to.as_deref(),
        query.location.as_deref(),
    )
    .await?;

    let now = chrono::Utc::now();

    let event_ids: Vec<String> = events.iter().map(|e| e.id.to_string()).collect();
    let event_uuids: Vec<Uuid> = events.iter().map(|e| e.id).collect();

    let reaction_counts_map = db::reactions::ReactionRow::counts_for_posts(&state.db, &event_ids).await.unwrap_or_default();
    let user_reaction_map = if let Some(user_id) = maybe_user_id {
        db::reactions::ReactionRow::user_reactions_for_posts(&state.db, &event_ids, user_id).await.unwrap_or_default()
    } else {
        HashMap::new()
    };
    let comment_counts = db::event_comments::EventCommentRow::counts_for_events(&state.db, &event_uuids).await.unwrap_or_default();

    let items: Vec<EventResponse> = events
        .iter()
        .map(|e| {
            let counts = reaction_counts_map.get(&e.id.to_string()).cloned().unwrap_or_default();
            let user_react = user_reaction_map.get(&e.id.to_string()).cloned();
            let replies = *comment_counts.get(&e.id).unwrap_or(&0) as u32;
            event_to_response(e, now, &counts, user_react, replies)
        })
        .collect();

    let returned = items.len() as i64;
    let has_more = offset + returned < total;

    Ok(Json(EventsFeedResponse { items, has_more }))
}

async fn discover_events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<EventsQuery>,
) -> Result<Json<EventsFeedResponse>, AppError> {
    let limit = query.limit.unwrap_or(20).min(100);
    let offset = query.offset.unwrap_or(0);

    let maybe_user_id = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(|token| auth::validate_token(token, &state.config.jwt_secret).ok())
        .and_then(|claims| Uuid::parse_str(&claims.sub).ok());

    let should_fetch = {
        let last = LAST_AP_FETCH.lock().unwrap();
        last.map(|t| t.elapsed().unwrap_or_default() > Duration::from_secs(300))
            .unwrap_or(true)
    };

    if should_fetch {
        let first_user_id: Option<uuid::Uuid> =
            sqlx::query_scalar("SELECT id FROM users ORDER BY created_at ASC LIMIT 1")
                .fetch_optional(&state.db)
                .await
                .map_err(AppError::from)?;

        if let Some(user_id) = first_user_id {
            let http = reqwest::Client::builder()
                .timeout(Duration::from_secs(15))
                .build()
                .unwrap_or_default();

            for source in event_sources::get_event_sources() {
                let result = fetch_mobilizon_events(&http, &source.instance, &source.platform).await;
                match result {
                    Ok(events) => {
                        let count = events.len();
                        for ev in events {
                            let _ = db::events::EventRow::upsert(
                                &state.db,
                                &ev.ap_object_id,
                                &ev.attributed_to,
                                &ev.name,
                                ev.content.as_deref(),
                                ev.content.as_deref(),
                                ev.start_time,
                                ev.end_time,
                                ev.location,
                                ev.source_url.as_deref(),
                                ev.picture_url.as_deref(),
                                &ev.source,
                                user_id,
                            ).await;
                        }
                        if count > 0 {
                            tracing::info!("discover: fetched {} events from {}", count, source.instance);
                        }
                    }
                    Err(e) => {
                        tracing::warn!("discover: failed to fetch from {}: {}", source.instance, e);
                    }
                }
            }
        }

        *LAST_AP_FETCH.lock().unwrap() = Some(SystemTime::now());
    }

    let events = db::events::EventRow::feed(&state.db, "all", limit, offset, None, None, None, None).await?;
    let total = db::events::EventRow::feed_count(&state.db, "all", None, None, None, None).await?;
    let now = chrono::Utc::now();

    let event_ids: Vec<String> = events.iter().map(|e| e.id.to_string()).collect();
    let event_uuids: Vec<Uuid> = events.iter().map(|e| e.id).collect();

    let reaction_counts_map = db::reactions::ReactionRow::counts_for_posts(&state.db, &event_ids).await.unwrap_or_default();
    let user_reaction_map = if let Some(user_id) = maybe_user_id {
        db::reactions::ReactionRow::user_reactions_for_posts(&state.db, &event_ids, user_id).await.unwrap_or_default()
    } else {
        HashMap::new()
    };
    let comment_counts = db::event_comments::EventCommentRow::counts_for_events(&state.db, &event_uuids).await.unwrap_or_default();

    let items: Vec<EventResponse> = events
        .iter()
        .map(|e| {
            let counts = reaction_counts_map.get(&e.id.to_string()).cloned().unwrap_or_default();
            let user_react = user_reaction_map.get(&e.id.to_string()).cloned();
            let replies = *comment_counts.get(&e.id).unwrap_or(&0) as u32;
            event_to_response(e, now, &counts, user_react, replies)
        })
        .collect();

    let returned = items.len() as i64;
    let has_more = offset + returned < total;

    Ok(Json(EventsFeedResponse { items, has_more }))
}

async fn rsvp_event(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(event_id): Path<String>,
    Json(body): Json<RsvpRequest>,
) -> Result<Json<RsvpResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let event_id = Uuid::parse_str(&event_id)
        .map_err(|_| AppError::BadRequest("Invalid event ID".into()))?;

    let status = body.status.as_str();
    if !matches!(status, "going" | "maybe" | "not_going") {
        return Err(AppError::BadRequest(
            "status must be 'going', 'maybe', or 'not_going'".into(),
        ));
    }

    let rsvp = db::event_rsvps::EventRsvpRow::upsert(&state.db, user_id, event_id, status).await?;

    Ok(Json(RsvpResponse {
        id: rsvp.id.to_string(),
        event_id: rsvp.event_id.to_string(),
        status: rsvp.status,
    }))
}

async fn my_rsvps(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<EventsFeedResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let rsvps = db::event_rsvps::EventRsvpRow::list_for_user(&state.db, user_id).await?;

    let now = chrono::Utc::now();

    let event_ids: Vec<String> = rsvps.iter().map(|(_, e)| e.id.to_string()).collect();
    let event_uuids: Vec<Uuid> = rsvps.iter().map(|(_, e)| e.id).collect();

    let reaction_counts_map = db::reactions::ReactionRow::counts_for_posts(&state.db, &event_ids).await.unwrap_or_default();
    let user_reaction_map = db::reactions::ReactionRow::user_reactions_for_posts(&state.db, &event_ids, user_id).await.unwrap_or_default();
    let comment_counts = db::event_comments::EventCommentRow::counts_for_events(&state.db, &event_uuids).await.unwrap_or_default();

    let items: Vec<EventResponse> = rsvps
        .iter()
        .map(|(rsvp, event)| {
            let counts = reaction_counts_map.get(&event.id.to_string()).cloned().unwrap_or_default();
            let user_react = user_reaction_map.get(&event.id.to_string()).cloned();
            let replies = *comment_counts.get(&event.id).unwrap_or(&0) as u32;
            let mut resp = event_to_response(event, now, &counts, user_react, replies);
            resp.rsvp_status = Some(rsvp.status.clone());
            resp
        })
        .collect();

    Ok(Json(EventsFeedResponse { items, has_more: false }))
}

async fn remove_rsvp(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(event_id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let event_id = Uuid::parse_str(&event_id)
        .map_err(|_| AppError::BadRequest("Invalid event ID".into()))?;

    let deleted = db::event_rsvps::EventRsvpRow::delete(&state.db, user_id, event_id).await?;

    Ok(Json(serde_json::json!({ "deleted": deleted > 0 })))
}

async fn add_reaction(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(event_id): Path<String>,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let emoji = body.get("emoji").and_then(|v| v.as_str()).unwrap_or("❤️");

    let event_uuid = Uuid::parse_str(&event_id)
        .map_err(|_| AppError::BadRequest("Invalid event ID".into()))?;

    // Verify event exists
    sqlx::query("SELECT 1 FROM events WHERE id = $1")
        .bind(event_uuid)
        .fetch_optional(&state.db)
        .await
        .map_err(AppError::from)?
        .ok_or_else(|| AppError::NotFound("Event not found".into()))?;

    db::reactions::ReactionRow::upsert(&state.db, &event_id, user_id, emoji).await?;

    let counts = db::reactions::ReactionRow::counts_for_posts(&state.db, &[event_id.clone()]).await.unwrap_or_default();
    let user_reaction = db::reactions::ReactionRow::user_reactions_for_posts(&state.db, &[event_id.clone()], user_id).await.unwrap_or_default();

    Ok(Json(serde_json::json!({
        "reaction_counts": counts.get(&event_id).cloned(),
        "user_reaction": user_reaction.get(&event_id).cloned(),
    })))
}

async fn remove_reaction(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(event_id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let _event_uuid = Uuid::parse_str(&event_id)
        .map_err(|_| AppError::BadRequest("Invalid event ID".into()))?;

    db::reactions::ReactionRow::delete(&state.db, &event_id, user_id).await?;

    let counts = db::reactions::ReactionRow::counts_for_posts(&state.db, &[event_id.clone()]).await.unwrap_or_default();
    let user_reaction = db::reactions::ReactionRow::user_reactions_for_posts(&state.db, &[event_id.clone()], user_id).await.unwrap_or_default();

    Ok(Json(serde_json::json!({
        "reaction_counts": counts.get(&event_id).cloned(),
        "user_reaction": user_reaction.get(&event_id).cloned(),
    })))
}

async fn list_comments(
    State(state): State<AppState>,
    Path(event_id): Path<String>,
    Query(query): Query<CommentsQuery>,
) -> Result<Json<Vec<EventCommentView>>, AppError> {
    let event_uuid = Uuid::parse_str(&event_id)
        .map_err(|_| AppError::BadRequest("Invalid event ID".into()))?;

    let limit = query.limit.unwrap_or(20).min(100);
    let offset = query.offset.unwrap_or(0);

    let rows = db::event_comments::EventCommentRow::list_for_event(&state.db, event_uuid, limit, offset).await?;

    let mut comments = Vec::new();
    for row in rows {
        let author = sqlx::query_as::<_, (String, Option<String>)>(
            "SELECT username, display_name FROM users WHERE id = $1"
        )
        .bind(row.user_id)
        .fetch_one(&state.db)
        .await
        .map(|(username, display_name)| AuthorView {
            handle: username.clone(),
            display_name: display_name.unwrap_or(username),
            avatar: None,
        })
        .unwrap_or(AuthorView { handle: "unknown".into(), display_name: "Unknown".into(), avatar: None });

        comments.push(EventCommentView {
            id: row.id.to_string(),
            content: row.content,
            created_at: row.created_at.to_rfc3339(),
            author,
        });
    }

    Ok(Json(comments))
}

async fn post_comment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(event_id): Path<String>,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<EventCommentView>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let event_uuid = Uuid::parse_str(&event_id)
        .map_err(|_| AppError::BadRequest("Invalid event ID".into()))?;

    let content = body.get("content").and_then(|v| v.as_str())
        .ok_or_else(|| AppError::BadRequest("Missing content".into()))?;

    let row = db::event_comments::EventCommentRow::create(&state.db, event_uuid, user_id, content).await?;

    let author = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT username, display_name FROM users WHERE id = $1"
    )
    .bind(user_id)
    .fetch_one(&state.db)
    .await
    .map(|(username, display_name)| AuthorView {
        handle: username.clone(),
        display_name: display_name.unwrap_or(username),
        avatar: None,
    })
    .unwrap_or(AuthorView { handle: "unknown".into(), display_name: "Unknown".into(), avatar: None });

    Ok(Json(EventCommentView {
        id: row.id.to_string(),
        content: row.content,
        created_at: row.created_at.to_rfc3339(),
        author,
    }))
}

async fn delete_comment(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((_event_id, comment_id)): Path<(String, String)>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let comment_uuid = Uuid::parse_str(&comment_id)
        .map_err(|_| AppError::BadRequest("Invalid comment ID".into()))?;

    db::event_comments::EventCommentRow::delete(&state.db, comment_uuid, user_id).await?;
    Ok(Json(serde_json::json!({ "deleted": true })))
}

async fn fetch_mobilizon_events(
    http: &reqwest::Client,
    instance: &str,
    platform: &str,
) -> Result<Vec<ApEventItem>, String> {
    let url = format!("https://{}/api", instance);
    let query = serde_json::json!({
        "query": "query($term: String, $page: Int, $limit: Int) { searchEvents(term: $term, page: $page, limit: $limit) { total elements { title description uuid beginsOn endsOn physicalAddress { description } url picture { url } } } }",
        "variables": { "term": "", "page": 1, "limit": 30 }
    });

    let resp = http
        .post(&url)
        .header("Content-Type", "application/json")
        .json(&query)
        .send()
        .await
        .map_err(|e| format!("Mobilizon {} fetch failed: {}", instance, e))?;

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Mobilizon {} JSON parse failed: {}", instance, e))?;

    let elements = json["data"]["searchEvents"]["elements"]
        .as_array()
        .ok_or_else(|| format!("Mobilizon {} returned no events array", instance))?;

    let events: Vec<ApEventItem> = elements
        .iter()
        .filter_map(|el| {
            let uuid = el["uuid"].as_str()?;
            let title = el["title"].as_str().unwrap_or("Untitled Event");
            let begins = el["beginsOn"].as_str()?;
            let ends = el["endsOn"].as_str();
            let url = el["url"].as_str();
            let desc = el["description"].as_str();
            let pic = el["picture"]["url"].as_str();
            let addr = el["physicalAddress"]["description"].as_str();

            let start_time = chrono::DateTime::parse_from_rfc3339(begins)
                .ok()?
                .with_timezone(&chrono::Utc);
            let end_time = ends
                .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| dt.with_timezone(&chrono::Utc));

            let location = addr.map(|a| serde_json::json!({"name": a}));

            let attributed_to = format!("https://{}", instance);

            Some(ApEventItem {
                ap_object_id: format!("https://{}/events/{}", instance, uuid),
                attributed_to,
                name: title.to_string(),
                content: desc.map(|s| s.to_string()),
                start_time,
                end_time,
                location,
                source_url: url.map(|s| s.to_string()),
                picture_url: pic.map(|s| s.to_string()),
                source: platform.to_string(),
            })
        })
        .collect();

    Ok(events)
}

struct ApEventItem {
    ap_object_id: String,
    attributed_to: String,
    name: String,
    content: Option<String>,
    start_time: chrono::DateTime<chrono::Utc>,
    end_time: Option<chrono::DateTime<chrono::Utc>>,
    location: Option<serde_json::Value>,
    source_url: Option<String>,
    picture_url: Option<String>,
    source: String,
}
