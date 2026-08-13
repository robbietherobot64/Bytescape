//! Media gallery API (FR-12, BYTES-57).
//!
//! GET /api/media — merged media stream from two sources:
//!   - live Bluesky posts (`appview_posts.embeds`: images, video, and
//!     record_with_media variants),
//!   - imported archive posts (`archive_posts.media_urls`, served through
//!     /api/blobs/{cid}).
//!
//! Every returned row is a single media item (one image or one video) so the
//! type filter (image | video) is exact even for posts that mix both. Filters:
//! `source` (bluesky | facebook | instagram | threads) and `media_type`
//! (image | video); cursor pagination by `created_at` (descending).
//!
//! Imported posts classify per-CID from the IPLD block magic bytes when the
//! post mixes image and video (`content_type = 'mixed'`); posts whose type is
//! already known (`image`/`video`) skip the block read entirely.

use axum::extract::{Multipart, Query, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::db::pds::PdsIpldBlockRow;
use crate::error::{AppError, AppResult};
use crate::pds::cid::Cid;
use crate::pds::tid;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct MediaParams {
    /// Source filter: bluesky | facebook | instagram | threads
    pub source: Option<String>,
    /// Media type filter: image | video
    pub media_type: Option<String>,
    /// Cursor: RFC3339 `created_at` of the last item on the previous page
    pub cursor: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: i64,
}

fn default_limit() -> i64 {
    60
}

#[derive(Debug, Serialize)]
pub struct MediaItem {
    /// Stable per-item id (post uri + media index within the post)
    pub id: String,
    /// Post the media belongs to (at:// URI)
    pub post_uri: String,
    pub cid: String,
    /// bluesky | facebook | instagram | threads
    pub source: String,
    /// image | video
    pub media_type: String,
    /// Full media URL: Bluesky CDN fullsize / m3u8 playlist, or
    /// `/api/blobs/{cid}` for imported media
    pub url: String,
    /// Thumbnail URL for grid cells (same as `url` for imported media)
    pub thumb_url: Option<String>,
    pub alt: Option<String>,
    /// Post text (snippet for the lightbox)
    pub text: Option<String>,
    pub author_handle: String,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct MediaResponse {
    pub items: Vec<MediaItem>,
    pub cursor: Option<String>,
}

/// GET /api/media
///
/// Merged reverse-chronological media stream (FR-12). `source` and
/// `media_type` filter inside the merged subquery (bound as parameters, never
/// interpolated); cursor is a keyset on `created_at` like the vault/feed.
pub async fn get_media(
    State(state): State<AppState>,
    Query(params): Query<MediaParams>,
) -> AppResult<Json<MediaResponse>> {
    let limit = params.limit.clamp(1, 100);

    let rows: Vec<(
        String,
        String,
        String,
        String,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
        chrono::DateTime<chrono::Utc>,
    )> = sqlx::query_as(
        r#"
        SELECT item_id, post_uri, cid, source, media_type, url, thumb_url, alt, text,
               author_handle, created_at
        FROM (
            -- Live Bluesky posts: one row per embedded image
            SELECT p.uri || '/img/' || img_idx::text AS item_id,
                   p.uri AS post_uri,
                   p.cid,
                   'bluesky' AS source,
                   'image' AS media_type,
                   COALESCE(img->>'fullsize', img->>'thumb', '') AS url,
                   img->>'thumb' AS thumb_url,
                   img->>'alt' AS alt,
                   NULLIF(p.text, '') AS text,
                   COALESCE(p.author_handle, p.author_did) AS author_handle,
                   p.created_at
            FROM appview_posts p
            CROSS JOIN LATERAL jsonb_array_elements(
                CASE WHEN p.embeds ? 'images' THEN p.embeds->'images'
                     WHEN p.embeds ? 'record_with_media'
                          AND p.embeds->'record_with_media'->'media' ? 'images'
                          THEN p.embeds->'record_with_media'->'media'->'images'
                     ELSE '[]'::jsonb END
            ) WITH ORDINALITY AS imgs(img, img_idx)

            UNION ALL

            -- Live Bluesky posts: one row per embedded video
            SELECT p.uri || '/video' AS item_id,
                   p.uri AS post_uri,
                   p.cid,
                   'bluesky' AS source,
                   'video' AS media_type,
                   COALESCE(video->>'playlist', '') AS url,
                   video->>'thumbnail' AS thumb_url,
                   video->>'alt' AS alt,
                   NULLIF(p.text, '') AS text,
                   COALESCE(p.author_handle, p.author_did) AS author_handle,
                   p.created_at
            FROM appview_posts p
            CROSS JOIN LATERAL (
                SELECT CASE
                           WHEN p.embeds ? 'video' THEN p.embeds->'video'
                           WHEN p.embeds ? 'record_with_media'
                                AND p.embeds->'record_with_media'->'media' ? 'video'
                                THEN p.embeds->'record_with_media'->'media'->'video'
                           ELSE NULL
                       END AS video
            ) v
            WHERE v.video IS NOT NULL

            UNION ALL

            -- Imported archive posts: one row per media CID. Per-item type:
            -- known post types classify directly; mixed posts sniff the IPLD
            -- block magic bytes (MP4/QuickTime 'ftyp' at offset 4, WebM/EBML
            -- 0x1A45DFA3) so the type filter stays exact.
            SELECT ap.uri || '/m/' || media_idx::text AS item_id,
                   ap.uri AS post_uri,
                   ap.cid,
                   COALESCE(ap.source_platform, 'archive') AS source,
                   CASE
                       WHEN ap.content_type = 'video' THEN 'video'
                       WHEN ap.content_type = 'image' OR ap.content_type IS NULL THEN 'image'
                       ELSE COALESCE((
                           SELECT CASE
                                      WHEN encode(substring(b.data from 1 for 12), 'hex') LIKE '____66747970%'
                                        OR encode(substring(b.data from 1 for 4), 'hex') = '1a45dfa3'
                                      THEN 'video' ELSE 'image'
                                  END
                           FROM pds_ipld_blocks b
                           WHERE b.cid = m
                       ), 'image')
                   END AS media_type,
                   '/api/blobs/' || btrim(m, '"') AS url,
                   '/api/blobs/' || btrim(m, '"') AS thumb_url,
                   NULL AS alt,
                   NULLIF(ap.content_text, '') AS text,
                   COALESCE(dh.handle, ap.author_did) AS author_handle,
                   COALESCE(ap.original_ts, ap.created_at) AS created_at
            FROM archive_posts ap
            CROSS JOIN LATERAL unnest(ap.media_urls) WITH ORDINALITY AS media(m, media_idx)
            LEFT JOIN appview_did_handle dh ON ap.author_did = dh.did
            WHERE ap.media_urls IS NOT NULL
              AND cardinality(ap.media_urls) > 0
        ) merged
        WHERE ($1::text IS NULL OR merged.source = $1)
          AND ($2::text IS NULL OR merged.media_type = $2)
          AND ($3::timestamptz IS NULL OR merged.created_at < $3::timestamptz)
        ORDER BY merged.created_at DESC NULLS LAST
        LIMIT $4
        "#,
    )
    .bind(params.source.as_deref())
    .bind(params.media_type.as_deref())
    .bind(params.cursor.as_deref())
    .bind(limit + 1)
    .fetch_all(&state.db)
    .await?;

    let has_more = rows.len() as i64 > limit;
    let items: Vec<MediaItem> = rows
        .into_iter()
        .take(limit as usize)
        .map(|r| MediaItem {
            id: r.0,
            post_uri: r.1,
            cid: r.2,
            source: r.3,
            media_type: r.4,
            url: r.5,
            thumb_url: r.6,
            alt: r.7,
            text: r.8,
            author_handle: r.9,
            created_at: r.10.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        })
        .collect();

    let cursor = if has_more {
        items.last().map(|i| i.created_at.clone())
    } else {
        None
    };

    Ok(Json(MediaResponse { items, cursor }))
}

// ── Media upload (FR-13 attachments) ────────────────────────────────

/// Maximum accepted upload size (bytes) — 15 MiB, generous for images.
const MAX_UPLOAD_BYTES: usize = 15 * 1024 * 1024;

#[derive(Debug, Serialize)]
pub struct UploadResponse {
    /// Blob CID — reference this in POST /api/feed/post `images[].cid`.
    pub cid: String,
    /// Serve path: `/api/blobs/{cid}`.
    pub url: String,
    pub mime_type: String,
    pub size: usize,
    pub alt: Option<String>,
}

/// POST /api/media/upload
///
/// Upload a media attachment for the composer (FR-13). Accepts a multipart
/// `file` field (image/*) plus optional `alt`. Bytes are content-addressed
/// into the IPLD block store and served via `/api/blobs/{cid}`; the returned
/// CID is embedded into the post on creation.
pub async fn upload_media(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> AppResult<Json<UploadResponse>> {
    // Auth-gate: compose requires a session; resolve the owning DID for the
    // block row. Anonymous uploads are rejected.
    let user_id = crate::api::profile::viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| AppError::Auth("Login required".into()))?;
    let did = sqlx::query_scalar::<_, Option<String>>("SELECT did FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&state.db)
        .await?
        .flatten()
        .unwrap_or_else(|| format!("did:web:user-{user_id}"));

    let mut data: Option<Vec<u8>> = None;
    let mut alt: Option<String> = None;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("multipart read error: {e}")))?
    {
        match field.name().unwrap_or("") {
            "file" => {
                let bytes = field
                    .bytes()
                    .await
                    .map_err(|e| AppError::BadRequest(format!("file read error: {e}")))?;
                if bytes.is_empty() {
                    return Err(AppError::BadRequest("uploaded file is empty".into()));
                }
                if bytes.len() > MAX_UPLOAD_BYTES {
                    return Err(AppError::BadRequest(format!(
                        "file exceeds the {} MiB upload limit",
                        MAX_UPLOAD_BYTES / (1024 * 1024)
                    )));
                }
                data = Some(bytes.to_vec());
            }
            "alt" => alt = field.text().await.ok(),
            _ => {}
        }
    }

    let bytes = data.ok_or_else(|| AppError::BadRequest("missing 'file' field".into()))?;

    // Only image attachments are supported by the v1 composer (FR-13).
    let mime = mime_from_bytes(&bytes);
    if !mime.starts_with("image/") {
        return Err(AppError::BadRequest(
            "unsupported media type — attach an image (JPEG, PNG, GIF, WebP)".into(),
        ));
    }

    let cid = Cid::new_dag_cbor_sha256(&bytes).to_string();
    PdsIpldBlockRow::put(&state.db, &cid, &did, &bytes, &tid::generate_tid())
        .await
        .map_err(AppError::Database)?;

    Ok(Json(UploadResponse {
        url: format!("/api/blobs/{cid}"),
        cid,
        mime_type: mime.to_string(),
        size: bytes.len(),
        alt,
    }))
}

/// Sniff a media content type from magic bytes. Shared with the feed post
/// handler (cross-post media re-upload) and the blob route.
pub(crate) fn mime_from_bytes(data: &[u8]) -> &'static str {
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if data.starts_with(b"GIF8") {
        "image/gif"
    } else if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        "image/webp"
    } else if data.len() >= 12 && &data[4..8] == b"ftyp" {
        "video/mp4"
    } else {
        "application/octet-stream"
    }
}
