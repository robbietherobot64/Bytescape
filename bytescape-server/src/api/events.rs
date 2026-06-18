use axum::{
    extract::{Multipart, Path, Query, State},
    http::HeaderMap,
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime};
use uuid::Uuid;

use sqlx::PgPool;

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

#[derive(Debug, Deserialize)]
pub struct CreateEventRequest {
    name: String,
    content: Option<String>,
    start_time: String,
    end_time: Option<String>,
    location: Option<String>,
    picture_url: Option<String>,
    visibility: Option<String>,
    links: Option<String>,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/events", get(list_events).post(create_event))
        .route("/api/events/upload-image", post(upload_event_image))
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
    let location = e.location.as_ref().map(extract_location);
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

async fn create_event(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateEventRequest>,
) -> Result<Json<EventResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let start_time = chrono::DateTime::parse_from_rfc3339(&body.start_time)
        .map(|dt| dt.with_timezone(&chrono::Utc))
        .map_err(|_| AppError::BadRequest("Invalid start_time format (use RFC3339)".into()))?;

    let end_time = body.end_time
        .as_deref()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc));

    let event_uuid = uuid::Uuid::new_v4();
    let actor = db::actors::ActorRow::find_by_user_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("No AP actor for user".into()))?;

    let location_json = body.location.clone().map(|s| serde_json::json!({"name": s}));

    let ap_object_id = format!("https://{}/events/{}", state.config.domain, event_uuid);
    let attributed_to = format!("https://{}/@{}", state.config.domain, actor.username);

    let row = db::events::EventRow::upsert(
        &state.db,
        &ap_object_id,
        &attributed_to,
        &body.name,
        body.content.as_deref(),
        body.content.as_deref(),
        start_time,
        end_time,
        location_json.clone(),
        None, // source_url
        body.picture_url.as_deref(),
        "bytescape",
        user_id,
    ).await.map_err(AppError::from)?;

    // Build AP Create(Event) activity and enqueue delivery to followers
    let event_json = serde_json::json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "type": "Event",
        "id": ap_object_id,
        "attributedTo": attributed_to,
        "name": body.name,
        "content": body.content.unwrap_or_default(),
        "startTime": start_time.to_rfc3339(),
        "endTime": end_time.map(|t| t.to_rfc3339()),
        "location": location_json,
        "image": body.picture_url.clone().map(|u| serde_json::json!({"url": u, "type": "Image"})),
    });

    let create_activity = serde_json::json!({
        "type": "Create",
        "actor": attributed_to,
        "object": event_json,
        "to": ["https://www.w3.org/ns/activitystreams#Public"],
        "cc": [format!("https://{}/@{}/followers", state.config.domain, actor.username)],
        "published": chrono::Utc::now().to_rfc3339(),
    });

    // Enqueue delivery to each follower's inbox
    if let Ok(followers) = db::followers::FollowerRow::list_by_user(&state.db, user_id).await {
        for f in followers {
            if f.inbox_url.is_empty() { continue; }
            let _ = db::delivery::DeliveryRow::enqueue(
                &state.db, user_id, &create_activity, &f.inbox_url,
            ).await;
        }
    }

    let now = chrono::Utc::now();
    let resp = event_to_response(&row, now, &HashMap::new(), None, 0);
    Ok(Json(resp))
}

async fn upload_event_image(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<serde_json::Value>, AppError> {
    let _user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let url = crate::api::profile::handle_image_upload(&state, &mut multipart, "events", 10 * 1024 * 1024).await?;
    Ok(Json(serde_json::json!({"url": url})))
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
        let last = LAST_AP_FETCH.lock().map_err(|e| AppError::LockPoisoned(e.to_string()))?;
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
                match source.platform.as_str() {
                    "mobilizon" => {
                        let result = fetch_mobilizon_events(&http, &source.instance, &source.platform).await;
                        match result {
                            Ok(events) => {
                                let count = events.len();
                                for ev in events { insert_event(&state.db, &ev, user_id).await; }
                                if count > 0 { tracing::info!("discover: fetched {} events from {} ({})", count, source.instance, source.platform); }
                            }
                            Err(e) => { tracing::warn!("discover: failed to fetch from {}: {}", source.instance, e); }
                        }
                    }
                    "gancio" => {
                        if let Some(actor) = &source.actor_url {
                            let result = fetch_ap_outbox_events(&http, actor, &source.instance, "gancio").await;
                            match result {
                                Ok(events) => {
                                    let count = events.len();
                                    for ev in events { insert_event(&state.db, &ev, user_id).await; }
                                    if count > 0 { tracing::info!("discover: fetched {} events from {} (gancio)", count, source.instance); }
                                }
                                Err(e) => { tracing::warn!("discover: failed to fetch outbox from {}: {}", source.instance, e); }
                            }
                        }
                    }
                    "mastodon" => {
                        let result = fetch_mastodon_events(&http, &source.instance, &source.platform).await;
                        match result {
                            Ok(events) => {
                                let count = events.len();
                                for ev in events { insert_event(&state.db, &ev, user_id).await; }
                                if count > 0 { tracing::info!("discover: fetched {} events from {} (mastodon)", count, source.instance); }
                            }
                            Err(e) => { tracing::warn!("discover: failed to fetch from {}: {}", source.instance, e); }
                        }
                    }
                    _ => {}
                }
            }
        }

        *LAST_AP_FETCH.lock().map_err(|e| AppError::LockPoisoned(e.to_string()))? = Some(SystemTime::now());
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

    let counts = db::reactions::ReactionRow::counts_for_posts(&state.db, std::slice::from_ref(&event_id)).await.unwrap_or_default();
    let user_reaction = db::reactions::ReactionRow::user_reactions_for_posts(&state.db, std::slice::from_ref(&event_id), user_id).await.unwrap_or_default();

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

    let counts = db::reactions::ReactionRow::counts_for_posts(&state.db, std::slice::from_ref(&event_id)).await.unwrap_or_default();
    let user_reaction = db::reactions::ReactionRow::user_reactions_for_posts(&state.db, std::slice::from_ref(&event_id), user_id).await.unwrap_or_default();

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

async fn insert_event(pool: &PgPool, ev: &ApEventItem, user_id: Uuid) {
    let _ = db::events::EventRow::upsert(
        pool,
        &ev.ap_object_id,
        &ev.attributed_to,
        &ev.name,
        ev.content.as_deref(),
        ev.content.as_deref(),
        ev.start_time,
        ev.end_time,
        ev.location.clone(),
        ev.source_url.as_deref(),
        ev.picture_url.as_deref(),
        &ev.source,
        user_id,
    ).await;
}

/// Fetch events from an ActivityPub outbox (e.g. Gancio, Mobilizon).
/// Parses OrderedCollectionPage, extracts Create(Event) activities.
async fn fetch_ap_outbox_events(
    http: &reqwest::Client,
    actor_url: &str,
    instance: &str,
    source: &str,
) -> Result<Vec<ApEventItem>, String> {
    let outbox_url = format!("{}/outbox?page=1", actor_url.trim_end_matches('/'));
    let resp = http
        .get(&outbox_url)
        .header("Accept", "application/activity+json")
        .send()
        .await
        .map_err(|e| format!("HTTP error: {}", e))?;

    let page: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("JSON parse error: {}", e))?;

    let items = page["orderedItems"]
        .as_array()
        .ok_or_else(|| "No orderedItems in outbox page".to_string())?;

    let mut events = Vec::new();
    for item in items {
        if item["type"].as_str() != Some("Create") {
            continue;
        }
        let obj = &item["object"];
        if obj["type"].as_str() != Some("Event") {
            continue;
        }

        let name = obj["name"].as_str().unwrap_or("Untitled Event");
        let content = obj["content"].as_str();
        let object_id = obj["id"].as_str().unwrap_or("");
        let attributed_to = obj["attributedTo"].as_str().unwrap_or(actor_url);

        let start_time = obj["startTime"].as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&chrono::Utc))
            .unwrap_or_else(chrono::Utc::now);

        let end_time = obj["endTime"].as_str()
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| dt.with_timezone(&chrono::Utc));

        let location = obj["location"].as_object().map(|loc| {
            let name = loc.get("name").and_then(|v| v.as_str());
            let addr = loc.get("address").and_then(|v| v.as_str()).or(
                loc.get("streetAddress").and_then(|v| v.as_str())
            );
            serde_json::json!({"name": name.unwrap_or(""), "address": addr.unwrap_or("")})
        }).or_else(|| {
            obj["location"].as_str().map(|s| serde_json::json!({"name": s}))
        });

        let picture_url = obj["image"].get("url").and_then(|v| v.as_str())
            .or_else(|| obj["image"].as_str())
            .or_else(|| obj["icon"].get("url").and_then(|v| v.as_str()))
            .map(|s| {
                if s.starts_with("http") { s.to_string() }
                else { format!("https://{}/media/{}", instance, s.trim_start_matches('/')) }
            });

        let source_url = obj["url"].as_str()
            .or_else(|| obj["id"].as_str())
            .map(|s| s.to_string());

        if object_id.is_empty() { continue; }

        events.push(ApEventItem {
            ap_object_id: object_id.to_string(),
            attributed_to: attributed_to.to_string(),
            name: name.to_string(),
            content: content.map(|s| s.to_string()),
            start_time,
            end_time,
            location,
            source_url,
            picture_url,
            source: source.to_string(),
        });
    }

    Ok(events)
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

    let mut events: Vec<ApEventItem> = elements
        .iter()
        .filter_map(|el| {
            let uuid = el["uuid"].as_str()?;
            let title = el["title"].as_str().unwrap_or("Untitled Event");
            let begins = el["beginsOn"].as_str()?;
            let ends = el["endsOn"].as_str();
            let url = el["url"].as_str();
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
                content: None,
                start_time,
                end_time,
                location,
                source_url: url.map(|s| s.to_string()),
                picture_url: pic.map(|s| s.to_string()),
                source: platform.to_string(),
            })
        })
        .collect();

    // Fetch individual event descriptions in a single batch query using GraphQL aliases
    // (searchEvents returns EventSearchResult, which lacks description)
    if !events.is_empty() {
        let mut aliases = String::new();
        let mut uuid_map: Vec<(usize, String)> = Vec::new();
        for (i, evt) in events.iter().enumerate() {
            let uuid = evt.ap_object_id.rsplit('/').next().unwrap_or(&evt.ap_object_id).to_string();
            aliases.push_str(&format!("e{}: event(uuid: \"{}\") {{ description }}\n", i, uuid));
            uuid_map.push((i, uuid));
        }
        let batch_query = serde_json::json!({
            "query": format!("query {{ {} }}", aliases),
        });
        tracing::debug!("mobilizon batch query: {}", batch_query["query"]);

        let url = format!("https://{}/api", instance);
        match http.post(&url)
            .header("Content-Type", "application/json")
            .json(&batch_query)
            .send()
            .await
        {
            Ok(resp) => {
                let status = resp.status();
                if !status.is_success() {
                    tracing::warn!("fetch_mobilizon: batch query HTTP {}", status);
                    return Ok(events);
                }
                match resp.json::<serde_json::Value>().await {
                    Ok(json) => {
                        if let Some(errors) = json.get("errors") {
                            tracing::warn!("fetch_mobilizon: GraphQL errors in batch: {:?}", errors);
                        }
                        if let Some(data) = json.get("data").and_then(|d| d.as_object()) {
                            let mut filled = 0;
                            for (i, _uuid) in &uuid_map {
                                let key = format!("e{}", i);
                                if let Some(desc) = data.get(&key).and_then(|d| d.get("description")).and_then(|v| v.as_str()) {
                                    events[*i].content = Some(desc.to_string());
                                    filled += 1;
                                }
                            }
                            tracing::info!("fetch_mobilizon: filled {}/{} descriptions", filled, uuid_map.len());
                        }
                    }
                    Err(e) => {
                        tracing::warn!("fetch_mobilizon: batch description parse failed: {}", e);
                    }
                }
            }
            Err(e) => {
                tracing::warn!("fetch_mobilizon: batch description fetch failed: {}", e);
            }
        }
    }

    Ok(events)
}

async fn fetch_mastodon_events(
    http: &reqwest::Client,
    instance: &str,
    source: &str,
) -> Result<Vec<ApEventItem>, String> {
    // Search Mastodon public timeline for posts with #event or Event type activity
    // Mastodon doesn't have a native event object type, so we use hashtag search
    let url = format!("https://{}/api/v1/timelines/tag/event?limit=40", instance);
    let resp = http
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("Mastodon {} fetch failed: {}", instance, e))?;

    if !resp.status().is_success() {
        return Err(format!("Mastodon {} returned {}", instance, resp.status()));
    }

    let posts: Vec<serde_json::Value> = resp.json().await
        .map_err(|e| format!("Mastodon {} JSON parse failed: {}", instance, e))?;

    let mut events = Vec::new();
    for post in &posts {
        let id = post["id"].as_str().unwrap_or("");
        let uri = post["uri"].as_str().unwrap_or(id);
        let content = post["content"].as_str().unwrap_or("").to_string();
        let account = &post["account"];
        let username = account["acct"].as_str().unwrap_or("unknown");
        let created = post["created_at"].as_str().unwrap_or("");

        let start_time = chrono::DateTime::parse_from_rfc3339(created)
            .ok()
            .map(|dt| dt.with_timezone(&chrono::Utc))
            .unwrap_or_else(chrono::Utc::now);

        let _tags: Vec<String> = post["tags"].as_array()
            .map(|arr| arr.iter().filter_map(|t| t["name"].as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();

        events.push(ApEventItem {
            ap_object_id: uri.to_string(),
            attributed_to: format!("https://{}/@{}", instance, username),
            name: format!("Post by @{}", username),
            content: Some(content),
            start_time,
            end_time: None,
            location: None,
            source_url: Some(post["url"].as_str().unwrap_or(uri).to_string()),
            picture_url: post["media_attachments"].as_array()
                .and_then(|arr| arr.first())
                .and_then(|m| m["url"].as_str())
                .map(|s| s.to_string()),
            source: source.to_string(),
        });
    }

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
