//! Profile API endpoints for the v2 frontend.
//!
//! Serves the customizable profile screen (FR-9): identity, widget layout,
//! per-widget themes, interests, profile feed (FR-11), follow actions (FR-10),
//! the visitor counter (round-3 decision: page-load counter, owner included),
//! and the wall (FR-24, launch scope — app-DB records).
//!
//! Widget/layout persistence is an app-DB concern for BOTH user classes
//! (AD-01b): only identity fields follow the PDS/XRPC split, and that split is
//! invisible here — the frontend just calls this API.

use axum::extract::{Path, Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::AppState;

// ── Auth helper ─────────────────────────────────────────────────────
//
// The v2 auth endpoints are stubbed (BYTES-42 landed the OAuth flow, session
// issuance is a follow-up). We still parse the Bearer token so viewer-relative
// fields (is_own, is_following, follow actions) work the moment sessions land.
// Anonymous viewing is always allowed (FR-9).

/// Decode the viewer user id from an optional Bearer token.
/// Returns `None` for anonymous requests or undecodable tokens.
/// `pub(crate)` — shared with `api::settings` (BYTES-54).
pub(crate) fn viewer_id_from_headers(
    state: &AppState,
    headers: &axum::http::HeaderMap,
) -> Option<Uuid> {
    let auth = headers.get(axum::http::header::AUTHORIZATION)?.to_str().ok()?;
    let token = auth.strip_prefix("Bearer ")?;
    let mut validation = jsonwebtoken::Validation::default();
    validation.validate_exp = true;
    let data = jsonwebtoken::decode::<serde_json::Value>(
        token,
        &jsonwebtoken::DecodingKey::from_secret(state.config.jwt_secret.as_bytes()),
        &validation,
    )
    .ok()?;
    let sub = data.claims.get("sub")?.as_str()?;
    Uuid::parse_str(sub).ok()
}

// ── Response shapes ─────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct ProfileResponse {
    pub id: String,
    pub username: String,
    pub display_name: Option<String>,
    pub user_type: String,
    pub did: Option<String>,
    pub bio: Option<String>,
    pub avatar_url: Option<String>,
    pub header_url: Option<String>,
    pub location: Option<String>,
    pub website: Option<String>,
    pub pronouns: Option<String>,
    pub birthday: Option<String>,
    pub relationship_status: Option<String>,
    pub occupation: Option<String>,
    pub interests: Vec<String>,
    pub theme: Option<serde_json::Value>,
    pub theme_app_wide: bool,
    pub custom_css: Option<String>,
    pub widget_layout: Option<serde_json::Value>,
    pub widget_themes: Option<serde_json::Value>,
    pub custom_profile_fields: Option<serde_json::Value>,
    pub status: String,
    pub visitor_count: i64,
    pub stats: ProfileStats,
    /// True when the viewer is the profile owner
    pub is_own: bool,
    /// True when the viewer follows this profile
    pub is_following: bool,
    // ── Frontend-contract aliases (widgets read these; the nested `stats`
    //    object alone left every stat rendering as undefined) ──
    pub posts_count: i64,
    pub followers_count: i64,
    pub following_count: i64,
    /// Alias of `is_own` — the widget grid gates edit controls and the
    /// import [+] button on `profile.is_own_profile`.
    pub is_own_profile: bool,
}

#[derive(Debug, Serialize)]
pub struct ProfileStats {
    pub posts: i64,
    pub followers: i64,
    pub following: i64,
}

#[derive(Debug, Serialize)]
pub struct ProfilePost {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub author_handle: String,
    pub text: String,
    pub created_at: String,
    pub embeds: Option<serde_json::Value>,
    /// Media blob CIDs for imported posts (resolved via /api/blobs/{cid});
    /// `None` for live posts (media lives inside `embeds`).
    pub media_urls: Option<Vec<String>>,
    /// "live" (app.bsky.feed.post) or "imported" (com.bytescape.archive.post)
    pub source: String,
    /// Platform for imported posts: facebook | instagram | threads
    pub source_platform: Option<String>,
    pub like_count: i32,
    pub repost_count: i32,
    pub reply_count: i32,
}

#[derive(Debug, Serialize)]
pub struct ProfileFeedResponse {
    /// Frontend contract: `items` (WidgetPosts reads `data.items`).
    pub items: Vec<ProfilePost>,
    pub cursor: Option<String>,
    /// Frontend contract: pagination flag.
    pub has_more: bool,
}

#[derive(Debug, Serialize)]
pub struct FollowEntry {
    pub did: String,
    pub handle: String,
    pub display_name: Option<String>,
    /// Frontend contract: `avatar` (FollowingView reads `f.avatar`).
    #[serde(rename = "avatar")]
    pub avatar_url: Option<String>,
    /// Frontend contract: `username` (FollowingView reads `f.username`).
    pub username: String,
    /// Frontend contract: `is_local` (FollowingView reads `f.is_local`).
    pub is_local: bool,
}

#[derive(Debug, Serialize)]
pub struct CommentEntry {
    pub id: String,
    pub author_handle: String,
    pub author_display_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub text: String,
    pub media_urls: Option<Vec<String>>,
    pub created_at: String,
    /// True when the viewer is the profile owner (may delete)
    pub deletable: bool,
}

// ── Row structs ─────────────────────────────────────────────────────

#[derive(Debug, sqlx::FromRow)]
struct ProfileRow {
    pub id: Uuid,
    pub username: String,
    pub display_name: Option<String>,
    pub user_type: String,
    pub did: Option<String>,
    pub bio: Option<String>,
    pub avatar_url: Option<String>,
    pub header_url: Option<String>,
    pub location: Option<String>,
    pub website: Option<String>,
    pub pronouns: Option<String>,
    pub birthday: Option<String>,
    pub interests: Option<Vec<String>>,
    pub theme: Option<serde_json::Value>,
    pub theme_app_wide: bool,
    pub custom_css: Option<String>,
    pub widget_layout: Option<serde_json::Value>,
    pub widget_themes: Option<serde_json::Value>,
    pub custom_profile_fields: Option<serde_json::Value>,
    pub status: String,
    pub visitor_count: i64,
}

#[derive(Debug, sqlx::FromRow)]
struct FeedRow {
    pub uri: String,
    pub cid: String,
    pub author_did: String,
    pub author_handle: Option<String>,
    pub text: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub embeds: Option<serde_json::Value>,
    pub media_urls: Option<Vec<String>>,
    pub source: String,
    pub source_platform: Option<String>,
    pub like_count: i32,
    pub repost_count: i32,
    pub reply_count: i32,
}

#[derive(Debug, sqlx::FromRow)]
struct CommentRow {
    pub id: Uuid,
    pub author_handle: String,
    pub author_display_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub text: String,
    pub media_urls: Option<Vec<String>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, sqlx::FromRow)]
struct WallRow {
    pub id: Uuid,
    pub author_handle: String,
    pub author_display_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub text: String,
    pub media_urls: Option<Vec<String>>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub promoted_uri: Option<String>,
}

// ── Helpers ─────────────────────────────────────────────────────────

/// Resolve a handle to a user row. Bytescape users match `users.username`;
/// Bluesky-hosted users fall back to the AppView handle index.
async fn find_profile_by_handle(
    state: &AppState,
    handle: &str,
) -> AppResult<Option<ProfileRow>> {
    let clean = handle.trim_start_matches('@').to_lowercase();
    let row = sqlx::query_as::<_, ProfileRow>(
        "SELECT id, username, display_name, user_type, did, bio, avatar_url, header_url,
                location, website, pronouns, birthday::text, interests, theme, theme_app_wide,
                custom_css, widget_layout, widget_themes, custom_profile_fields,
                status, visitor_count
         FROM users
         WHERE LOWER(username) = $1",
    )
    .bind(&clean)
    .fetch_optional(&state.db)
    .await?;

    if row.is_some() {
        return Ok(row);
    }

    // Bluesky-hosted: resolve via the AppView handle index, then look up by DID.
    let did: Option<String> = sqlx::query_scalar(
        "SELECT did FROM appview_did_handle WHERE LOWER(handle) = $1",
    )
    .bind(&clean)
    .fetch_optional(&state.db)
    .await?;

    let Some(did) = did else { return Ok(None) };

    sqlx::query_as::<_, ProfileRow>(
        "SELECT id, username, display_name, user_type, did, bio, avatar_url, header_url,
                location, website, pronouns, birthday::text, interests, theme, theme_app_wide,
                custom_css, widget_layout, widget_themes, custom_profile_fields,
                status, visitor_count
         FROM users
         WHERE did = $1",
    )
    .bind(&did)
    .fetch_optional(&state.db)
    .await
    .map_err(AppError::from)
}

async fn stats_for(state: &AppState, did: &str) -> AppResult<ProfileStats> {
    // AppView index (v0.2.0 canonical — populated by the firehose consumer
    // for local PDS commits and fast-path writes).
    let appview_posts: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM appview_posts WHERE author_did = $1",
    )
    .bind(did)
    .fetch_one(&state.db)
    .await?;

    let appview_followers: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM appview_follows WHERE subject_did = $1",
    )
    .bind(did)
    .fetch_one(&state.db)
    .await?;

    let appview_following: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM appview_follows WHERE actor_did = $1",
    )
    .bind(did)
    .fetch_one(&state.db)
    .await?;

    // Legacy v1 tables (pre-firehose): hold the user's real Bluesky data
    // (cached_posts, followers, follows) that the AppView index never
    // backfilled. Take the max of both sources so neither double-counts
    // nor under-reports once the firehose catches up.
    let user_id: Option<uuid::Uuid> = sqlx::query_scalar(
        "SELECT id FROM users WHERE did = $1",
    )
    .bind(did)
    .fetch_optional(&state.db)
    .await?;

    let (legacy_posts, legacy_followers, legacy_following) = match user_id {
        Some(uid) => {
            let posts: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM cached_posts WHERE user_id = $1",
            )
            .bind(uid)
            .fetch_one(&state.db)
            .await?;
            let followers: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM followers WHERE user_id = $1",
            )
            .bind(uid)
            .fetch_one(&state.db)
            .await?;
            let following: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM follows WHERE follower_id = $1",
            )
            .bind(uid)
            .fetch_one(&state.db)
            .await?;
            (posts, followers, following)
        }
        None => (0, 0, 0),
    };

    let mut stats = ProfileStats {
        posts: appview_posts.max(legacy_posts),
        followers: appview_followers.max(legacy_followers),
        following: appview_following.max(legacy_following),
    };

    // Bluesky-hosted users: the AppView index only covers local PDS commits,
    // so a user's real Bluesky graph (posts/followers/following on bsky.social)
    // is invisible to it. Fetch live from the public Bluesky AppView (no auth
    // needed for public profiles), cached in linked_accounts.metadata with a
    // 1-hour TTL (v1 pattern). Network failure degrades to the local counts.
    if did.starts_with("did:plc:") {
        if let Some(live) = cached_live_bluesky_stats(&state.db, did).await {
            stats = ProfileStats {
                posts: stats.posts.max(live.posts),
                followers: stats.followers.max(live.followers),
                following: stats.following.max(live.following),
            };
        }
    }

    Ok(stats)
}

/// Live Bluesky stats for a `did:plc:` user, served from
/// `linked_accounts.metadata` when fresh (< 1h) and refreshed from the public
/// Bluesky AppView otherwise. Returns `None` on any failure so callers
/// degrade to local counts.
const STATS_TTL_SECS: i64 = 3600;

async fn cached_live_bluesky_stats(pool: &sqlx::PgPool, did: &str) -> Option<ProfileStats> {
    let row: Option<String> = sqlx::query_scalar(
        "SELECT metadata::text FROM linked_accounts WHERE provider = 'bluesky' AND external_id = $1",
    )
    .bind(did)
    .fetch_optional(pool)
    .await
    .ok()?;

    let metadata: serde_json::Value = row
        .and_then(|m| serde_json::from_str(&m).ok())
        .unwrap_or(serde_json::Value::Null);

    let fresh = metadata["stats_cached_at"]
        .as_str()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|t| chrono::Utc::now().timestamp() - t.timestamp() < STATS_TTL_SECS)
        .unwrap_or(false);
    let has_all = ["followers", "following", "posts_count"]
        .iter()
        .all(|k| metadata[*k].as_i64().is_some());

    if has_all && fresh {
        return Some(ProfileStats {
            posts: metadata["posts_count"].as_i64().unwrap_or(0),
            followers: metadata["followers"].as_i64().unwrap_or(0),
            following: metadata["following"].as_i64().unwrap_or(0),
        });
    }

    // Stale or absent — refresh live from the public AppView.
    tracing::info!(did, "fetching live Bluesky stats (cache miss)");
    let live = fetch_live_bluesky_stats(did).await?;
    tracing::info!(did, posts = live.posts, followers = live.followers, following = live.following, "live Bluesky stats fetched");
    let patch = serde_json::json!({
        "followers": live.followers,
        "following": live.following,
        "posts_count": live.posts,
        "stats_cached_at": chrono::Utc::now().to_rfc3339(),
    });
    let _ = sqlx::query(
        "UPDATE linked_accounts
         SET metadata = metadata || $2, updated_at = now()
         WHERE provider = 'bluesky' AND external_id = $1",
    )
    .bind(did)
    .bind(&patch)
    .execute(pool)
    .await;
    Some(live)
}

/// Fetch a Bluesky user's public stats from the public AppView
/// (`app.bsky.actor.getProfile` on `public.api.bsky.app`). Returns `None`
/// on any network/parse error so callers degrade gracefully.
async fn fetch_live_bluesky_stats(did: &str) -> Option<ProfileStats> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build()
        .ok()?;
    let url = format!(
        "https://public.api.bsky.app/xrpc/app.bsky.actor.getProfile?actor={}",
        urlencoding::encode(did)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", "Bytescape/0.2 (+https://bytescape.social)")
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let json: serde_json::Value = resp.json().await.ok()?;
    Some(ProfileStats {
        posts: json["postsCount"].as_i64().unwrap_or(0),
        followers: json["followersCount"].as_i64().unwrap_or(0),
        following: json["followsCount"].as_i64().unwrap_or(0),
    })
}

fn profile_to_response(
    row: ProfileRow,
    stats: ProfileStats,
    viewer_id: Option<Uuid>,
    is_following: bool,
) -> ProfileResponse {
    let is_own = viewer_id == Some(row.id);
    let custom_fields = normalize_custom_fields(row.custom_profile_fields.clone());

    // Extract relationship_status and occupation from custom_profile_fields
    // so the frontend can read them as top-level profile properties.
    let (relationship_status, occupation) = if let Some(fields) = &custom_fields {
        let arr = fields.as_array();
        let rel = arr.and_then(|a| a.iter()
            .find(|f| f.get("key").and_then(|k| k.as_str()) == Some("relationship"))
            .and_then(|f| f.get("value").and_then(|v| v.as_str().map(str::to_string))));
        let occ = arr.and_then(|a| a.iter()
            .find(|f| f.get("key").and_then(|k| k.as_str()) == Some("occupation"))
            .and_then(|f| f.get("value").and_then(|v| v.as_str().map(str::to_string))));
        (rel, occ)
    } else {
        (None, None)
    };

    ProfileResponse {
        id: row.id.to_string(),
        username: row.username,
        display_name: row.display_name,
        user_type: row.user_type,
        did: row.did,
        bio: row.bio,
        avatar_url: row.avatar_url,
        header_url: row.header_url,
        location: row.location,
        website: row.website,
        pronouns: row.pronouns,
        birthday: row.birthday,
        relationship_status,
        occupation,
        interests: row.interests.unwrap_or_default(),
        theme: row.theme,
        theme_app_wide: row.theme_app_wide,
        custom_css: row.custom_css,
        widget_layout: row.widget_layout,
        widget_themes: row.widget_themes,
        custom_profile_fields: custom_fields,
        status: row.status,
        visitor_count: row.visitor_count,
        posts_count: stats.posts,
        followers_count: stats.followers,
        following_count: stats.following,
        stats,
        is_own,
        is_following,
        is_own_profile: is_own,
    }
}

/// Normalize `custom_profile_fields` to the frontend contract: an array of
/// `{ key, label, value, ... }` objects (spec 1.2 — v1 shape kept).
///
/// Legacy rows written by older handlers stored an object map
/// (`{"relationship": "…", "occupation": "…"}`); those are converted so every
/// consumer (ProfileHeader chips, AboutWidget, sections modal) can call
/// `.find(f => f.key === …)` unconditionally. `null` stays `null` so the
/// frontend's `?? []` default applies.
fn normalize_custom_fields(raw: Option<serde_json::Value>) -> Option<serde_json::Value> {
    match raw {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::Array(arr)) => Some(serde_json::Value::Array(arr)),
        Some(serde_json::Value::Object(map)) => {
            let arr: Vec<serde_json::Value> = map
                .into_iter()
                .map(|(k, v)| serde_json::json!({ "key": k, "label": k, "value": v }))
                .collect();
            Some(serde_json::Value::Array(arr))
        }
        Some(other) => Some(other),
    }
}

/// Upsert one field object into a `custom_profile_fields` array by `key`.
/// Matching entries keep their label/icon; the value is replaced.
fn upsert_custom_field(
    fields: &mut Vec<serde_json::Value>,
    item: serde_json::Value,
) {
    let key = item.get("key").and_then(|k| k.as_str()).map(str::to_string);
    if let Some(k) = &key {
        if let Some(existing) = fields.iter_mut().find(|f| f.get("key") == Some(&serde_json::Value::String(k.clone()))) {
            *existing = item;
            return;
        }
    }
    fields.push(item);
}

// ── GET /api/profile/{handle} ────────────────────────────────────────
//
// Public profile (FR-9: unauthenticated viewing allowed). Every page load
// increments the visitor counter — owner included (round-3 decision: it is a
// "times this page has been loaded" number, not unique-visitor analytics).

#[derive(Debug, Deserialize)]
pub struct ProfileParams {
    /// Set to "1" to skip the visitor-count increment (internal use)
    pub no_count: Option<String>,
}

pub async fn get_profile(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    Query(params): Query<ProfileParams>,
    headers: axum::http::HeaderMap,
) -> AppResult<Json<ProfileResponse>> {
    let viewer_id = viewer_id_from_headers(&state, &headers);
    let Some(row) = find_profile_by_handle(&state, &handle).await? else {
        return Err(AppError::NotFound(format!("Profile '{handle}' not found")));
    };

    if row.status == "deleted" {
        return Err(AppError::NotFound(format!("Profile '{handle}' is gone")));
    }

    // Visitor counter: increment on every page load unless explicitly skipped.
    if params.no_count.as_deref() != Some("1") {
        sqlx::query("UPDATE users SET visitor_count = visitor_count + 1 WHERE id = $1")
            .bind(row.id)
            .execute(&state.db)
            .await?;
    }

    let did = row.did.clone().unwrap_or_default();
    let stats = stats_for(&state, &did).await?;

    let is_following = match viewer_id {
        Some(vid) => {
            let viewer_did: String =
                sqlx::query_scalar("SELECT COALESCE(did, '') FROM users WHERE id = $1")
                    .bind(vid)
                    .fetch_optional(&state.db)
                    .await?
                    .unwrap_or_default();
            if !viewer_did.is_empty() && !did.is_empty() {
                let n: i64 = sqlx::query_scalar(
                    "SELECT COUNT(*) FROM appview_follows WHERE actor_did = $1 AND subject_did = $2",
                )
                .bind(&viewer_did)
                .bind(&did)
                .fetch_one(&state.db)
                .await?;
                n > 0
            } else {
                false
            }
        }
        None => false,
    };

    Ok(Json(profile_to_response(row, stats, viewer_id, is_following)))
}

// ── GET /api/profile/me ─────────────────────────────────────────────

pub async fn get_my_profile(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> AppResult<Json<ProfileResponse>> {
    let Some(viewer_id) = viewer_id_from_headers(&state, &headers) else {
        return Err(AppError::Auth("Not authenticated".into()));
    };

    let row = sqlx::query_as::<_, ProfileRow>(
        "SELECT id, username, display_name, user_type, did, bio, avatar_url, header_url,
                location, website, pronouns, birthday::text, interests, theme, theme_app_wide,
                custom_css, widget_layout, widget_themes, custom_profile_fields,
                status, visitor_count
         FROM users WHERE id = $1",
    )
    .bind(viewer_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".into()))?;

    let did = row.did.clone().unwrap_or_default();
    let stats = stats_for(&state, &did).await?;
    Ok(Json(profile_to_response(row, stats, Some(viewer_id), false)))
}

// ── PUT /api/profile/me ─────────────────────────────────────────────
//
// The v1 save path, kept verbatim (decision 2026-08-09): identity fields +
// widget_layout + widget_themes + theme + interests all write to the app DB.

#[derive(Debug, Deserialize, Default)]
pub struct UpdateProfileRequest {
    pub display_name: Option<String>,
    pub bio: Option<String>,
    pub avatar_url: Option<String>,
    pub header_url: Option<String>,
    pub location: Option<String>,
    pub website: Option<String>,
    pub pronouns: Option<String>,
    pub birthday: Option<String>,
    pub relationship: Option<String>,
    pub occupation: Option<String>,
    pub interests: Option<Vec<String>>,
    pub theme: Option<serde_json::Value>,
    pub theme_app_wide: Option<bool>,
    /// `None` = field absent (keep existing); `Some(None)` = explicit null
    /// (clear); `Some(Some(s))` = new value (write-boundary sanitized).
    #[serde(default, deserialize_with = "crate::api::settings::deserialize_custom_css")]
    pub custom_css: Option<Option<String>>,
    pub widget_layout: Option<serde_json::Value>,
    pub widget_themes: Option<serde_json::Value>,
    pub custom_profile_fields: Option<serde_json::Value>,
}

pub async fn update_my_profile(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(req): Json<UpdateProfileRequest>,
) -> AppResult<Json<ProfileResponse>> {
    let Some(viewer_id) = viewer_id_from_headers(&state, &headers) else {
        return Err(AppError::Auth("Not authenticated".into()));
    };

    // custom_css write-boundary hygiene (BYTES-54); the authoritative
    // allowlist sanitizer runs client-side at injection time. Absent → keep,
    // null/empty → clear (CASE below), string → sanitized value.
    let (css_set, css_value) = match req.custom_css {
        None => (false, None),
        Some(None) => (true, None),
        Some(Some(raw)) => {
            let cleaned = crate::api::settings::sanitize_custom_css(&raw)?;
            let value = if cleaned.trim().is_empty() {
                None
            } else {
                Some(cleaned)
            };
            (true, value)
        }
    };

    // relationship/occupation live in custom_profile_fields (app DB), merged
    // with any existing custom sections. Storage contract is an ARRAY of
    // `{key,label,value,...}` objects (frontend contract, spec 1.2); legacy
    // object-map values are converted on read.
    let existing_fields: serde_json::Value = sqlx::query_scalar(
        "SELECT COALESCE(custom_profile_fields, '[]'::jsonb) FROM users WHERE id = $1",
    )
    .bind(viewer_id)
    .fetch_optional(&state.db)
    .await?
    .unwrap_or_else(|| serde_json::json!([]));

    let mut fields: Vec<serde_json::Value> = match existing_fields {
        serde_json::Value::Array(arr) => arr,
        serde_json::Value::Object(map) => map
            .into_iter()
            .map(|(k, v)| serde_json::json!({ "key": k, "label": k, "value": v }))
            .collect(),
        _ => vec![],
    };

    if let Some(rel) = req.relationship {
        upsert_custom_field(&mut fields, serde_json::json!({
            "key": "relationship", "label": "Relationship", "value": rel
        }));
    }
    if let Some(occ) = req.occupation {
        upsert_custom_field(&mut fields, serde_json::json!({
            "key": "occupation", "label": "Occupation", "value": occ
        }));
    }
    if let Some(custom) = req.custom_profile_fields {
        if let Some(arr) = custom.as_array() {
            for item in arr {
                upsert_custom_field(&mut fields, item.clone());
            }
        } else if let Some(obj) = custom.as_object() {
            for (k, v) in obj {
                upsert_custom_field(&mut fields, serde_json::json!({ "key": k, "label": k, "value": v }));
            }
        }
    }

    let fields_json = serde_json::Value::Array(fields);

    sqlx::query(
        "UPDATE users SET
            display_name = COALESCE($2, display_name),
            bio = COALESCE($3, bio),
            avatar_url = COALESCE($4, avatar_url),
            header_url = COALESCE($5, header_url),
            location = COALESCE($6, location),
            website = COALESCE($7, website),
            pronouns = COALESCE($8, pronouns),
            birthday = COALESCE($9::date, birthday),
            interests = COALESCE($10, interests),
            theme = COALESCE($11, theme),
            theme_app_wide = COALESCE($12, theme_app_wide),
            custom_css = CASE WHEN $16 THEN $17 ELSE custom_css END,
            widget_layout = COALESCE($13, widget_layout),
            widget_themes = COALESCE($14, widget_themes),
            custom_profile_fields = $15,
            updated_at = NOW()
         WHERE id = $1",
    )
    .bind(viewer_id)
    .bind(&req.display_name)
    .bind(&req.bio)
    .bind(&req.avatar_url)
    .bind(&req.header_url)
    .bind(&req.location)
    .bind(&req.website)
    .bind(&req.pronouns)
    .bind(&req.birthday)
    .bind(&req.interests)
    .bind(&req.theme)
    .bind(&req.theme_app_wide)
    .bind(&req.widget_layout)
    .bind(&req.widget_themes)
    .bind(&fields_json)
    .bind(css_set)
    .bind(&css_value)
    .execute(&state.db)
    .await?;

    let row = sqlx::query_as::<_, ProfileRow>(
        "SELECT id, username, display_name, user_type, did, bio, avatar_url, header_url,
                location, website, pronouns, birthday::text, interests, theme, theme_app_wide,
                custom_css, widget_layout, widget_themes, custom_profile_fields,
                status, visitor_count
         FROM users WHERE id = $1",
    )
    .bind(viewer_id)
    .fetch_one(&state.db)
    .await?;

    let did = row.did.clone().unwrap_or_default();
    let stats = stats_for(&state, &did).await?;
    Ok(Json(profile_to_response(row, stats, Some(viewer_id), false)))
}

// ── Profile feed ─────────────────────────────────────────────────────
//
// FR-11: unified chronological feed mixing app.bsky.feed.post (live) and
// com.bytescape.archive.post (imported), filterable by source/type.

#[derive(Debug, Deserialize)]
pub struct FeedParams {
    pub cursor: Option<String>,
    #[serde(default = "default_feed_limit")]
    pub limit: i64,
    /// Platform filter: facebook | instagram | threads
    pub source: Option<String>,
    /// Type filter: image | video | event | text
    pub content_type: Option<String>,
}

fn default_feed_limit() -> i64 {
    20
}

pub async fn get_profile_feed(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    Query(params): Query<FeedParams>,
) -> AppResult<Json<ProfileFeedResponse>> {
    let Some(row) = find_profile_by_handle(&state, &handle).await? else {
        return Err(AppError::NotFound(format!("Profile '{handle}' not found")));
    };
    let Some(did) = row.did else {
        return Ok(Json(ProfileFeedResponse { items: vec![], cursor: None, has_more: false }));
    };

    let limit = params.limit.clamp(1, 100);

    // Cursor must join the WHERE clause (before ORDER BY): keyset pagination
    // on created_at. We fetch `limit + 1` rows so `has_more` is honest (the
    // v1 load-more bug: the old query applied LIMIT before counting, so
    // `rows.len() > limit` was always false and the cursor never advanced).
    // The explicit `::timestamptz` cast keeps the bound text parameter
    // comparable with the timestamptz column (no implicit text→timestamptz
    // operator cast for extended-protocol parameters).
    let cursor_filter = match &params.cursor {
        Some(c) if !c.is_empty() => "AND COALESCE(created_at, 'epoch') < $2::timestamptz",
        _ => "",
    };

    // Unified chronological stream (FR-11): app.bsky.feed.post (live) UNION
    // com.bytescape.archive.post (imported). Each row carries a computed
    // `content_type` so the type filter applies to both sources uniformly;
    // live posts classify from their embeds, imported posts from their stored
    // content_type (migration 016) with a media-presence fallback.
    let mut sql = String::from(
        "SELECT uri, cid, author_did, author_handle, text, created_at, embeds,
                media_urls, source, source_platform, like_count, repost_count, reply_count
         FROM (
            SELECT p.uri, p.cid, p.author_did, p.author_handle, p.text, p.created_at,
                   p.embeds, NULL::text[] AS media_urls, 'live' AS source,
                   NULL::text AS source_platform,
                   CASE WHEN p.embeds IS NOT NULL AND p.embeds ? 'images' THEN 'image'
                        WHEN p.embeds IS NOT NULL AND p.embeds ? 'video' THEN 'video'
                        ELSE 'text' END AS content_type,
                   p.like_count, p.repost_count, p.reply_count
            FROM appview_posts p
            WHERE p.author_did = $1
            UNION ALL
            SELECT ap.uri, ap.cid, ap.author_did, dh.handle, COALESCE(ap.content_text, ''),
                   COALESCE(ap.original_ts, ap.created_at), '{}'::jsonb, ap.media_urls,
                   'imported' AS source, ap.source_platform,
                   COALESCE(ap.content_type,
                            CASE WHEN ap.media_urls IS NOT NULL AND cardinality(ap.media_urls) > 0
                                 THEN 'image' ELSE 'text' END),
                   0, 0, 0
            FROM archive_posts ap
            LEFT JOIN appview_did_handle dh ON ap.author_did = dh.did
            WHERE ap.author_did = $1
         ) merged WHERE 1 = 1",
    );

    // Source filter (FR-11): "bluesky" means live posts only; a platform name
    // (facebook | instagram | threads) means imported posts from that archive.
    if let Some(src) = &params.source {
        match src.as_str() {
            "bluesky" => sql.push_str(" AND source = 'live'"),
            s if !s.is_empty() => {
                let esc = s.replace('\'', "''");
                sql.push_str(&format!(" AND source_platform = '{esc}'"));
            }
            _ => {}
        }
    }

    // Content-type filter (FR-11): image | video | event | text. "event"
    // matches nothing in the post stream by design — events are
    // community.lexicon.calendar.event records, never feed posts — but the
    // filter is accepted so the UI's type dropdown always round-trips.
    if let Some(ct) = &params.content_type {
        match ct.as_str() {
            "image" | "video" | "text" => {
                let esc = ct.replace('\'', "''");
                sql.push_str(&format!(" AND content_type = '{esc}'"));
            }
            "event" => sql.push_str(" AND content_type = 'event'"),
            _ => {}
        }
    }

    sql.push_str(&format!(" {cursor_filter} ORDER BY created_at DESC LIMIT {}", limit + 1));

    let rows: Vec<FeedRow> = match &params.cursor {
        Some(c) if !c.is_empty() => {
            sqlx::query_as(&sql).bind(&did).bind(c).fetch_all(&state.db).await?
        }
        _ => sqlx::query_as(&sql).bind(&did).fetch_all(&state.db).await?,
    };

    let posts: Vec<ProfilePost> = rows
        .into_iter()
        .map(|r| ProfilePost {
            uri: r.uri,
            cid: r.cid,
            author_did: r.author_did,
            author_handle: r.author_handle.unwrap_or_default(),
            text: r.text,
            created_at: r.created_at.to_rfc3339(),
            embeds: r.embeds,
            media_urls: r.media_urls,
            source: r.source,
            source_platform: r.source_platform,
            like_count: r.like_count,
            repost_count: r.repost_count,
            reply_count: r.reply_count,
        })
        .collect();

    // Bluesky-hosted users: the local AppView index only covers PDS commits,
    // so their real post history is invisible. Fetch live from the public
    // Bluesky AppView (cached 1h) when local results are thin (< 5 posts).
    // Imported posts (source = 'imported') are local-only and always shown.
    // Merge local live posts (e.g. crossposted) with remote AppView data
    // instead of replacing — freshly crossposted posts may not yet appear
    // in the public AppView.
    let mut merged = posts;
    if merged.iter().filter(|p| p.source == "live").count() < 5 && did.starts_with("did:plc:") {
        if let Some(live) = cached_live_bluesky_feed(&state.db, &did).await {
            // Partition: imported stay, local live are preserved alongside remote.
            let mut imported = Vec::new();
            let mut local_live = Vec::new();
            let mut local_uris = std::collections::HashSet::new();
            for post in merged {
                if post.source == "imported" {
                    imported.push(post);
                } else {
                    local_uris.insert(post.uri.clone());
                    local_live.push(post);
                }
            }
            let mut result = imported;
            // Keep local live posts (crossposted, not yet visible in AppView).
            result.extend(local_live);
            // Add remote AppView posts, skipping any already present locally.
            for post in live {
                if !local_uris.contains(&post.uri) {
                    result.push(post);
                }
            }
            result.sort_by(|a, b| b.created_at.cmp(&a.created_at));
            merged = result;
        }
    }

    let has_more = merged.len() as i64 > limit;
    let items: Vec<ProfilePost> = merged.into_iter().take(limit as usize).collect();
    let cursor = if has_more {
        items.last().map(|p| p.created_at.clone())
    } else {
        None
    };

    Ok(Json(ProfileFeedResponse {
        items,
        cursor,
        has_more,
    }))
}

// ── Follow / unfollow ───────────────────────────────────────────────

pub async fn follow_profile(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    headers: axum::http::HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let Some(viewer_id) = viewer_id_from_headers(&state, &headers) else {
        return Err(AppError::Auth("Login required to follow".into()));
    };
    let Some(target) = find_profile_by_handle(&state, &handle).await? else {
        return Err(AppError::NotFound(format!("Profile '{handle}' not found")));
    };
    let Some(target_did) = target.did else {
        return Err(AppError::BadRequest("Profile has no DID".into()));
    };
    let viewer_did: String =
        sqlx::query_scalar("SELECT COALESCE(did, '') FROM users WHERE id = $1")
            .bind(viewer_id)
            .fetch_optional(&state.db)
            .await?
            .unwrap_or_default();
    if viewer_did.is_empty() {
        return Err(AppError::Auth("Login required to follow".into()));
    }

    if viewer_did == target_did {
        return Err(AppError::BadRequest("You cannot follow yourself".into()));
    }

    let uri = format!("at://{}/app.bsky.graph.follow/{}", viewer_did, uuid::Uuid::new_v4());
    let inserted = sqlx::query(
        "INSERT INTO appview_follows (uri, cid, actor_did, subject_did, created_at, indexed_at)
         VALUES ($1, $2, $3, $4, NOW(), NOW())
         ON CONFLICT (actor_did, subject_did) DO NOTHING",
    )
    .bind(&uri)
    .bind(&format!("bafy{}", uuid::Uuid::new_v4().simple()))
    .bind(&viewer_did)
    .bind(&target_did)
    .execute(&state.db)
    .await?;

    // Notify the followed user (FR-25 'follow'); skipped for already-following
    // (ON CONFLICT DO NOTHING → 0 rows) so re-follows don't re-notify.
    if inserted.rows_affected() > 0 {
        crate::api::notifications::insert_notification(
            &state,
            &target_did,
            "follow",
            &viewer_did,
            None,
            None,
        )
        .await;
    }

    Ok(Json(serde_json::json!({ "following": true })))
}

pub async fn unfollow_profile(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    headers: axum::http::HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let Some(viewer_id) = viewer_id_from_headers(&state, &headers) else {
        return Err(AppError::Auth("Login required to unfollow".into()));
    };
    let Some(target) = find_profile_by_handle(&state, &handle).await? else {
        return Err(AppError::NotFound(format!("Profile '{handle}' not found")));
    };
    let Some(target_did) = target.did else {
        return Err(AppError::BadRequest("Profile has no DID".into()));
    };
    let viewer_did: String =
        sqlx::query_scalar("SELECT COALESCE(did, '') FROM users WHERE id = $1")
            .bind(viewer_id)
            .fetch_optional(&state.db)
            .await?
            .unwrap_or_default();
    if viewer_did.is_empty() {
        return Err(AppError::Auth("Login required to unfollow".into()));
    }

    sqlx::query(
        "DELETE FROM appview_follows WHERE actor_did = $1 AND subject_did = $2",
    )
    .bind(&viewer_did)
    .bind(&target_did)
    .execute(&state.db)
    .await?;

    Ok(Json(serde_json::json!({ "following": false })))
}

// ── Followers / Following lists ─────────────────────────────────────

/// Live Bluesky graph lists for a `did:plc:` user, served from
/// `linked_accounts.metadata` when fresh (< 1h) and refreshed from the public
/// Bluesky AppView otherwise. Returns `None` on any failure so callers
/// degrade to the local index.
const GRAPH_TTL_SECS: i64 = 3600;

async fn cached_live_bluesky_graph(
    pool: &sqlx::PgPool,
    did: &str,
    kind: &str,
) -> Option<Vec<FollowEntry>> {
    let row: Option<String> = sqlx::query_scalar(
        "SELECT metadata::text FROM linked_accounts WHERE provider = 'bluesky' AND external_id = $1",
    )
    .bind(did)
    .fetch_optional(pool)
    .await
    .ok()?;

    let metadata: serde_json::Value = row
        .and_then(|m| serde_json::from_str(&m).ok())
        .unwrap_or(serde_json::Value::Null);

    let cache_key = format!("{kind}_cached_at");
    let fresh = metadata[cache_key.as_str()]
        .as_str()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|t| chrono::Utc::now().timestamp() - t.timestamp() < GRAPH_TTL_SECS)
        .unwrap_or(false);
    let list_key = format!("{kind}_list");
    if fresh {
        if let Some(arr) = metadata[list_key.as_str()].as_array() {
            let entries: Vec<FollowEntry> = arr
                .iter()
                .filter_map(|v| {
                    Some(FollowEntry {
                        did: v.get("did")?.as_str()?.to_string(),
                        handle: v.get("handle")?.as_str()?.to_string(),
                        display_name: v.get("display_name").and_then(|x| x.as_str()).map(str::to_string),
                        avatar_url: v.get("avatar").and_then(|x| x.as_str()).map(str::to_string),
                        username: v.get("handle")?.as_str()?.to_string(),
                        is_local: v.get("did")?.as_str()?.starts_with("did:web:"),
                    })
                })
                .collect();
            if !entries.is_empty() {
                return Some(entries);
            }
        }
    }

    // Stale or absent — refresh live from the public AppView.
    let method = if kind == "followers" {
        "app.bsky.graph.getFollowers"
    } else {
        "app.bsky.graph.getFollows"
    };
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build()
        .ok()?;
    let url = format!(
        "https://public.api.bsky.app/xrpc/{}?actor={}&limit=100",
        method,
        urlencoding::encode(did)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", "Bytescape/0.2 (+https://bytescape.social)")
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let json: serde_json::Value = resp.json().await.ok()?;
    let actors = json["followers"].as_array().or_else(|| json["follows"].as_array())?;

    let entries: Vec<FollowEntry> = actors
        .iter()
        .filter_map(|a| {
            let handle = a.get("handle")?.as_str()?.to_string();
            let adid = a.get("did")?.as_str()?.to_string();
            Some(FollowEntry {
                did: adid.clone(),
                handle: handle.clone(),
                display_name: a.get("displayName").and_then(|x| x.as_str()).map(str::to_string),
                avatar_url: a.get("avatar").and_then(|x| x.as_str()).map(str::to_string),
                username: handle,
                is_local: adid.starts_with("did:web:"),
            })
        })
        .collect();
    if entries.is_empty() {
        return None;
    }

    let list_key = format!("{kind}_list");
    let cache_key = format!("{kind}_cached_at");
    let patch = serde_json::json!({
        list_key: entries.iter().map(|e| serde_json::json!({
            "did": e.did,
            "handle": e.handle,
            "display_name": e.display_name,
            "avatar": e.avatar_url,
        })).collect::<Vec<_>>(),
        cache_key: chrono::Utc::now().to_rfc3339(),
    });
    let _ = sqlx::query(
        "UPDATE linked_accounts
         SET metadata = metadata || $2, updated_at = now()
         WHERE provider = 'bluesky' AND external_id = $1",
    )
    .bind(did)
    .bind(&patch)
    .execute(pool)
    .await;
    Some(entries)
}

pub async fn get_followers(
    State(state): State<AppState>,
    Path(handle): Path<String>,
) -> AppResult<Json<Vec<FollowEntry>>> {
    let Some(row) = find_profile_by_handle(&state, &handle).await? else {
        return Err(AppError::NotFound(format!("Profile '{handle}' not found")));
    };
    let Some(did) = row.did else {
        return Ok(Json(vec![]));
    };

    let rows: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT dh.did, dh.handle, pr.display_name, pr.avatar_url
         FROM appview_follows f
         JOIN appview_did_handle dh ON f.actor_did = dh.did
         LEFT JOIN appview_profiles pr ON f.actor_did = pr.did
         WHERE f.subject_did = $1
         ORDER BY f.created_at DESC
         LIMIT 200",
    )
    .bind(&did)
    .fetch_all(&state.db)
    .await?;

    let mut entries: Vec<FollowEntry> = rows
        .into_iter()
        .map(|(did, handle, display_name, avatar_url)| FollowEntry {
            did: did.clone(),
            handle: handle.clone(),
            display_name,
            avatar_url,
            username: handle,
            is_local: did.starts_with("did:web:"),
        })
        .collect();

    // Bluesky-hosted users: the local AppView index only covers PDS commits,
    // so their real follower graph is invisible. Fall back to the live
    // public AppView (cached 1h) when the local index is empty.
    if entries.is_empty() && did.starts_with("did:plc:") {
        if let Some(live) = cached_live_bluesky_graph(&state.db, &did, "followers").await {
            entries = live;
        }
    }

    Ok(Json(entries))
}

pub async fn get_following(
    State(state): State<AppState>,
    Path(handle): Path<String>,
) -> AppResult<Json<Vec<FollowEntry>>> {
    let Some(row) = find_profile_by_handle(&state, &handle).await? else {
        return Err(AppError::NotFound(format!("Profile '{handle}' not found")));
    };
    let Some(did) = row.did else {
        return Ok(Json(vec![]));
    };

    let rows: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT dh.did, dh.handle, pr.display_name, pr.avatar_url
         FROM appview_follows f
         JOIN appview_did_handle dh ON f.subject_did = dh.did
         LEFT JOIN appview_profiles pr ON f.subject_did = pr.did
         WHERE f.actor_did = $1
         ORDER BY f.created_at DESC
         LIMIT 200",
    )
    .bind(&did)
    .fetch_all(&state.db)
    .await?;

    let mut entries: Vec<FollowEntry> = rows
        .into_iter()
        .map(|(did, handle, display_name, avatar_url)| FollowEntry {
            did: did.clone(),
            handle: handle.clone(),
            display_name,
            avatar_url,
            username: handle,
            is_local: did.starts_with("did:web:"),
        })
        .collect();

    // Same live fallback as followers (see above).
    if entries.is_empty() && did.starts_with("did:plc:") {
        if let Some(live) = cached_live_bluesky_graph(&state.db, &did, "following").await {
            entries = live;
        }
    }

    Ok(Json(entries))
}

// ── Live Bluesky feed fetch (same pattern as stats/graph) ──────────

/// Cached live Bluesky posts for a `did:plc:` user, served from
/// `linked_accounts.metadata` when fresh (< 1h) and refreshed from the
/// public Bluesky AppView otherwise. Returns `None` on any failure.
const FEED_TTL_SECS: i64 = 3600;

async fn cached_live_bluesky_feed(pool: &sqlx::PgPool, did: &str) -> Option<Vec<ProfilePost>> {
    let row: Option<String> = sqlx::query_scalar(
        "SELECT metadata::text FROM linked_accounts WHERE provider = 'bluesky' AND external_id = $1",
    )
    .bind(did)
    .fetch_optional(pool)
    .await
    .ok()?;

    let metadata: serde_json::Value = row
        .and_then(|m| serde_json::from_str(&m).ok())
        .unwrap_or(serde_json::Value::Null);

    let fresh = metadata["feed_cached_at"]
        .as_str()
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|t| chrono::Utc::now().timestamp() - t.timestamp() < FEED_TTL_SECS)
        .unwrap_or(false);

    if fresh {
        if let Some(arr) = metadata["feed_posts"].as_array() {
            let posts: Vec<ProfilePost> = arr
                .iter()
                .filter_map(|v| {
                    Some(ProfilePost {
                        uri: v.get("uri")?.as_str()?.to_string(),
                        cid: v.get("cid")?.as_str()?.to_string(),
                        author_did: v.get("author_did")?.as_str()?.to_string(),
                        author_handle: v.get("author_handle")?.as_str()?.to_string(),
                        text: v.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        created_at: v.get("created_at")?.as_str()?.to_string(),
                        embeds: v.get("embeds").cloned(),
                        media_urls: None,
                        source: "live".to_string(),
                        source_platform: None,
                        like_count: v.get("like_count").and_then(|x| x.as_i64()).and_then(|v| i32::try_from(v).ok()).unwrap_or(0),
                        repost_count: v.get("repost_count").and_then(|x| x.as_i64()).and_then(|v| i32::try_from(v).ok()).unwrap_or(0),
                        reply_count: v.get("reply_count").and_then(|x| x.as_i64()).and_then(|v| i32::try_from(v).ok()).unwrap_or(0),
                    })
                })
                .collect();
            if !posts.is_empty() {
                return Some(posts);
            }
        }
    }

    // Stale or absent — refresh from public AppView.
    tracing::info!(did, "fetching live Bluesky feed (cache miss)");
    let live = fetch_live_bluesky_feed(did).await?;
    tracing::info!(did, count = live.len(), "live Bluesky feed fetched");

    // Cache the posts (top 50) as JSON.
    let cache_posts: Vec<serde_json::Value> = live
        .iter()
        .take(50)
        .map(|p| {
            serde_json::json!({
                "uri": p.uri,
                "cid": p.cid,
                "author_did": p.author_did,
                "author_handle": p.author_handle,
                "text": p.text,
                "created_at": p.created_at,
                "embeds": p.embeds,
                "like_count": p.like_count,
                "repost_count": p.repost_count,
                "reply_count": p.reply_count,
            })
        })
        .collect();
    let patch = serde_json::json!({
        "feed_posts": cache_posts,
        "feed_cached_at": chrono::Utc::now().to_rfc3339(),
    });
    let _ = sqlx::query(
        "UPDATE linked_accounts
         SET metadata = metadata || $2, updated_at = now()
         WHERE provider = 'bluesky' AND external_id = $1",
    )
    .bind(did)
    .bind(&patch)
    .execute(pool)
    .await;
    Some(live)
}

/// Fetch a Bluesky user's recent posts from the public AppView
/// (`app.bsky.feed.getAuthorFeed` on `public.api.bsky.app`). Returns
/// `None` on any network/parse error so callers degrade gracefully.
async fn fetch_live_bluesky_feed(did: &str) -> Option<Vec<ProfilePost>> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(6))
        .build()
        .ok()?;
    let url = format!(
        "https://public.api.bsky.app/xrpc/app.bsky.feed.getAuthorFeed?actor={}&limit=50&filter=posts_no_replies",
        urlencoding::encode(did)
    );
    let resp = client
        .get(&url)
        .header("User-Agent", "Bytescape/0.2 (+https://bytescape.social)")
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    let json: serde_json::Value = resp.json().await.ok()?;
    let feed = json["feed"].as_array()?;

    let posts: Vec<ProfilePost> = feed
        .iter()
        .filter_map(|item| {
            let post = item.get("post")?;
            let author = post.get("author")?;
            let record = post.get("record")?;

            let uri = post.get("uri")?.as_str()?.to_string();
            let cid = post.get("cid")?.as_str()?.to_string();
            let author_did = author.get("did")?.as_str()?.to_string();
            let author_handle = author.get("handle")?.as_str()?.to_string();
            let text = record.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let created_at = record
                .get("createdAt")
                .and_then(|x| x.as_str())
                .or_else(|| post.get("indexedAt").and_then(|x| x.as_str()))
                .unwrap_or("")
                .to_string();
            let like_count = post.get("likeCount").and_then(|x| x.as_i64()).and_then(|v| i32::try_from(v).ok()).unwrap_or(0);
            let repost_count = post.get("repostCount").and_then(|x| x.as_i64()).and_then(|v| i32::try_from(v).ok()).unwrap_or(0);
            let reply_count = post.get("replyCount").and_then(|x| x.as_i64()).and_then(|v| i32::try_from(v).ok()).unwrap_or(0);

            // Map embeds to the shape the frontend adapter expects:
            // { images: [{thumb, fullsize, alt, aspect_ratio}], external: {...}, record: {...} }
            let embeds = map_appview_embed(post.get("embed"));

            Some(ProfilePost {
                uri,
                cid,
                author_did,
                author_handle,
                text,
                created_at,
                embeds: Some(embeds),
                media_urls: None,
                source: "live".to_string(),
                source_platform: None,
                like_count,
                repost_count,
                reply_count,
            })
        })
        .collect();

    if posts.is_empty() {
        return None;
    }
    Some(posts)
}

/// Map an AppView embed to the shape the frontend `mapFeedPost` adapter expects.
fn map_appview_embed(embed: Option<&serde_json::Value>) -> serde_json::Value {
    let Some(embed) = embed else {
        return serde_json::json!({});
    };
    let typ = embed.get("$type").and_then(|x| x.as_str()).unwrap_or("");
    match typ {
        "app.bsky.embed.images#view" | "app.bsky.embed.images" => {
            let images: Vec<serde_json::Value> = embed
                .get("images")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .map(|img| {
                            serde_json::json!({
                                "thumb": img.get("thumb").and_then(|x| x.as_str()).unwrap_or(""),
                                "fullsize": img.get("fullsize").and_then(|x| x.as_str()).unwrap_or(""),
                                "alt": img.get("alt").and_then(|x| x.as_str()).unwrap_or(""),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            serde_json::json!({ "images": images })
        }
        "app.bsky.embed.external#view" | "app.bsky.embed.external" => {
            let ext = embed.get("external").unwrap_or(embed);
            serde_json::json!({
                "external": {
                    "uri": ext.get("uri").and_then(|x| x.as_str()).unwrap_or(""),
                    "title": ext.get("title").and_then(|x| x.as_str()).unwrap_or(""),
                    "description": ext.get("description").and_then(|x| x.as_str()).unwrap_or(""),
                    "thumb": ext.get("thumb").and_then(|x| x.as_str()),
                }
            })
        }
        "app.bsky.embed.record#view" | "app.bsky.embed.record" => {
            let rec = embed.get("record").unwrap_or(embed);
            serde_json::json!({
                "record": {
                    "uri": rec.get("uri").and_then(|x| x.as_str()).unwrap_or(""),
                    "cid": rec.get("cid").and_then(|x| x.as_str()),
                }
            })
        }
        "app.bsky.embed.recordWithMedia#view" => {
            let media = embed.get("media");
            let record = embed.get("record").and_then(|r| r.get("record"));
            let mut result = serde_json::json!({});
            if let Some(media) = media {
                let media_embed = map_appview_embed(Some(media));
                if let Some(imgs) = media_embed.get("images") {
                    result["images"] = imgs.clone();
                }
                if let Some(ext) = media_embed.get("external") {
                    result["external"] = ext.clone();
                }
            }
            if let Some(rec) = record {
                result["record"] = serde_json::json!({
                    "uri": rec.get("uri").and_then(|x| x.as_str()).unwrap_or(""),
                    "cid": rec.get("cid").and_then(|x| x.as_str()),
                });
            }
            result
        }
        _ => serde_json::json!({}),
    }
}

// ── Visitor-counter comments (6.8) ──────────────────────────────────

pub async fn get_comments(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    headers: axum::http::HeaderMap,
) -> AppResult<Json<Vec<CommentEntry>>> {
    let Some(row) = find_profile_by_handle(&state, &handle).await? else {
        return Err(AppError::NotFound(format!("Profile '{handle}' not found")));
    };
    let viewer_id = viewer_id_from_headers(&state, &headers);

    let rows: Vec<CommentRow> = sqlx::query_as(
        "SELECT c.id, u.username AS author_handle, u.display_name AS author_display_name,
                u.avatar_url AS author_avatar_url, c.text, c.media_urls, c.created_at
         FROM profile_comments c
         JOIN users u ON c.author_id = u.id
         WHERE c.profile_id = $1
         ORDER BY c.created_at DESC
         LIMIT 20",
    )
    .bind(row.id)
    .fetch_all(&state.db)
    .await?;

    let is_owner = viewer_id == Some(row.id);
    Ok(Json(
        rows.into_iter()
            .map(|r| CommentEntry {
                id: r.id.to_string(),
                author_handle: r.author_handle,
                author_display_name: r.author_display_name,
                author_avatar_url: r.author_avatar_url,
                text: r.text,
                media_urls: r.media_urls,
                created_at: r.created_at.to_rfc3339(),
                deletable: is_owner,
            })
            .collect(),
    ))
}

#[derive(Debug, Deserialize)]
pub struct CommentRequest {
    pub text: String,
    pub media_urls: Option<Vec<String>>,
}

pub async fn post_comment(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    headers: axum::http::HeaderMap,
    Json(req): Json<CommentRequest>,
) -> AppResult<Json<CommentEntry>> {
    let Some(viewer_id) = viewer_id_from_headers(&state, &headers) else {
        return Err(AppError::Auth("Login required to comment".into()));
    };
    let Some(row) = find_profile_by_handle(&state, &handle).await? else {
        return Err(AppError::NotFound(format!("Profile '{handle}' not found")));
    };
    let text = req.text.trim();
    if text.is_empty() {
        return Err(AppError::BadRequest("Comment cannot be empty".into()));
    }
    if text.chars().count() > 1000 {
        return Err(AppError::BadRequest("Comment too long (max 1000 chars)".into()));
    }

    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO profile_comments (profile_id, author_id, text, media_urls)
         VALUES ($1, $2, $3, $4)
         RETURNING id",
    )
    .bind(row.id)
    .bind(viewer_id)
    .bind(text)
    .bind(&req.media_urls)
    .fetch_one(&state.db)
    .await?;

    // Owner notification (FR-25): profile_comment type via the existing bell.
    if row.id != viewer_id {
        if let Some(owner_did) = &row.did {
            let actor_did: String =
                sqlx::query_scalar("SELECT COALESCE(did, '') FROM users WHERE id = $1")
                    .bind(viewer_id)
                    .fetch_optional(&state.db)
                    .await?
                    .unwrap_or_default();
            if !actor_did.is_empty() {
                crate::api::notifications::insert_notification(
                    &state,
                    owner_did,
                    "profile_comment",
                    &actor_did,
                    None,
                    Some(text),
                )
                .await;
            }
        }
    }

    let entry: CommentRow = sqlx::query_as(
        "SELECT c.id, u.username AS author_handle, u.display_name AS author_display_name,
                u.avatar_url AS author_avatar_url, c.text, c.media_urls, c.created_at
         FROM profile_comments c
         JOIN users u ON c.author_id = u.id
         WHERE c.id = $1",
    )
    .bind(id)
    .fetch_one(&state.db)
    .await?;

    Ok(Json(CommentEntry {
        id: entry.id.to_string(),
        author_handle: entry.author_handle,
        author_display_name: entry.author_display_name,
        author_avatar_url: entry.author_avatar_url,
        text: entry.text,
        media_urls: entry.media_urls,
        created_at: entry.created_at.to_rfc3339(),
        deletable: row.id == viewer_id,
    }))
}

pub async fn delete_comment(
    State(state): State<AppState>,
    Path((handle, comment_id)): Path<(String, String)>,
    headers: axum::http::HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let Some(viewer_id) = viewer_id_from_headers(&state, &headers) else {
        return Err(AppError::Auth("Login required".into()));
    };
    let Some(_row) = find_profile_by_handle(&state, &handle).await? else {
        return Err(AppError::NotFound(format!("Profile '{handle}' not found")));
    };
    let id = Uuid::parse_str(&comment_id)
        .map_err(|_| AppError::BadRequest("Invalid comment id".into()))?;

    // Owner can delete any comment on their profile; authors can delete their own.
    let deleted = sqlx::query(
        "DELETE FROM profile_comments WHERE id = $1 AND (profile_id = $2 OR author_id = $2)",
    )
    .bind(id)
    .bind(viewer_id)
    .execute(&state.db)
    .await?;

    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("Comment not found".into()));
    }
    Ok(Json(serde_json::json!({ "deleted": true })))
}

// ── Wall (FR-24, launch scope) ──────────────────────────────────────

pub async fn get_wall(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    headers: axum::http::HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let Some(row) = find_profile_by_handle(&state, &handle).await? else {
        return Err(AppError::NotFound(format!("Profile '{handle}' not found")));
    };
    let viewer_id = viewer_id_from_headers(&state, &headers);

    let rows: Vec<WallRow> = sqlx::query_as(
        "SELECT w.id, u.username AS author_handle, u.display_name AS author_display_name,
                u.avatar_url AS author_avatar_url, w.text, w.media_urls, w.created_at,
                w.promoted_uri
         FROM wall_posts w
         JOIN users u ON w.author_id = u.id
         WHERE w.profile_id = $1
         ORDER BY w.created_at DESC
         LIMIT 50",
    )
    .bind(row.id)
    .fetch_all(&state.db)
    .await?;

    let is_owner = viewer_id == Some(row.id);
    // Frontend contract (WidgetWall): `{ items: WallPost[], has_more }` with
    // `WallPost { id, author: {handle, display_name, avatar}, content, created_at }`.
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id.to_string(),
                "author": {
                    "handle": r.author_handle,
                    "display_name": r.author_display_name,
                    "avatar": r.author_avatar_url,
                },
                "content": r.text,
                "created_at": r.created_at.to_rfc3339(),
                "deletable": is_owner,
                "promoted": r.promoted_uri.is_some(),
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "items": items, "has_more": false })))
}

pub async fn post_wall(
    State(state): State<AppState>,
    Path(handle): Path<String>,
    headers: axum::http::HeaderMap,
    Json(req): Json<CommentRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let Some(viewer_id) = viewer_id_from_headers(&state, &headers) else {
        return Err(AppError::Auth("Login required to sign the wall".into()));
    };
    let Some(row) = find_profile_by_handle(&state, &handle).await? else {
        return Err(AppError::NotFound(format!("Profile '{handle}' not found")));
    };
    let text = req.text.trim();
    if text.is_empty() {
        return Err(AppError::BadRequest("Wall entry cannot be empty".into()));
    }
    if text.chars().count() > 1000 {
        return Err(AppError::BadRequest("Wall entry too long (max 1000 chars)".into()));
    }

    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO wall_posts (profile_id, author_id, text, media_urls)
         VALUES ($1, $2, $3, $4)
         RETURNING id",
    )
    .bind(row.id)
    .bind(viewer_id)
    .bind(text)
    .bind(&req.media_urls)
    .fetch_one(&state.db)
    .await?;

    if row.id != viewer_id {
        if let Some(owner_did) = &row.did {
            let actor_did: String =
                sqlx::query_scalar("SELECT COALESCE(did, '') FROM users WHERE id = $1")
                    .bind(viewer_id)
                    .fetch_optional(&state.db)
                    .await?
                    .unwrap_or_default();
            if !actor_did.is_empty() {
                crate::api::notifications::insert_notification(
                    &state,
                    owner_did,
                    "profile_comment",
                    &actor_did,
                    None,
                    Some(text),
                )
                .await;
            }
        }
    }

    let entry: WallRow = sqlx::query_as(
        "SELECT w.id, u.username AS author_handle, u.display_name AS author_display_name,
                u.avatar_url AS author_avatar_url, w.text, w.media_urls, w.created_at,
                w.promoted_uri
         FROM wall_posts w
         JOIN users u ON w.author_id = u.id
         WHERE w.id = $1",
    )
    .bind(id)
    .fetch_one(&state.db)
    .await?;

    Ok(Json(serde_json::json!({
        "id": entry.id.to_string(),
        "author": {
            "handle": entry.author_handle,
            "display_name": entry.author_display_name,
            "avatar": entry.author_avatar_url,
        },
        "content": entry.text,
        "created_at": entry.created_at.to_rfc3339(),
        "deletable": row.id == viewer_id,
        "promoted": entry.promoted_uri.is_some(),
    })))
}

pub async fn delete_wall(
    State(state): State<AppState>,
    Path((handle, wall_id)): Path<(String, String)>,
    headers: axum::http::HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let Some(viewer_id) = viewer_id_from_headers(&state, &headers) else {
        return Err(AppError::Auth("Login required".into()));
    };
    let Some(_row) = find_profile_by_handle(&state, &handle).await? else {
        return Err(AppError::NotFound(format!("Profile '{handle}' not found")));
    };
    let id = Uuid::parse_str(&wall_id)
        .map_err(|_| AppError::BadRequest("Invalid wall entry id".into()))?;

    let deleted = sqlx::query(
        "DELETE FROM wall_posts WHERE id = $1 AND (profile_id = $2 OR author_id = $2)",
    )
    .bind(id)
    .bind(viewer_id)
    .execute(&state.db)
    .await?;

    if deleted.rows_affected() == 0 {
        return Err(AppError::NotFound("Wall entry not found".into()));
    }
    Ok(Json(serde_json::json!({ "deleted": true })))
}

// ── Promote to post (FR-24) ────────────────────────────────────────
//
// The profile owner promotes a wall entry to a regular app.bsky.feed.post
// in their own feed. The promoted post keeps the original text and carries
// a `bytescape.promoted_from` embed block crediting the wall author; the
// wall entry's `promoted_uri` is set so the UI can show "Promoted" and a
// second promotion is rejected (409).

pub async fn promote_wall(
    State(state): State<AppState>,
    Path((handle, wall_id)): Path<(String, String)>,
    headers: axum::http::HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let Some(viewer_id) = viewer_id_from_headers(&state, &headers) else {
        return Err(AppError::Auth("Login required".into()));
    };
    let Some(row) = find_profile_by_handle(&state, &handle).await? else {
        return Err(AppError::NotFound(format!("Profile '{handle}' not found")));
    };
    // Only the profile owner promotes wall entries on their own profile.
    if row.id != viewer_id {
        return Err(AppError::Forbidden(
            "Only the profile owner can promote wall entries".into(),
        ));
    }
    let Some(owner_did) = row.did else {
        return Err(AppError::BadRequest("Profile has no DID".into()));
    };
    let id = Uuid::parse_str(&wall_id)
        .map_err(|_| AppError::BadRequest("Invalid wall entry id".into()))?;

    let wall: Option<(Uuid, String, String, Option<Vec<String>>)> = sqlx::query_as(
        "SELECT w.id, w.text, u.username, w.media_urls
         FROM wall_posts w
         JOIN users u ON w.author_id = u.id
         WHERE w.id = $1 AND w.profile_id = $2",
    )
    .bind(id)
    .bind(row.id)
    .fetch_optional(&state.db)
    .await?;
    let Some((_wid, text, wall_author_handle, media_urls)) = wall else {
        return Err(AppError::NotFound("Wall entry not found".into()));
    };
    if text.trim().is_empty() {
        return Err(AppError::BadRequest("Wall entry has no content".into()));
    }

    // Already promoted → refuse (prevents duplicate feed posts).
    let already: Option<String> = sqlx::query_scalar(
        "SELECT promoted_uri FROM wall_posts WHERE id = $1 AND promoted_uri IS NOT NULL",
    )
    .bind(id)
    .fetch_optional(&state.db)
    .await?;
    if let Some(uri) = already {
        return Err(AppError::Conflict(format!("Wall entry already promoted ({uri})")));
    }

    use chrono::Utc;
    let now = Utc::now();
    let rkey = format!(
        "{}{}",
        now.timestamp_millis(),
        (now.timestamp_subsec_nanos() % 1000) as u16
    );
    let uri = format!("at://{owner_did}/app.bsky.feed.post/{rkey}");
    let cid = format!("bafy{}", &rkey[..12.min(rkey.len())]);

    // The promoted post is a regular app.bsky.feed.post in the owner's feed,
    // credited to the wall author via the bytescape embed envelope.
    let embeds = serde_json::json!({
        "bytescape": {
            "promoted_from": {
                "wall_id": id,
                "author_handle": wall_author_handle
            }
        }
    });

    // Read-after-write: insert directly into the AppView index (the same
    // fast-path the feed's create_post uses); the firehose consumer would
    // only see real PDS commits, and wall promotions are app-DB records.
    sqlx::query(
        "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at, embeds, indexed_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
         ON CONFLICT (uri) DO NOTHING",
    )
    .bind(&uri)
    .bind(&cid)
    .bind(&owner_did)
    .bind(&row.username)
    .bind(&text)
    .bind(now)
    .bind(&embeds)
    .execute(&state.db)
    .await?;

    sqlx::query("UPDATE wall_posts SET promoted_uri = $1 WHERE id = $2")
        .bind(&uri)
        .bind(id)
        .execute(&state.db)
        .await?;

    Ok(Json(serde_json::json!({
        "promoted": true,
        "uri": uri,
        "post": {
            "uri": uri,
            "cid": cid,
            "author_did": owner_did,
            "author_handle": row.username,
            "text": text,
            "created_at": now.to_rfc3339(),
            "embeds": embeds,
            "media_urls": media_urls,
        }
    })))
}
