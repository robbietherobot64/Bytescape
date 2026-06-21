use axum::{
    extract::{DefaultBodyLimit, Multipart, State},
    http::HeaderMap,
    response::sse::{Event, KeepAlive, Sse},
    routing::post,
    Json, Router,
};
use futures::stream::StreamExt;
use serde::Serialize;
use std::convert::Infallible;
use tokio::io::AsyncWriteExt;
use tokio_stream::wrappers::UnboundedReceiverStream;
use uuid::Uuid;

use crate::{auth, db, error::AppError, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/import", post(unified_import))
        .route("/api/import/stream", post(unified_import_stream))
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

        // DB inserts — use the captured runtime handle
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

            send(serde_json::json!({"type":"complete","imported":imported,"errors":errors}));

            tokio::fs::remove_file(&temp_path_clone).await.ok();
        });
    });

    let stream = UnboundedReceiverStream::new(rx)
        .map(|json| Ok::<Event, Infallible>(Event::default().data(json)));

    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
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
