use axum::{extract::{Multipart, State}, http::HeaderMap, Json};
use serde::Serialize;
use std::path::Path;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

use crate::db;
use crate::error::AppError;
use crate::AppState;

use super::extract_user_id;

// ---------------------------------------------------------------------------
// POST /api/media/upload
// ---------------------------------------------------------------------------

const MAX_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
const MAX_VIDEO_BYTES: u64 = 100 * 1024 * 1024;
const MAX_ABSOLUTE_BYTES: u64 = MAX_VIDEO_BYTES;
const MAX_IMAGE_DIMENSION: u32 = 12_000;

#[derive(Serialize)]
pub(crate) struct MediaUploadResponse {
    url: String,
    mime_type: String,
    width: Option<i32>,
    height: Option<i32>,
}

enum Detected {
    Image { mime: &'static str, ext: &'static str },
    Video { mime: &'static str, ext: &'static str },
}

/// Sniff the file's real type from its first bytes. The client's declared
/// Content-Type is never trusted; SVG and anything unrecognized are rejected.
fn detect(bytes: &[u8]) -> Option<Detected> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(Detected::Image { mime: "image/jpeg", ext: "jpg" });
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(Detected::Image { mime: "image/png", ext: "png" });
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(Detected::Image { mime: "image/gif", ext: "gif" });
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(Detected::Image { mime: "image/webp", ext: "webp" });
    }
    // ISO base media (MP4/MOV): `ftyp` at offset 4.
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        let brand = &bytes[8..12];
        let ext = if brand == b"qt  " { "mov" } else { "mp4" };
        let mime = if ext == "mov" { "video/quicktime" } else { "video/mp4" };
        return Some(Detected::Video { mime, ext });
    }
    if bytes.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        // Matroska/WebM; webm is the browser-friendly container.
        return Some(Detected::Video { mime: "video/webm", ext: "webm" });
    }
    if bytes.starts_with(b"OggS") {
        return Some(Detected::Video { mime: "video/ogg", ext: "ogg" });
    }
    None
}

fn image_dimensions(path: &Path) -> Result<(Option<i32>, Option<i32>), AppError> {
    let mut reader = image::ImageReader::open(path)
        .map_err(|e| AppError::BadRequest(format!("Unreadable image: {e}")))?
        .with_guessed_format()
        .map_err(|e| AppError::BadRequest(format!("Unreadable image: {e}")))?;
    let format = reader
        .format()
        .ok_or_else(|| AppError::BadRequest("Unrecognized image format".into()))?;
    if !matches!(
        format,
        image::ImageFormat::Jpeg
            | image::ImageFormat::Png
            | image::ImageFormat::Gif
            | image::ImageFormat::WebP
    ) {
        return Err(AppError::BadRequest(
            "Only JPEG, PNG, GIF and WebP images are allowed".into(),
        ));
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| AppError::BadRequest(format!("Invalid image: {e}")))?;
    Ok((Some(w as i32), Some(h as i32)))
}

pub(super) async fn media_upload_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> Result<Json<MediaUploadResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let temp_path = std::env::temp_dir().join(format!("bytescape_media_{}.tmp", Uuid::new_v4()));
    let mut file_size: u64 = 0;
    let mut found = false;

    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart error: {e}")))?
    {
        if field.name() != Some("file") {
            continue;
        }
        found = true;
        let mut tmp = tokio::fs::File::create(&temp_path)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to stage upload: {e}")))?;
        while let Some(chunk) = field
            .chunk()
            .await
            .map_err(|e| AppError::BadRequest(format!("Read error: {e}")))?
        {
            file_size += chunk.len() as u64;
            if file_size > MAX_ABSOLUTE_BYTES {
                tokio::fs::remove_file(&temp_path).await.ok();
                return Err(AppError::BadRequest(format!(
                    "File too large (max {} MB)",
                    MAX_ABSOLUTE_BYTES / (1024 * 1024)
                )));
            }
            tmp.write_all(&chunk)
                .await
                .map_err(|e| AppError::Internal(format!("Write error: {e}")))?;
        }
        tmp.flush()
            .await
            .map_err(|e| AppError::Internal(format!("Write error: {e}")))?;
        break;
    }

    if !found || file_size == 0 {
        tokio::fs::remove_file(&temp_path).await.ok();
        return Err(AppError::BadRequest("No file provided".into()));
    }

    // Sniff + validate from the staged file, never from client metadata.
    let mut header = vec![0u8; 32];
    let read = {
        let mut f = tokio::fs::File::open(&temp_path)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to read upload: {e}")))?;
        f.read(&mut header)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to read upload: {e}")))?
    };
    header.truncate(read);
    let detected = match detect(&header) {
        Some(d) => d,
        None => {
            tokio::fs::remove_file(&temp_path).await.ok();
            return Err(AppError::BadRequest(
                "Unsupported file type. Only JPEG/PNG/GIF/WebP images and MP4/WebM/OGG video are allowed."
                    .into(),
            ));
        }
    };

    let (mime, ext, width, height) = match detected {
        Detected::Image { mime, ext } => {
            if file_size > MAX_IMAGE_BYTES {
                tokio::fs::remove_file(&temp_path).await.ok();
                return Err(AppError::BadRequest("Image exceeds the 10 MB limit".into()));
            }
            let (w, h) = match image_dimensions(&temp_path) {
                Ok(v) => v,
                Err(e) => {
                    tokio::fs::remove_file(&temp_path).await.ok();
                    return Err(e);
                }
            };
            (mime, ext, w, h)
        }
        Detected::Video { mime, ext } => {
            if file_size > MAX_VIDEO_BYTES {
                tokio::fs::remove_file(&temp_path).await.ok();
                return Err(AppError::BadRequest("Video exceeds the 100 MB limit".into()));
            }
            (mime, ext, None, None)
        }
    };

    let object_key = format!(
        "media/{}/{}.{}",
        state.config.domain,
        Uuid::new_v4(),
        ext
    );

    let result = if !state.config.s3_enabled {
        let file_path = format!("./uploads/{}", object_key);
        if let Some(parent) = Path::new(&file_path).parent() {
            std::fs::create_dir_all(parent).ok();
        }
        // Rename first (atomic on one filesystem); TMPDIR may live on a
        // different device than ./uploads (EXDEV under systemd), so fall
        // back to copy + remove.
        if tokio::fs::rename(&temp_path, &file_path).await.is_err() {
            tokio::fs::copy(&temp_path, &file_path)
                .await
                .map_err(|e| AppError::Internal(format!("Failed to save file: {e}")))?;
            tokio::fs::remove_file(&temp_path).await.ok();
        }
        if state.config.s3_public_base_url.is_empty() {
            format!("/uploads/{}", object_key)
        } else {
            format!("{}/{}", state.config.s3_public_base_url, object_key)
        }
    } else {
        let credentials = aws_sdk_s3::config::Credentials::new(
            &state.config.s3_access_key,
            &state.config.s3_secret_key,
            None,
            None,
            "static",
        );
        let s3_config = aws_sdk_s3::Config::builder()
            .behavior_version(aws_sdk_s3::config::BehaviorVersion::latest())
            .endpoint_url(&state.config.s3_endpoint)
            .region(aws_sdk_s3::config::Region::new("us-east-1"))
            .credentials_provider(credentials)
            .force_path_style(true)
            .build();
        let client = aws_sdk_s3::Client::from_conf(s3_config);
        let bytes = tokio::fs::read(&temp_path)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to read upload: {e}")))?;
        tokio::fs::remove_file(&temp_path).await.ok();
        let body = aws_sdk_s3::primitives::ByteStream::from(bytes);
        client
            .put_object()
            .bucket(&state.config.s3_bucket)
            .key(&object_key)
            .body(body)
            .content_type(mime)
            .send()
            .await
            .map_err(|e| AppError::Internal(format!("S3 upload failed: {e}")))?;

        let base = if state.config.s3_public_base_url.is_empty() {
            state.config.s3_endpoint.trim_end_matches('/').to_string()
        } else {
            state.config.s3_public_base_url.trim_end_matches('/').to_string()
        };
        format!("{}/{}/{}", base, state.config.s3_bucket, object_key)
    };

    let _ = db::media::MediaRow::create_for_user(
        &state.db,
        user_id,
        &result,
        None,
        mime,
        width,
        height,
        None,
        Some(file_size as i64),
    )
    .await;

    Ok(Json(MediaUploadResponse {
        url: result,
        mime_type: mime.to_string(),
        width,
        height,
    }))
}
