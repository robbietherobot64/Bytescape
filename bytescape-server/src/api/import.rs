use axum::{
    extract::{Multipart, State},
    http::HeaderMap,
    routing::post,
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use std::io::Read;

use crate::{auth, db, error::AppError, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/import/google", post(import_google_takeout))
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

#[derive(Deserialize)]
struct GooglePost {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    creation_time: Option<GoogleTimestamp>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    title: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum GoogleTimestamp {
    Object { formatted_date: Option<String> },
    String(String),
    Number(i64),
}

#[derive(Deserialize)]
struct GoogleTakeoutData {
    #[serde(default)]
    items: Vec<GooglePostItem>,
}

#[derive(Deserialize)]
struct GooglePostItem {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    creationTime: Option<serde_json::Value>,
    #[serde(default)]
    url: Option<String>,
}

fn parse_google_timestamp(ts: Option<serde_json::Value>) -> Option<chrono::DateTime<chrono::Utc>> {
    let ts = ts?;
    match ts {
        serde_json::Value::Object(map) => {
            if let Some(date_str) = map.get("formatted_date").and_then(|v| v.as_str()) {
                chrono::DateTime::parse_from_rfc3339(date_str)
                    .ok()
                    .map(|d| d.with_timezone(&chrono::Utc))
                    .or_else(|| {
                        chrono::NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
                            .ok()
                            .map(|d| d.and_hms_opt(0, 0, 0).unwrap().and_utc())
                    })
            } else if let Some(ms) = map.get("timestamp").and_then(|v| v.as_i64()) {
                Some(
                    chrono::DateTime::from_timestamp_millis(ms)
                        .unwrap_or_else(chrono::Utc::now),
                )
            } else {
                None
            }
        }
        serde_json::Value::String(s) => {
            chrono::DateTime::parse_from_rfc3339(&s)
                .ok()
                .map(|d| d.with_timezone(&chrono::Utc))
                .or_else(|| {
                    chrono::NaiveDate::parse_from_str(&s, "%Y-%m-%d")
                        .ok()
                        .map(|d| d.and_hms_opt(0, 0, 0).unwrap().and_utc())
                })
        }
        serde_json::Value::Number(n) => {
            let ms = n.as_i64().unwrap_or(0);
            Some(
                chrono::DateTime::from_timestamp_millis(ms)
                    .unwrap_or_else(chrono::Utc::now),
            )
        }
        _ => None,
    }
}

async fn import_google_takeout(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<ImportResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    // Read uploaded file from multipart
    let mut file_bytes: Vec<u8> = Vec::new();
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart error: {}", e)))?
    {
        if field.name() == Some("file") {
            file_bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("Read error: {}", e)))?
                .to_vec();
            break;
        }
    }

    if file_bytes.is_empty() {
        return Err(AppError::BadRequest("No file provided".into()));
    }

    // Create import session
    let session = db::imports::ImportRow::create(&state.db, user_id, "google")
        .await
        .map_err(AppError::Database)?;

    db::imports::ImportRow::start(&state.db, session.id)
        .await
        .ok();

    let mut imported = 0usize;
    let mut errors: Vec<String> = Vec::new();

    // Parse ZIP archive
    let reader = std::io::Cursor::new(&file_bytes);
    let mut archive = match zip::ZipArchive::new(reader) {
        Ok(a) => a,
        Err(e) => {
            db::imports::ImportRow::fail(&state.db, session.id, &format!("Invalid ZIP: {}", e))
                .await
                .ok();
            return Err(AppError::BadRequest(format!("Invalid ZIP file: {}", e)));
        }
    };

    // Walk through ZIP entries looking for Google+ Stream or Takeout posts
    let mut found_files = Vec::new();
    for i in 0..archive.len() {
        let entry = match archive.by_index(i) {
            Ok(e) => e,
            Err(_) => continue,
        };
        let path = entry.name().to_string();
        // Match Google Takeout post files
        if path.contains("Google+ Stream/Posts/") && path.ends_with(".json") {
            found_files.push((i, path));
        } else if path.contains("Takeout/Google+ Stream/Posts/") && path.ends_with(".json") {
            found_files.push((i, path));
        } else if path.contains("/Posts/") && path.ends_with(".json") && !path.contains("Album") {
            found_files.push((i, path));
        }
    }

    if found_files.is_empty() {
        // Try broader pattern - any JSON file
        for i in 0..archive.len() {
            let entry = match archive.by_index(i) {
                Ok(e) => e,
                Err(_) => continue,
            };
            let path = entry.name().to_string();
            if path.ends_with(".json") && !path.contains("shared_album") {
                found_files.push((i, path));
            }
        }
    }

    for (idx, path) in &found_files {
        // Read file content from ZIP entry, dropping the non-Send ZipFile before await
        let content = {
            let mut entry = match archive.by_index(*idx) {
                Ok(e) => e,
                Err(_) => continue,
            };
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).ok();
            buf
        };

        if content.is_empty() {
            continue;
        }

        // Try to parse JSON
        let json_val: serde_json::Value = match serde_json::from_slice(&content) {
            Ok(v) => v,
            Err(e) => {
                errors.push(format!("JSON parse error in {}: {}", path, e));
                continue;
            }
        };

        // Extract posts from various Google Takeout JSON formats
        let posts_data: Vec<serde_json::Value> = if let Some(items) = json_val.get("items").and_then(|v| v.as_array()) {
            items.clone()
        } else if let Some(arr) = json_val.as_array() {
            arr.clone()
        } else {
            vec![json_val.clone()]
        };

        for post_val in &posts_data {
            let content_text = post_val.get("content")
                .or_else(|| post_val.get("text"))
                .or_else(|| post_val.get("body"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();

            if content_text.trim().is_empty() {
                continue;
            }

            let original_ts = parse_google_timestamp(
                post_val.get("creationTime")
                    .or_else(|| post_val.get("created_at"))
                    .or_else(|| post_val.get("timestamp"))
                    .or_else(|| post_val.get("published"))
                    .cloned(),
            ).unwrap_or_else(chrono::Utc::now);

            let link = post_val.get("url")
                .or_else(|| post_val.get("link"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            let content_json = serde_json::json!([{"type": "text", "text": content_text}]);

            match db::posts::PostRow::create(
                &state.db,
                user_id,
                "google",
                link.as_deref(),
                None,
                &content_json,
                "short",
                None,
                None,
                original_ts,
                true,
                Some(session.id),
                "public",
            )
            .await
            {
                Ok(_) => {
                    imported += 1;
                }
                Err(e) => {
                    errors.push(format!("DB insert error: {}", e));
                }
            }
        }
    }

    if imported > 0 {
        db::imports::ImportRow::complete(&state.db, session.id, imported as i32, 0)
            .await
            .ok();
    } else {
        db::imports::ImportRow::fail(
            &state.db,
            session.id,
            &format!("No posts imported. Errors: {}", errors.join("; ")),
        )
        .await
        .ok();
    }

    Ok(Json(ImportResponse {
        imported,
        session_id: session.id.to_string(),
        errors,
    }))
}
