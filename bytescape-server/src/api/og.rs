use axum::{
    extract::{Query, State},
    http::HeaderMap,
    response::Json,
    routing::get,
    Router,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

use crate::error::AppError;
use crate::AppState;

const OG_MAX_BYTES: usize = 512 * 1024;
const OG_CACHE_MAX: usize = 512;
const OG_TIMEOUT: Duration = Duration::from_secs(5);
const OG_MAX_REDIRECTS: usize = 3;

#[derive(Deserialize)]
struct OgQuery {
    url: String,
}

#[derive(Serialize, Clone, Deserialize)]
pub struct OgMetadata {
    pub title: Option<String>,
    pub description: Option<String>,
    pub image: Option<String>,
    pub url: Option<String>,
    pub site_name: Option<String>,
    pub video: Option<String>,
    pub bandcamp_id: Option<String>,
    pub bandcamp_kind: Option<String>,
}

/// Bounded cache with a cheap approximate-LRU policy: entries carry a
/// monotonic tick, reads refresh it, and insertion evicts the least recently
/// used entry once the cap is reached. At 512 entries the O(n) eviction scan
/// is negligible and needs no extra dependency.
pub struct OgCache {
    entries: HashMap<String, (serde_json::Value, u64)>,
    max: usize,
    tick: u64,
}

impl Default for OgCache {
    fn default() -> Self {
        Self::new(OG_CACHE_MAX)
    }
}

impl OgCache {
    pub fn new(max: usize) -> Self {
        Self { entries: HashMap::new(), max: max.max(1), tick: 0 }
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    pub fn get(&mut self, key: &str) -> Option<serde_json::Value> {
        let tick = self.next_tick();
        let entry = self.entries.get_mut(key)?;
        entry.1 = tick;
        Some(entry.0.clone())
    }

    pub fn insert(&mut self, key: String, value: serde_json::Value) {
        let tick = self.next_tick();
        if !self.entries.contains_key(&key) && self.entries.len() >= self.max {
            if let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, (_, t))| *t)
                .map(|(k, _)| k.clone())
            {
                self.entries.remove(&oldest);
            }
        }
        self.entries.insert(key, (value, tick));
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/api/og", get(fetch_og))
}

fn empty_meta(url: &str) -> OgMetadata {
    OgMetadata {
        title: None,
        description: None,
        image: None,
        url: Some(url.to_string()),
        site_name: None,
        video: None,
        bandcamp_id: None,
        bandcamp_kind: None,
    }
}

async fn fetch_og(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<OgQuery>,
) -> Result<Json<OgMetadata>, AppError> {
    // Authenticated endpoint: validate the bearer token, not merely its presence.
    let token = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Not authenticated".into()))?;
    crate::auth::validate_token(token, &state.config.jwt_secret)?;

    let url = query.url.trim().to_string();
    // SSRF: resolve + reject private/link-local/metadata targets and re-guard
    // each redirect hop. Public HTTP is allowed for previews (unlike AP).
    crate::ap::remote::guard_url_with_policy(&url, true)
        .map_err(|e| AppError::BadRequest(format!("Refusing to fetch URL: {e}")))?;

    {
        if let Ok(mut cache) = state.og_cache.lock() {
            if let Some(val) = cache.get(&url) {
                if let Ok(meta) = serde_json::from_value::<OgMetadata>(val) {
                    return Ok(Json(meta));
                }
            }
        }
    }

    let client = crate::ap::remote::guarded_client_with(
        OG_TIMEOUT,
        "Bytescape/1.0 (link preview bot)",
        true,
        OG_MAX_REDIRECTS,
    )
    .map_err(|e| AppError::Internal(format!("HTTP client error: {e}")))?;

    let mut resp = match client.get(&url).send().await {
        Ok(r) => r,
        Err(e) => {
            tracing::debug!("og fetch failed for {url}: {e}");
            return Ok(Json(empty_meta(&url)));
        }
    };

    let content_type = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !content_type.contains("text/html") || !resp.status().is_success() {
        // Cache the empty card only when it is durable. 5xx and 429 are
        // transient: caching them poisons the preview until the entry is
        // evicted. Non-HTML bodies and 4xx (except 429) are stable, so their
        // empty result is worth caching.
        let status = resp.status().as_u16();
        let transient = (500..600).contains(&status) || status == 429;
        let cacheable = if transient {
            false
        } else if content_type.contains("text/html") {
            (400..500).contains(&status)
        } else {
            true
        };
        let meta = empty_meta(&url);
        if cacheable {
            if let Ok(mut cache) = state.og_cache.lock() {
                cache.insert(url, serde_json::to_value(&meta).unwrap_or_default());
            }
        }
        return Ok(Json(meta));
    }

    // Read at most OG_MAX_BYTES: a hostile page cannot make the server buffer
    // an unbounded body.
    let mut body: Vec<u8> = Vec::with_capacity(16 * 1024);
    // A mid-stream read error may have truncated the body before og:image was
    // reached; remember it so we never cache a possibly-incomplete parse.
    let mut body_error = false;
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                let remaining = OG_MAX_BYTES.saturating_sub(body.len());
                if remaining == 0 {
                    break;
                }
                body.extend_from_slice(&chunk[..chunk.len().min(remaining)]);
            }
            Ok(None) => break,
            Err(e) => {
                tracing::debug!("og body read failed for {url}: {e}");
                body_error = true;
                break;
            }
        }
    }
    let body = String::from_utf8_lossy(&body);
    let body_lower = body.to_lowercase();
    // Bandcamp special-case: surface the tralbum id/kind so the client can
    // build an id-bearing EmbeddedPlayer iframe (an id-less player renders
    // Bandcamp's "not available" error page). Host-guarded so other pages'
    // `data-id` attributes can never leak into bandcamp_id.
    let (bandcamp_id, bandcamp_kind) = if url.contains("bandcamp.") {
        extract_bc_page_properties(&body, &body_lower)
    } else {
        (None, None)
    };
    let meta = OgMetadata {
        title: extract_meta(&body, &body_lower, "og:title").or_else(|| extract_title_tag(&body)),
        description: extract_meta(&body, &body_lower, "og:description")
            .or_else(|| extract_meta(&body, &body_lower, "description")),
        image: extract_meta(&body, &body_lower, "og:image")
            .and_then(|image| absolutize(&url, &image)),
        url: extract_meta(&body, &body_lower, "og:url").or(Some(url.clone())),
        site_name: extract_meta(&body, &body_lower, "og:site_name"),
        video: extract_meta(&body, &body_lower, "og:video"),
        bandcamp_id,
        bandcamp_kind,
    };

    if !body_error {
        if let Ok(mut cache) = state.og_cache.lock() {
            cache.insert(url, serde_json::to_value(&meta).unwrap_or_default());
        }
    }

    Ok(Json(meta))
}

/// Resolve a possibly-relative `og:image` against the page URL. The preview
/// `<img>` is rendered from a different origin than the fetched page, so a
/// bare `/img/flyer.jpg` or `img/flyer.jpg` would never resolve there. Only
/// http(s) results are kept; `javascript:`/`data:` values are dropped.
/// Returns `None` when neither the value nor the base is a usable URL.
fn absolutize(base: &str, value: &str) -> Option<String> {
    let joined = url::Url::parse(base)
        .ok()
        .and_then(|b| b.join(value).ok())
        .or_else(|| url::Url::parse(value).ok())?;
    match joined.scheme() {
        "http" | "https" => Some(joined.to_string()),
        _ => None,
    }
}

fn extract_meta(html: &str, html_lower: &str, property: &str) -> Option<String> {
    let prop_lower = format!("property=\"{}\"", property);
    let name_lower = format!("name=\"{}\"", property);

    for search in &[&prop_lower, &name_lower] {
        if let Some(pos) = html_lower.find(&search.to_lowercase()) {
            let rest = &html[pos + search.len()..];
            if let Some(content_start) = rest.find("content=\"") {
                let content = &rest[content_start + 9..];
                if let Some(end) = content.find('"') {
                    let value = content[..end].trim().to_string();
                    if !value.is_empty() {
                        return Some(value);
                    }
                }
            }
        }
    }
    None
}

fn extract_title_tag(html: &str) -> Option<String> {
    let lower = html.to_lowercase();
    if let Some(start) = lower.find("<title>") {
        let content_start = start + 7;
        if let Some(end) = html[content_start..].find("</title>") {
            let title = html[content_start..content_start + end].trim().to_string();
            if !title.is_empty() {
                return Some(title);
            }
        }
    }
    None
}

/// Bandcamp pages expose the player as `og:video`, e.g.
/// `https://bandcamp.com/EmbeddedPlayer/v=2/album=4138638445/size=large/...`
/// (newer format carries `track=<id>`/`album=<id>` directly; older formats use
/// a bare `/track`/`/album` segment and put the id in a `data-id` attribute).
/// Parse both pieces so the client can build an id-bearing EmbeddedPlayer URL
/// — an id-less player renders Bandcamp's own "not available" error page.
fn extract_bc_page_properties(html: &str, html_lower: &str) -> (Option<String>, Option<String>) {
    let mut id: Option<String> = None;
    let mut kind: Option<String> = None;
    if let Some(video) = extract_meta(html, html_lower, "og:video") {
        let video_lower = video.to_lowercase();
        if let Some(pos) = video_lower.find("embeddedplayer") {
            let rest = &video_lower[pos + "embeddedplayer".len()..];
            for k in ["track", "album"] {
                if kind.is_none()
                    && (rest.contains(&format!("/{k}=")) || rest.starts_with(&format!("/{k}/")))
                {
                    kind = Some(k.to_string());
                }
                if id.is_none() {
                    let needle = format!("{k}=");
                    if let Some(p) = rest.find(&needle) {
                        let digits: String =
                            rest[p + needle.len()..].chars().take_while(|c| c.is_ascii_digit()).collect();
                        if !digits.is_empty() {
                            id = Some(digits);
                        }
                    }
                }
            }
        }
    }
    // Fallback: older pages put the tralbum id in `data-id="<digits>"`.
    if id.is_none() {
        if let Some(p) = html_lower.find("data-id=\"") {
            let digits: String =
                html_lower[p + 9..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                id = Some(digits);
            }
        }
    }
    (id, kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_evicts_least_recently_used() {
        let mut cache = OgCache::new(2);
        cache.insert("a".into(), serde_json::json!({"n": 1}));
        cache.insert("b".into(), serde_json::json!({"n": 2}));
        let _ = cache.get("a");
        cache.insert("c".into(), serde_json::json!({"n": 3}));
        assert!(cache.get("a").is_some());
        assert!(cache.get("b").is_none());
        assert!(cache.get("c").is_some());
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn absolutize_relative_root_path() {
        assert_eq!(
            absolutize("https://example.com/events/42", "/images/flyer.jpg").as_deref(),
            Some("https://example.com/images/flyer.jpg")
        );
    }

    #[test]
    fn absolutize_relative_child_path() {
        assert_eq!(
            absolutize("https://example.com/events/42", "flyer.jpg").as_deref(),
            Some("https://example.com/events/flyer.jpg")
        );
    }

    #[test]
    fn absolutize_keeps_absolute_image() {
        assert_eq!(
            absolutize("https://example.com/events/42", "https://cdn.example.com/f.jpg").as_deref(),
            Some("https://cdn.example.com/f.jpg")
        );
    }

    #[test]
    fn absolutize_bad_value_with_bad_base_is_none() {
        assert_eq!(absolutize("not a url", "javascript:alert(1)"), None);
    }

    #[test]
    fn absolutize_bad_base_keeps_absolute_value() {
        assert_eq!(
            absolutize("not a url", "https://cdn.example.com/f.jpg").as_deref(),
            Some("https://cdn.example.com/f.jpg")
        );
    }

    #[test]
    fn bc_track_id_from_og_video() {
        let html = r#"<meta property="og:video" content="https://bandcamp.com/EmbeddedPlayer/v=2/track=1234567890/size=large/" />"#;
        let lower = html.to_lowercase();
        let (id, kind) = extract_bc_page_properties(html, &lower);
        assert_eq!(id.as_deref(), Some("1234567890"));
        assert_eq!(kind.as_deref(), Some("track"));
    }

    #[test]
    fn bc_album_id_from_og_video() {
        let html = r#"<meta property="og:video" content="https://bandcamp.com/EmbeddedPlayer/v=2/album=4138638445/size=large/" />"#;
        let lower = html.to_lowercase();
        let (id, kind) = extract_bc_page_properties(html, &lower);
        assert_eq!(id.as_deref(), Some("4138638445"));
        assert_eq!(kind.as_deref(), Some("album"));
    }

    #[test]
    fn bc_kind_from_bare_path_id_from_data_id() {
        let html = r#"<meta property="og:video" content="https://bandcamp.com/EmbeddedPlayer/track/size=large/" /><div data-id="99887766"></div>"#;
        let lower = html.to_lowercase();
        let (id, kind) = extract_bc_page_properties(html, &lower);
        assert_eq!(id.as_deref(), Some("99887766"));
        assert_eq!(kind.as_deref(), Some("track"));
    }

    #[test]
    fn bc_no_bandcamp_yields_none() {
        let html = r#"<meta property="og:video" content="https://example.com/video.mp4" />"#;
        let lower = html.to_lowercase();
        let (id, kind) = extract_bc_page_properties(html, &lower);
        assert!(id.is_none());
        assert!(kind.is_none());
    }
}
