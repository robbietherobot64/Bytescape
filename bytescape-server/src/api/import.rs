use axum::{
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::HeaderMap,
    response::sse::{Event, KeepAlive, Sse},
    routing::{get, post},
    Json, Router,
};
use futures::stream::StreamExt;
use serde::Serialize;
use std::convert::Infallible;
use std::io::Read;
use tokio::io::AsyncWriteExt;
use tokio_stream::wrappers::UnboundedReceiverStream;
use uuid::Uuid;

use crate::{auth, db, error::AppError, AppState};
use sqlx::Row;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/import", post(unified_import))
        .route("/api/import/stream", post(unified_import_stream))
        .route("/api/import/{session_id}/social-graph", get(social_graph_handler))
        .layer(DefaultBodyLimit::disable())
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

#[derive(Serialize)]
struct ImportResponse {
    imported: usize,
    session_id: String,
    source: String,
    errors: Vec<String>,
}

async fn unified_import(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<ImportResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let temp_path = format!("/tmp/bytescape_import_{}.zip", Uuid::new_v4());
    let mut temp_file = tokio::fs::File::create(&temp_path).await
        .map_err(|e| AppError::Internal(format!("Failed to create temp file: {}", e)))?;

    let mut found_field = false;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart error: {}", e)))?
    {
        if field.name() == Some("file") {
            found_field = true;
            while let Some(chunk) = field
                .chunk()
                .await
                .map_err(|e| AppError::BadRequest(format!("Stream error: {}", e)))?
            {
                temp_file.write_all(&chunk).await
                    .map_err(|e| AppError::Internal(format!("Write error: {}", e)))?;
            }
            break;
        }
    }

    if !found_field {
        tokio::fs::remove_file(&temp_path).await.ok();
        return Err(AppError::BadRequest("No file provided".into()));
    }

    // Flush temp file to disk before handing off to sync reader
    temp_file.sync_all().await
        .map_err(|e| AppError::Internal(format!("Failed to flush temp file: {}", e)))?;

    // Detect source by peeking at ZIP contents
    let source = {
        let std_file = std::fs::File::open(&temp_path)
            .map_err(|e| AppError::BadRequest(format!("Failed to open file: {}", e)))?;
        let mut archive = zip::ZipArchive::new(std_file)
            .map_err(|e| AppError::BadRequest(format!("Invalid ZIP: {}", e)))?;

        let mut detected = String::new();
        let len = archive.len();
        for i in 0..len {
            if let Ok(entry) = archive.by_index(i) {
                let name = entry.name();
                // Facebook exports: root dir is user-specific, content is under .../posts/, .../posts_and_comments/
                if name.contains("/posts/") || name.contains("/posts_and_comments/") || name.contains("your_facebook_activity/") || name.contains("your_posts.html") || name.contains("your_posts_1.html") {
                    detected = "facebook".to_string();
                    break;
                } else if name.contains("your_instagram_activity/") || name.contains("/content/posts_") || name.contains("/media/") {
                    detected = "instagram".to_string();
                    break;
                } else if name.contains("your_threads_activity/") || name.contains("threads_activity/") || name.contains("/threads_posts/") {
                    detected = "threads".to_string();
                    break;
                }
            }
        }
        detected
    };

    if source.is_empty() {
        tokio::fs::remove_file(&temp_path).await.ok();
        return Err(AppError::BadRequest("Could not detect archive source. Expected Facebook, Instagram, or Threads ZIP.".into()));
    }

    // Delegate to the appropriate handler
    let result = match source.as_str() {
        "facebook" => {
            crate::api::import_facebook::import_facebook_archive_from_path(
                &state, user_id, &temp_path).await
        }
        "instagram" => {
            crate::api::import_instagram::import_instagram_archive_from_path(
                &state, user_id, &temp_path).await
        }
        "threads" => {
            // Threads uses the same parser as Instagram (both Meta JSON format)
            crate::api::import_instagram::import_instagram_archive_from_path(
                &state, user_id, &temp_path).await
        }
        _ => {
            tokio::fs::remove_file(&temp_path).await.ok();
            return Err(AppError::BadRequest(format!("Unsupported source: {}", source)));
        }
    };

    tokio::fs::remove_file(&temp_path).await.ok();

    match result {
        Ok((imported, session_id, errors)) => {
            Ok(Json(ImportResponse {
                imported,
                session_id,
                source,
                errors,
            }))
        }
        Err(e) => Err(e),
    }
}

async fn unified_import_stream(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<
    Sse<impl futures::Stream<Item = Result<Event, Infallible>> + Send + 'static>,
    AppError,
> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let temp_path = format!("/tmp/bytescape_import_{}.zip", Uuid::new_v4());
    let mut temp_file = tokio::fs::File::create(&temp_path)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to create temp file: {}", e)))?;

    let mut found_field = false;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart error: {}", e)))?
    {
        if field.name() == Some("file") {
            found_field = true;
            while let Some(chunk) = field
                .chunk()
                .await
                .map_err(|e| AppError::BadRequest(format!("Stream error: {}", e)))?
            {
                temp_file.write_all(&chunk).await
                    .map_err(|e| AppError::Internal(format!("Write error: {}", e)))?;
            }
            break;
        }
    }

    if !found_field {
        tokio::fs::remove_file(&temp_path).await.ok();
        return Err(AppError::BadRequest("No file provided".into()));
    }

    temp_file.sync_all().await
        .map_err(|e| AppError::Internal(format!("Failed to flush temp file: {}", e)))?;

    // Detect source by peeking at ZIP contents
    let source = {
        let std_file = std::fs::File::open(&temp_path)
            .map_err(|e| AppError::BadRequest(format!("Failed to open file: {}", e)))?;
        let mut archive = zip::ZipArchive::new(std_file)
            .map_err(|e| AppError::BadRequest(format!("Invalid ZIP: {}", e)))?;

        let mut detected = String::new();
        let len = archive.len();
        for i in 0..len {
            if let Ok(entry) = archive.by_index(i) {
                let name = entry.name();
                if name.contains("/posts/") || name.contains("/posts_and_comments/") || name.contains("your_facebook_activity/") || name.contains("your_posts.html") || name.contains("your_posts_1.html") {
                    detected = "facebook".to_string();
                    break;
                } else if name.contains("your_instagram_activity/") || name.contains("/content/posts_") || name.contains("/media/") {
                    detected = "instagram".to_string();
                    break;
                } else if name.contains("your_threads_activity/") || name.contains("threads_activity/") || name.contains("/threads_posts/") {
                    detected = "threads".to_string();
                    break;
                }
            }
        }
        detected
    };

    if source.is_empty() {
        tokio::fs::remove_file(&temp_path).await.ok();
        return Err(AppError::BadRequest(
            "Could not detect archive source. Expected Facebook, Instagram, or Threads ZIP.".into(),
        ));
    }

    // Detect source from ZIP contents
    let source = {
        let file = std::fs::File::open(&temp_path).map_err(|e| AppError::Internal(format!("Failed to open temp file: {}", e)))?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| AppError::BadRequest(format!("Invalid ZIP: {}", e)))?;
        let mut detected = String::new();
        for i in 0..zip.len() {
            let name = {
                let entry = zip.by_index(i).map_err(|e| AppError::Internal(format!("ZIP read error: {}", e)))?;
                entry.name().to_string()
            };
            if name.contains("your_facebook_activity/") {
                detected = "facebook".to_string();
                break;
            } else if name.contains("your_instagram_activity/") {
                detected = "instagram".to_string();
                break;
            } else if name.contains("threads/threads_and_replies") || name.contains("text_post_app_text_posts") || name.contains("your_threads_activity/") {
                detected = "threads".to_string();
                break;
            }
        }
        if detected.is_empty() {
            return Err(AppError::BadRequest("Could not detect archive source. Expected Facebook, Instagram, or Threads ZIP.".into()));
        }
        detected
    };

    // Use a tokio unbounded channel — UnboundedSender is Send + Sync,
    // so it can be used from a std::thread::spawn context
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<String>();

    // Capture the tokio runtime handle BEFORE spawning the thread
    let runtime_handle = tokio::runtime::Handle::current();

    let temp_path_clone = temp_path.clone();
    let state_clone = state.clone();
    let tx_clone = tx.clone();
    let source_clone = source.clone();

    // Spawn the heavy parsing in a real OS thread — completely outside tokio
    std::thread::spawn(move || {
        let (posts, errors) = match source_clone.as_str() {
            "facebook" => {
                crate::api::import_facebook::parse_facebook_archive_sync(
                    &temp_path_clone, &crate::api::import::tokio_to_std_sender(&tx_clone),
                )
            }
            "threads" => {
                crate::api::import_instagram::parse_threads_archive_sync(
                    &temp_path_clone, &crate::api::import::tokio_to_std_sender(&tx_clone),
                )
            }
            "instagram" => {
                crate::api::import_instagram::parse_instagram_archive_sync(
                    &temp_path_clone, &crate::api::import::tokio_to_std_sender(&tx_clone),
                )
            }
            _ => (vec![], vec!["Unsupported source".to_string()]),
        };

        // ─── Contact parsing ─────────────────────────────────────────────────
        // Re-open the ZIP to extract contacts from friends/followers files
        let contacts = parse_contacts_from_archive(&temp_path_clone, &source_clone);
        eprintln!("[import] Parsed {} contacts from archive (source={})", contacts.len(), source_clone);

        // DB inserts + matching — use the captured runtime handle
        runtime_handle.block_on(async move {
            let send = |val: serde_json::Value| {
                let _ = tx_clone.send(val.to_string());
            };

            send(serde_json::json!({"type":"phase","phase":"inserting","total":posts.len()}));

            let session = match db::imports::ImportRow::create(&state_clone.db, user_id, &source_clone).await {
                Ok(s) => s,
                Err(e) => {
                    send(serde_json::json!({"type":"error","message":format!("Failed to create import session: {}", e)}));
                    send(serde_json::json!({"type":"complete","imported":0,"errors":errors}));
                    return;
                }
            };

            db::imports::ImportRow::start(&state_clone.db, session.id).await.ok();

            let mut imported = 0usize;
            for post in &posts {
                let content_obj = serde_json::json!({
                    "text": post.content_text,
                    "display_name": post.display_name,
                    "action_text": post.action_text,
                    "group_name": post.group_name,
                    "link_url": post.link_url,
                    "link_title": post.link_title,
                    "media_urls": post.media_urls,
                });

                match db::posts::PostRow::create(
                    &state_clone.db, user_id, &source_clone, None, None, &content_obj, "short",
                    None, None, post.original_ts, true, Some(session.id), "public",
                ).await {
                    Ok(_) => imported += 1,
                    Err(e) => {
                        if errors.len() < 10 {
                            send(serde_json::json!({"type":"error","message":format!("DB insert error: {}", e)}));
                        }
                    }
                }
            }

            if imported > 0 {
                db::imports::ImportRow::complete(&state_clone.db, session.id, imported as i32, 0).await.ok();
            } else {
                db::imports::ImportRow::fail(
                    &state_clone.db, session.id, &format!("No posts imported. Errors: {}", errors.join("; "))).await.ok();
            }

            // ─── Store contacts ──────────────────────────────────────────────
            if !contacts.is_empty() {
                let contact_count = db::imported_contacts::ImportedContactRow::count_by_session_and_user(
                    &state_clone.db, session.id, user_id,
                ).await.unwrap_or(0);

                if contact_count == 0 {
                    let new_contacts: Vec<db::imported_contacts::NewContact> = contacts.iter().map(|c| {
                        db::imported_contacts::NewContact {
                            user_id,
                            contact_name: c.contact_name.clone(),
                            contact_handle: c.contact_handle.clone(),
                            contact_platform_url: c.contact_platform_url.clone(),
                            source: c.source.clone(),
                            import_session_id: Some(session.id),
                        }
                    }).collect();
                    let stored = db::imported_contacts::ImportedContactRow::create_batch(
                        &state_clone.db, &new_contacts,
                    ).await.unwrap_or(0);

                    send(serde_json::json!({"type":"social","phase":"mapping_connections","total_contacts":stored}));

                    // ─── Run matching ────────────────────────────────────────
                    let mut handle_matched = 0i64;
                    let mut name_matched = 0i64;

                    // Handle-based matching (one-way, certain)
                    let handle_matches = sqlx::query_as::<_, MatchResult>(
                        r#"
                        SELECT DISTINCT u.id as user_id, u.display_name, u.username, u.avatar_url,
                                la.external_username as match_handle, 'handle_match' as match_type, 'certain' as confidence
                        FROM imported_contacts ic
                        JOIN linked_accounts la ON (
                            LOWER(la.external_username) LIKE '%' || LOWER(ic.contact_handle) || '%'
                            OR LOWER(la.external_username) = LOWER(ic.contact_handle)
                        )
                        JOIN users u ON u.id = la.user_id
                        WHERE ic.user_id = $1 AND ic.import_session_id = $2
                          AND ic.contact_handle IS NOT NULL
                        "#,
                    )
                    .bind(user_id)
                    .bind(session.id)
                    .fetch_all(&state_clone.db)
                    .await
                    .unwrap_or_default();

                    for m in &handle_matches {
                        let _ = db::social_graph_matches::SocialGraphMatchRow::create(
                            &state_clone.db, user_id, m.user_id, "handle_match", &source_clone, "certain",
                        ).await;
                        handle_matched += 1;
                    }

                    // Name-based matching (two-way, likely)
                    // Match by: exact display_name, OR display_name contains contact_name, OR contact_name contains display_name
                    // Also check username as a fallback
                    let name_match_candidates = sqlx::query_as::<_, NameMatchCandidate>(
                        r#"
                        SELECT DISTINCT u.id, u.display_name, u.username, u.avatar_url, ic.contact_name
                        FROM imported_contacts ic
                        JOIN users u ON (
                            LOWER(u.display_name) = LOWER(ic.contact_name)
                            OR LOWER(u.display_name) = LOWER(split_part(ic.contact_name, ' ', 1))
                            OR LOWER(ic.contact_name) LIKE '%' || LOWER(u.display_name) || '%'
                            OR LOWER(u.display_name) LIKE '%' || LOWER(ic.contact_name) || '%'
                            OR LOWER(u.username) = LOWER(ic.contact_name)
                            OR LOWER(u.username) = LOWER(ic.contact_handle)
                        )
                        WHERE ic.user_id = $1 AND ic.import_session_id = $2
                        AND u.id != $1
                        "#,
                    )
                    .bind(user_id)
                    .bind(session.id)
                    .fetch_all(&state_clone.db)
                    .await
                    .unwrap_or_default();

                    for candidate in &name_match_candidates {
                        // Check if the OTHER user ALSO has the importing user in their contacts (two-way)
                        let our_info: Option<(String, String)> = sqlx::query(
                            "SELECT display_name, username FROM users WHERE id = $1",
                        )
                        .bind(user_id)
                        .fetch_optional(&state_clone.db)
                        .await
                        .ok()
                        .flatten()
                        .and_then(|row| {
                            let dn: Option<String> = row.try_get("display_name").ok();
                            let un: Option<String> = row.try_get("username").ok();
                            Some((dn.unwrap_or_default(), un.unwrap_or_default()))
                        });

                        if let Some((ref our_name, ref our_username)) = our_info {
                            let reverse_match = sqlx::query_scalar::<_, i64>(
                                r#"
                                SELECT COUNT(*) FROM imported_contacts
                                WHERE user_id = $1 AND (
                                    LOWER(contact_name) = LOWER($2)
                                    OR LOWER(contact_name) = LOWER($3)
                                    OR LOWER(contact_name) LIKE '%' || LOWER($2) || '%'
                                    OR LOWER(contact_name) LIKE '%' || LOWER($3) || '%'
                                    OR LOWER(contact_handle) = LOWER($3)
                                )
                                "#,
                            )
                            .bind(candidate.id)
                            .bind(our_name)
                            .bind(our_username)
                            .fetch_one(&state_clone.db)
                            .await
                            .unwrap_or(0);

                            if reverse_match > 0 {
                                let _ = db::social_graph_matches::SocialGraphMatchRow::create(
                                    &state_clone.db, user_id, candidate.id,
                                    "name_match", &source_clone, "likely",
                                ).await;
                                name_matched += 1;
                            }
                        }
                    }

                    let total_matched = handle_matched + name_matched;
                    send(serde_json::json!({"type":"social","phase":"connections_mapped","matched":total_matched,"handle_matched":handle_matched,"name_matched":name_matched}));
                    send(serde_json::json!({"type":"social","phase":"fediverse_check","friends_on_fediverse":total_matched}));
                }
            }

            send(serde_json::json!({"type":"complete","imported":imported,"errors":errors}));

            tokio::fs::remove_file(&temp_path_clone).await.ok();
        });
    });

    let stream = UnboundedReceiverStream::new(rx)
        .map(|json| Ok::<Event, Infallible>(Event::default().data(json)));

    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// A contact entry parsed from an archive (friend, follower, following).
#[derive(Debug, Clone)]
pub struct ContactEntry {
    pub contact_name: String,
    pub contact_handle: Option<String>,
    pub contact_platform_url: Option<String>,
    pub source: String,
}

// ─── Matching result types ──────────────────────────────────────────────────

#[derive(Debug, Clone, sqlx::FromRow)]
struct MatchResult {
    user_id: uuid::Uuid,
    display_name: String,
    username: String,
    avatar_url: Option<String>,
    match_handle: String,
    match_type: String,
    confidence: String,
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct NameMatchCandidate {
    id: uuid::Uuid,
    display_name: String,
    username: String,
    avatar_url: Option<String>,
    contact_name: String,
}

/// Parse contacts from a downloaded archive ZIP.
/// Opens the ZIP, reads the known contact file paths, and returns all ContactEntry items.
fn parse_contacts_from_archive(temp_path: &str, source: &str) -> Vec<ContactEntry> {
    let file = match std::fs::File::open(temp_path) {
        Ok(f) => f,
        Err(_) => return vec![],
    };
    let mut archive = match zip::ZipArchive::new(file) {
        Ok(a) => a,
        Err(_) => return vec![],
    };

    let mut contacts = Vec::new();

    for i in 0..archive.len() {
        let name = {
            let entry = match archive.by_index(i) { Ok(e) => e, Err(_) => continue };
            entry.name().to_string()
        };

        let mut buf = Vec::new();
        let mut entry = match archive.by_index(i) { Ok(e) => e, Err(_) => continue };
        if entry.read_to_end(&mut buf).is_err() { continue; }
        if buf.is_empty() { continue; }

        match source {
            "facebook" => {
                if name.ends_with("your_friends.json") && (name.contains("connections/friends/") || name.contains("friends/")) {
                    contacts.extend(crate::api::import_facebook::parse_facebook_friends_json(&buf));
                } else if name.ends_with("who_you've_followed.json") && name.contains("followers/") {
                    contacts.extend(crate::api::import_facebook::parse_facebook_following_json(&buf));
                } else if name.ends_with("your_friends.html") && (name.contains("connections/friends/") || name.contains("friends/")) {
                    contacts.extend(crate::api::import_facebook::parse_facebook_friends_html(&buf));
                }
            }
            "instagram" => {
                if name.ends_with("following.json") && name.contains("followers_and_following") {
                    contacts.extend(crate::api::import_instagram::parse_instagram_following_json(&buf));
                } else if name.ends_with("followers_1.json") && name.contains("followers_and_following") {
                    contacts.extend(crate::api::import_instagram::parse_instagram_followers_json(&buf));
                } else if (name.ends_with("following.html") || name.ends_with("followers.html")) && name.contains("followers_and_following") {
                    contacts.extend(crate::api::import_instagram::parse_threads_follow_html(&buf));
                }
            }
            "threads" => {
                if name.ends_with("following.json") && name.contains("threads") {
                    contacts.extend(crate::api::import_instagram::parse_threads_following_json(&buf));
                } else if name.ends_with("followers.json") && name.contains("threads") {
                    contacts.extend(crate::api::import_instagram::parse_threads_followers_json(&buf));
                } else if (name.ends_with("following.html") || name.ends_with("followers.html")) && name.contains("threads") {
                    contacts.extend(crate::api::import_instagram::parse_threads_follow_html(&buf));
                }
            }
            _ => {}
        }
    }

    contacts
}

/// Adapter: tokio UnboundedSender can be used as a simple sync sender from std threads
pub struct StdSyncSender(tokio::sync::mpsc::UnboundedSender<String>);

impl StdSyncSender {
    pub fn send(&self, msg: String) {
        let _ = self.0.send(msg);
    }
}

/// Wrap a tokio sender for use from sync code
fn tokio_to_std_sender(tx: &tokio::sync::mpsc::UnboundedSender<String>) -> StdSyncSender {
    StdSyncSender(tx.clone())
}

// ─── Social Graph API endpoint ──────────────────────────────────────────────

#[derive(Serialize)]
struct SocialGraphResponse {
    stats: SocialGraphStats,
    matches: Vec<SocialMatchEntry>,
    unmatched_with_handles: Vec<UnmatchedContact>,
}

#[derive(Serialize)]
struct SocialGraphStats {
    total_contacts: i64,
    matched_count: i64,
    handle_matched: i64,
    name_matched: i64,
}

#[derive(Serialize)]
struct SocialMatchEntry {
    user_id: String,
    display_name: String,
    handle: String,
    avatar: Option<String>,
    match_type: String,
    confidence: String,
    source: String,
}

#[derive(Serialize)]
struct UnmatchedContact {
    contact_name: String,
    contact_handle: Option<String>,
    source: String,
}

async fn social_graph_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(session_id): Path<String>,
) -> Result<Json<SocialGraphResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let session_uuid = Uuid::parse_str(&session_id)
        .map_err(|_| AppError::BadRequest("Invalid session ID".into()))?;

    // Verify the session belongs to this user
    let session = db::imports::ImportRow::find_by_id(&state.db, session_uuid)
        .await
        .map_err(AppError::Database)?
        .ok_or_else(|| AppError::NotFound("Import session not found".into()))?;

    if session.user_id != user_id {
        return Err(AppError::Forbidden("This import session does not belong to you".into()));
    }

    // Count total contacts
    let total_contacts = db::imported_contacts::ImportedContactRow::count_by_session_and_user(
        &state.db, session_uuid, user_id,
    ).await.map_err(AppError::Database)?;

    // Get matches
    let matches = db::social_graph_matches::SocialGraphMatchRow::find_by_session_user(
        &state.db, session_uuid, user_id,
    ).await.map_err(AppError::Database)?;

    let mut handle_matched = 0i64;
    let mut name_matched = 0i64;
    let match_entries: Vec<SocialMatchEntry> = matches.iter().map(|m| {
        let handle = format!("@{}", m.username);
        match m.match_type.as_str() {
            "handle_match" => handle_matched += 1,
            "name_match" => name_matched += 1,
            _ => {}
        }
        SocialMatchEntry {
            user_id: m.matched_user_id.to_string(),
            display_name: m.display_name.clone(),
            handle,
            avatar: m.avatar_url.clone(),
            match_type: m.match_type.clone(),
            confidence: m.confidence.clone(),
            source: m.source.clone(),
        }
    }).collect();

    // Get unmatched contacts that have handles
    let unmatched = sqlx::query_as::<_, UnmatchedContactRow>(
        r#"
        SELECT contact_name, contact_handle, source
        FROM imported_contacts
        WHERE user_id = $1 AND import_session_id = $2
          AND contact_handle IS NOT NULL
          AND NOT EXISTS (
            SELECT 1 FROM social_graph_matches
            WHERE (user_a_id = $1 OR user_b_id = $1)
              AND source = imported_contacts.source
          )
        "#,
    )
    .bind(user_id)
    .bind(session_uuid)
    .fetch_all(&state.db)
    .await
    .map_err(AppError::Database)?;

    let unmatched_with_handles: Vec<UnmatchedContact> = unmatched.into_iter().map(|u| {
        UnmatchedContact {
            contact_name: u.contact_name,
            contact_handle: u.contact_handle,
            source: u.source,
        }
    }).collect();

    Ok(Json(SocialGraphResponse {
        stats: SocialGraphStats {
            total_contacts,
            matched_count: matches.len() as i64,
            handle_matched,
            name_matched,
        },
        matches: match_entries,
        unmatched_with_handles,
    }))
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct UnmatchedContactRow {
    contact_name: String,
    contact_handle: Option<String>,
    source: String,
}
