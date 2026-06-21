use axum::{
    extract::{DefaultBodyLimit, Multipart, State},
    http::HeaderMap,
    routing::post,
    Json, Router,
};
use serde::Serialize;
use uuid::Uuid;
use tokio::io::AsyncWriteExt;
use std::io::Read;
use std::collections::HashMap;

use crate::{auth, db, error::AppError, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/import/instagram", post(import_instagram_archive))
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
    errors: Vec<String>,
}

fn parse_ig_timestamp(val: &serde_json::Value) -> Option<chrono::DateTime<chrono::Utc>> {
    if let Some(ts) = val.as_i64() {
        return chrono::DateTime::from_timestamp(ts, 0)
            .or_else(|| chrono::DateTime::from_timestamp_millis(ts));
    }
    if let Some(s) = val.as_str() {
        return chrono::DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&chrono::Utc))
            .or_else(|| {
                chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
                    .ok()
                    .and_then(|d| d.and_hms_opt(0, 0, 0).map(|t| t.and_utc()))
            });
    }
    None
}

fn guess_mime_type(path: &str) -> &'static str {
    let lower = path.to_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") { "image/jpeg" }
    else if lower.ends_with(".png") { "image/png" }
    else if lower.ends_with(".gif") { "image/gif" }
    else if lower.ends_with(".webp") { "image/webp" }
    else if lower.ends_with(".mp4") { "video/mp4" }
    else if lower.ends_with(".mov") { "video/quicktime" }
    else { "application/octet-stream" }
}

struct ParsedPost {
    content_text: String,
    original_ts: chrono::DateTime<chrono::Utc>,
    zip_media_paths: Vec<String>,
}

#[derive(Clone)]
struct ExtractedMedia {
    #[allow(dead_code)]
    dest_path: String,
    url: String,
    mime: String,
    file_size: i64,
}

async fn import_instagram_archive(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<ImportResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let temp_path = format!("/tmp/bytescape_ig_{}.zip", Uuid::new_v4());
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

    let (imported, session_id, errors) = import_instagram_archive_from_path(
        &state, user_id, &temp_path).await?;

    tokio::fs::remove_file(&temp_path).await.ok();

    Ok(Json(ImportResponse { imported, session_id, errors }))
}

/// Public entry point for unified import.
pub async fn import_instagram_archive_from_path(
    state: &AppState,
    user_id: Uuid,
    temp_path: &str,
) -> Result<(usize, String, Vec<String>), AppError> {
    let session = db::imports::ImportRow::create(&state.db, user_id, "instagram")
        .await
        .map_err(AppError::Database)?;

    db::imports::ImportRow::start(&state.db, session.id).await.ok();

    let mut errors: Vec<String> = Vec::new();

    // ---- Phase 1: Extract everything from ZIP synchronously ----
    tokio::fs::create_dir_all("./uploads/import").await.ok();

    let std_file = std::fs::File::open(temp_path)
        .map_err(|e| AppError::BadRequest(format!("Failed to open uploaded file: {}", e)))?;
    let mut archive = zip::ZipArchive::new(std_file)
        .map_err(|e| AppError::BadRequest(format!("Invalid ZIP: {}", e)))?;

    let mut media_index: HashMap<String, usize> = HashMap::new();
    let mut posts_json_files: Vec<(usize, String)> = Vec::new();
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            let name = entry.name().to_string();
            if name.starts_with("media/") && !entry.is_dir() {
                media_index.insert(name.clone(), i);
            } else if name.contains("posts_") && name.ends_with(".json") && !name.contains("comments") {
                posts_json_files.push((i, name));
            }
        }
    }

    // Parse JSON post data
    let mut parsed_posts: Vec<ParsedPost> = Vec::new();
    for (idx, path) in &posts_json_files {
        let content = {
            let mut entry = match archive.by_index(*idx) { Ok(e) => e, Err(_) => continue };
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).ok();
            buf
        };
        if content.is_empty() { continue; }
        let json_val: serde_json::Value = match serde_json::from_slice(&content) {
            Ok(v) => v,
            Err(e) => { errors.push(format!("JSON parse error in {}: {}", path, e)); continue; }
        };
        let posts_data: Vec<serde_json::Value> = if let Some(arr) = json_val.as_array() { arr.clone() } else { vec![json_val] };
        for post_val in &posts_data {
            let content_text = post_val.get("title")
                .or_else(|| post_val.get("media").and_then(|v| v.as_array()).and_then(|arr| arr.first()).and_then(|m| m.get("title")))
                .or_else(|| post_val.get("caption"))
                .and_then(|v| v.as_str()).unwrap_or("").to_string();
            if content_text.trim().is_empty() { continue; }
            let original_ts = post_val.get("creation_timestamp")
                .or_else(|| post_val.get("media").and_then(|v| v.as_array()).and_then(|arr| arr.first()).and_then(|m| m.get("creation_timestamp")))
                .or_else(|| post_val.get("timestamp"))
                .and_then(parse_ig_timestamp).unwrap_or_else(chrono::Utc::now);
            let zip_media_paths: Vec<String> = post_val.get("media").and_then(|v| v.as_array()).map(|arr|
                arr.iter().filter_map(|m| m.get("uri").and_then(|u| u.as_str()).map(|s| s.to_string())).collect()
            ).unwrap_or_default();
            parsed_posts.push(ParsedPost { content_text, original_ts, zip_media_paths });
        }
    }

    // Extract media files from ZIP
    let mut extracted_media: HashMap<String, Vec<ExtractedMedia>> = HashMap::new();
    for post in &parsed_posts {
        let mut media_for_post = Vec::new();
        for media_path in &post.zip_media_paths {
            if let Some(zip_idx) = media_index.get(media_path) {
                let filename = std::path::Path::new(media_path).file_name().and_then(|n| n.to_str()).unwrap_or("unknown");
                let served_filename = format!("{}_{}", Uuid::new_v4(), filename);
                let dest_path = format!("./uploads/import/{}", served_filename);
                let url = format!("/uploads/import/{}", served_filename);
                let mime = guess_mime_type(filename).to_string();
                if let Ok(mut entry) = archive.by_index(*zip_idx) {
                    let mut file_data = Vec::new();
                    if entry.read_to_end(&mut file_data).is_ok()
                        && std::fs::write(&dest_path, &file_data).is_ok() {
                            media_for_post.push(ExtractedMedia { dest_path, url, mime, file_size: file_data.len() as i64 });
                        }
                }
            }
        }
        extracted_media.insert(post.content_text.clone(), media_for_post);
    }

    // Drop borrow before async phase
    drop(archive);

    // ---- Phase 2: DB operations (async) ----
    let mut imported = 0usize;
    for post in parsed_posts {
        let em_list = extracted_media.get(&post.content_text).cloned().unwrap_or_default();

        // Create MediaRow entries
        let mut served_urls: Vec<String> = Vec::new();
        for em in &em_list {
            if let Err(e) = db::media::MediaRow::create_for_user(
                &state.db, user_id, &em.url, None, &em.mime, None, None, None, Some(em.file_size),
            ).await {
                errors.push(format!("Media DB error: {}", e));
                std::fs::remove_file(&em.dest_path).ok();
            } else {
                served_urls.push(em.url.clone());
            }
        }

        let content_json = if served_urls.is_empty() {
            serde_json::json!({"text": post.content_text, "display_name": None::<String>, "action_text": None::<String>, "group_name": None::<String>})
        } else {
            serde_json::json!({"text": post.content_text, "display_name": None::<String>, "action_text": None::<String>, "group_name": None::<String>, "media_urls": served_urls})
        };

        match db::posts::PostRow::create(
            &state.db, user_id, "instagram", None, None, &content_json, "short",
            None, None, post.original_ts, true, Some(session.id), "public",
        ).await {
            Ok(_) => imported += 1,
            Err(e) => errors.push(format!("DB insert error: {}", e)),
        }
    }

    if imported > 0 {
        db::imports::ImportRow::complete(&state.db, session.id, imported as i32, 0).await.ok();
    } else {
        db::imports::ImportRow::fail(&state.db, session.id, &format!("No posts imported. Errors: {}", errors.join("; "))).await.ok();
    }

    Ok((imported, session.id.to_string(), errors))
}

// ─── Sync parsers for streaming endpoint ────────────────────────────────────

use crate::api::import::StdSyncSender;

#[derive(Clone)]
struct SyncParsedPost {
    content_text: String,
    original_ts: chrono::DateTime<chrono::Utc>,
    media_urls: Vec<String>,
    zip_media_paths: Vec<String>,
}

/// Parse Threads archive synchronously — sends SSE events through the channel.
pub fn parse_threads_archive_sync(
    temp_path: &str,
    tx: &StdSyncSender,
) -> (Vec<crate::api::import_facebook::ParsedPost>, Vec<String>) {
    let mut errors = Vec::new();
    let send = |val: serde_json::Value| { let _ = tx.send(val.to_string()); };

    send(serde_json::json!({"type":"phase","phase":"scanning_archive","total":0}));

    let std_file = match std::fs::File::open(temp_path) {
        Ok(f) => f,
        Err(e) => {
            send(serde_json::json!({"type":"error","message":format!("Failed to open file: {}", e)}));
            return (vec![], vec![format!("Failed to open file: {}", e)]);
        }
    };
    let mut archive = match zip::ZipArchive::new(std_file) {
        Ok(a) => a,
        Err(e) => {
            send(serde_json::json!({"type":"error","message":format!("Invalid ZIP: {}", e)}));
            return (vec![], vec![format!("Invalid ZIP: {}", e)]);
        }
    };

    let mut media_index: HashMap<String, usize> = HashMap::new();
    let mut posts_json_idx: Option<usize> = None;
    let _ = std::fs::create_dir_all("./uploads/import");

    for i in 0..archive.len() {
        let name = {
            let entry = match archive.by_index(i) { Ok(e) => e, Err(_) => continue };
            entry.name().to_string()
        };
        if name.contains("threads_and_replies") && name.ends_with(".json") {
            posts_json_idx = Some(i);
        }
        if (name.starts_with("media/") || name.contains("/media/posts/")) && !name.ends_with('/') {
            media_index.insert(name.clone(), i);
        }
    }

    send(serde_json::json!({"type":"phase","phase":"archive_scanned","media_count":media_index.len(),"html_files":0,"json_files":1}));

    let mut parsed: Vec<SyncParsedPost> = Vec::new();

    if let Some(idx) = posts_json_idx {
        send(serde_json::json!({"type":"phase","phase":"parsing_posts","total":1}));
        let mut entry = match archive.by_index(idx) { Ok(e) => e, Err(_) => { return (vec![], vec!["Failed to read posts JSON".to_string()]); } };
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).ok();
        if buf.is_empty() { return (vec![], vec!["Empty posts JSON".to_string()]); }

        let json_val: serde_json::Value = match serde_json::from_slice(&buf) {
            Ok(v) => v,
            Err(e) => return (vec![], vec![format!("JSON parse error: {}", e)]),
        };

        let posts_arr = json_val.get("text_post_app_text_posts")
            .and_then(|v| v.as_array())
            .or_else(|| json_val.as_array())
            .cloned()
            .unwrap_or_default();

        for post_val in &posts_arr {
            // Skip replies
            let is_reply = post_val.get("media")
                .and_then(|v| v.as_array())
                .and_then(|arr| arr.first())
                .and_then(|m| m.get("text_app_post"))
                .and_then(|t| t.get("is_reply"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if is_reply { continue; }

            let media_arr = post_val.get("media").and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let content_text = media_arr.first()
                .and_then(|m| m.get("title"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if content_text.trim().is_empty() { continue; }

            let original_ts = media_arr.first()
                .and_then(|m| m.get("creation_timestamp"))
                .and_then(parse_ig_timestamp)
                .unwrap_or_else(chrono::Utc::now);

            let zip_media_paths: Vec<String> = media_arr.iter()
                .filter_map(|m| m.get("uri").and_then(|u| u.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string()))
                .collect();

            send(serde_json::json!({
                "type":"post",
                "title":content_text.chars().take(100).collect::<String>(),
                "timestamp":original_ts.to_rfc3339(),
                "media_count":zip_media_paths.len(),
                "index":parsed.len() + 1,
            }));

            parsed.push(SyncParsedPost { content_text, original_ts, media_urls: vec![], zip_media_paths });
        }
    }

    // Extract media
    send(serde_json::json!({"type":"phase","phase":"extracting_media","total":parsed.len()}));
    let mut media_idx = 0u64;
    for post in &mut parsed {
        for media_path in &post.zip_media_paths {
            if let Some(&zip_idx) = media_index.get(media_path) {
                let filename = std::path::Path::new(media_path).file_name().and_then(|n| n.to_str()).unwrap_or("unknown");
                let served_filename = format!("{}_{}", Uuid::new_v4(), filename);
                let dest_path = format!("./uploads/import/{}", served_filename);
                let url = format!("/uploads/import/{}", served_filename);
                if let Ok(mut entry) = archive.by_index(zip_idx) {
                    let mut file_data = Vec::new();
                    if entry.read_to_end(&mut file_data).is_ok() && std::fs::write(&dest_path, &file_data).is_ok() {
                        post.media_urls.push(url);
                        media_idx += 1;
                        let category = if media_path.ends_with(".mp4") || media_path.ends_with(".mov") { "video" } else { "photo" };
                        send(serde_json::json!({"type":"media","category":category,"filename":filename,"index":media_idx}));
                    }
                }
            }
        }
    }

    let result: Vec<crate::api::import_facebook::ParsedPost> = parsed.into_iter().map(|p| {
        crate::api::import_facebook::ParsedPost {
            content_text: p.content_text,
            display_name: None,
            action_text: Some("posted".to_string()),
            group_name: None,
            link_url: None,
            link_title: None,
            original_ts: p.original_ts,
            media_urls: p.media_urls,
        }
    }).collect();

    send(serde_json::json!({"type":"phase","phase":"deduplicating","total":result.len()}));
    (result, errors)
}

/// Parse Instagram archive synchronously — sends SSE events through the channel.
pub fn parse_instagram_archive_sync(
    temp_path: &str,
    tx: &StdSyncSender,
) -> (Vec<crate::api::import_facebook::ParsedPost>, Vec<String>) {
    let mut errors = Vec::new();
    let send = |val: serde_json::Value| { let _ = tx.send(val.to_string()); };

    send(serde_json::json!({"type":"phase","phase":"scanning_archive","total":0}));

    let std_file = match std::fs::File::open(temp_path) {
        Ok(f) => f,
        Err(e) => {
            send(serde_json::json!({"type":"error","message":format!("Failed to open file: {}", e)}));
            return (vec![], vec![format!("Failed to open file: {}", e)]);
        }
    };
    let mut archive = match zip::ZipArchive::new(std_file) {
        Ok(a) => a,
        Err(e) => {
            send(serde_json::json!({"type":"error","message":format!("Invalid ZIP: {}", e)}));
            return (vec![], vec![format!("Invalid ZIP: {}", e)]);
        }
    };

    let mut media_index: HashMap<String, usize> = HashMap::new();
    let mut posts_json_files: Vec<(usize, String)> = Vec::new();
    let _ = std::fs::create_dir_all("./uploads/import");

    for i in 0..archive.len() {
        let name = {
            let entry = match archive.by_index(i) { Ok(e) => e, Err(_) => continue };
            entry.name().to_string()
        };
        if (name.starts_with("media/") || name.contains("/media/posts/")) && !name.ends_with('/') {
            media_index.insert(name.clone(), i);
        }
        if name.contains("posts_") && name.ends_with(".json") && !name.contains("comments") {
            posts_json_files.push((i, name));
        }
    }

    send(serde_json::json!({"type":"phase","phase":"archive_scanned","media_count":media_index.len(),"html_files":0,"json_files":posts_json_files.len()}));

    let mut parsed: Vec<SyncParsedPost> = Vec::new();

    for (idx, path) in &posts_json_files {
        send(serde_json::json!({"type":"phase","phase":"parsing_posts","total":posts_json_files.len(),"progress":parsed.len()}));
        let mut entry = match archive.by_index(*idx) { Ok(e) => e, Err(_) => continue };
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).ok();
        if buf.is_empty() { continue; }
        let json_val: serde_json::Value = match serde_json::from_slice(&buf) {
            Ok(v) => v,
            Err(e) => { errors.push(format!("JSON parse error in {}: {}", path, e)); continue; }
        };
        let posts_data: Vec<serde_json::Value> = if let Some(arr) = json_val.as_array() { arr.clone() } else { vec![json_val] };
        for post_val in &posts_data {
            let content_text = post_val.get("title")
                .or_else(|| post_val.get("media").and_then(|v| v.as_array()).and_then(|arr| arr.first()).and_then(|m| m.get("title")))
                .or_else(|| post_val.get("caption"))
                .and_then(|v| v.as_str()).unwrap_or("").to_string();
            if content_text.trim().is_empty() { continue; }
            let original_ts = post_val.get("creation_timestamp")
                .or_else(|| post_val.get("media").and_then(|v| v.as_array()).and_then(|arr| arr.first()).and_then(|m| m.get("creation_timestamp")))
                .or_else(|| post_val.get("timestamp"))
                .and_then(parse_ig_timestamp).unwrap_or_else(chrono::Utc::now);
            let zip_media_paths: Vec<String> = post_val.get("media").and_then(|v| v.as_array()).map(|arr|
                arr.iter().filter_map(|m| m.get("uri").and_then(|u| u.as_str()).filter(|s| !s.is_empty()).map(|s| s.to_string())).collect()
            ).unwrap_or_default();

            send(serde_json::json!({
                "type":"post",
                "title":content_text.chars().take(100).collect::<String>(),
                "timestamp":original_ts.to_rfc3339(),
                "media_count":zip_media_paths.len(),
                "index":parsed.len() + 1,
            }));

            parsed.push(SyncParsedPost { content_text, original_ts, media_urls: vec![], zip_media_paths });
        }
    }

    // Extract media
    send(serde_json::json!({"type":"phase","phase":"extracting_media","total":parsed.len()}));
    let mut media_idx = 0u64;
    for post in &mut parsed {
        for media_path in &post.zip_media_paths {
            if let Some(&zip_idx) = media_index.get(media_path) {
                let filename = std::path::Path::new(media_path).file_name().and_then(|n| n.to_str()).unwrap_or("unknown");
                let served_filename = format!("{}_{}", Uuid::new_v4(), filename);
                let dest_path = format!("./uploads/import/{}", served_filename);
                let url = format!("/uploads/import/{}", served_filename);
                if let Ok(mut entry) = archive.by_index(zip_idx) {
                    let mut file_data = Vec::new();
                    if entry.read_to_end(&mut file_data).is_ok() && std::fs::write(&dest_path, &file_data).is_ok() {
                        post.media_urls.push(url);
                        media_idx += 1;
                        let category = if media_path.ends_with(".mp4") || media_path.ends_with(".mov") { "video" } else { "photo" };
                        send(serde_json::json!({"type":"media","category":category,"filename":filename,"index":media_idx}));
                    }
                }
            }
        }
    }

    let result: Vec<crate::api::import_facebook::ParsedPost> = parsed.into_iter().map(|p| {
        crate::api::import_facebook::ParsedPost {
            content_text: p.content_text,
            display_name: None,
            action_text: Some("posted".to_string()),
            group_name: None,
            link_url: None,
            link_title: None,
            original_ts: p.original_ts,
            media_urls: p.media_urls,
        }
    }).collect();

    send(serde_json::json!({"type":"phase","phase":"deduplicating","total":result.len()}));
    (result, errors)
}
