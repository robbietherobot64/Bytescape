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

use axum::extract::{Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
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
