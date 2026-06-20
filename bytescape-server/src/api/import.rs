use axum::{
    extract::{DefaultBodyLimit, Multipart, State},
    http::HeaderMap,
    routing::post,
    Json, Router,
};
use serde::Serialize;
use uuid::Uuid;
use tokio::io::AsyncWriteExt;

use crate::{auth, error::AppError, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/import", post(unified_import))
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
