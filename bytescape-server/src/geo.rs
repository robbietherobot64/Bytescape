//! Create-time forward geocoding (Nominatim) — place text → WGS84 point.
//!
//! One server-side call per creation, rate-limited to the Nominatim public
//! instance usage policy (1 req/s, identifying User-Agent). Every failure
//! mode — unusable input, timeout, HTTP error, empty result, out-of-bounds
//! coordinates — resolves to `None`, which callers treat as "text-only
//! place", never as an error: geocoding must never block or fail a creation.
//!
//! Geocoding happens only at create time; browse and display paths read the
//! stored coordinates and MUST NOT call in here (spec: Listing locations are
//! geocoded at create time only / No browse-time geocoding).

use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// Nominatim search endpoint (public instance; 1 req/s policy — see
/// [`RateLimiter`]).
const NOMINATIM_BASE: &str = "https://nominatim.openstreetmap.org/search";
/// Whole-call budget: a slow geocoder must not stall creation for long.
const CALL_TIMEOUT: Duration = Duration::from_secs(3);
/// Nominatim usage policy: at most one request per second, globally.
const MIN_CALL_INTERVAL: Duration = Duration::from_secs(1);
/// Longest query sent to the geocoder (matches the composers' 200-char
/// location inputs).
const MAX_QUERY_CHARS: usize = 200;

/// Policy-compliant User-Agent: Nominatim requires an application identifier.
const USER_AGENT: &str = concat!(
    "bytescape-server/",
    env!("CARGO_PKG_VERSION"),
    " (bytescape.social)"
);

/// Serializes callers so consecutive geocoding calls are at least `interval`
/// apart (the Nominatim 1 req/s policy), across all create paths.
pub(crate) struct RateLimiter {
    interval: Duration,
    last: tokio::sync::Mutex<Option<Instant>>,
}

impl RateLimiter {
    pub(crate) fn new(interval: Duration) -> Self {
        Self {
            interval,
            last: tokio::sync::Mutex::new(None),
        }
    }

    /// Waits until the caller holds the next spaced slot, then records it.
    /// The lock is held while sleeping, so a burst of simultaneous creations
    /// queues one-per-interval instead of stampeding the geocoder.
    pub(crate) async fn wait(&self) {
        let mut last = self.last.lock().await;
        if let Some(prev) = *last {
            let elapsed = prev.elapsed();
            if elapsed < self.interval {
                tokio::time::sleep(self.interval - elapsed).await;
            }
        }
        *last = Some(Instant::now());
    }
}

/// The global 1 req/s limiter shared by all create paths.
static LIMITER: LazyLock<RateLimiter> = LazyLock::new(|| RateLimiter::new(MIN_CALL_INTERVAL));

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(CALL_TIMEOUT)
        .build()
        .expect("reqwest client builds")
});

/// Sanitizes free-text place input: strips NUL/control characters, trims,
/// caps at [`MAX_QUERY_CHARS`]. `None` = nothing sendable.
pub(crate) fn sanitize_query(text: &str) -> Option<String> {
    let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(trimmed.chars().take(MAX_QUERY_CHARS).collect())
}

/// WGS84 bounds validation — an out-of-range or non-finite point is a failed
/// geocode, never a stored one.
pub(crate) fn valid_point(lat: f64, lng: f64) -> Option<(f64, f64)> {
    (lat.is_finite() && lng.is_finite() && lat.abs() <= 90.0 && lng.abs() <= 180.0)
        .then_some((lat, lng))
}

/// A coordinate JSON value: Nominatim returns decimal strings; foreign
/// shapes may return numbers. Non-finite/unparseable → `None`.
fn coord_value(v: Option<&serde_json::Value>) -> Option<f64> {
    match v? {
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok(),
        serde_json::Value::Number(n) => n.as_f64(),
        _ => None,
    }
    .filter(|f| f.is_finite())
}

/// Extracts the first result's WGS84 point from a Nominatim
/// `format=json&limit=1` response body. `None` on anything unusable
/// (non-JSON, empty result list, missing/invalid coordinates).
pub(crate) fn parse_search_response(body: &str) -> Option<(f64, f64)> {
    let results: serde_json::Value = serde_json::from_str(body).ok()?;
    let first = results.as_array()?.first()?;
    let lat = coord_value(first.get("lat"))?;
    let lng = coord_value(first.get("lon"))?;
    valid_point(lat, lng)
}

/// Test-only instrumentation: counts `geocode` calls so callers' tests can
/// assert their browse/search paths issue zero geocoder calls (spec: Browse
/// never geocodes / No browse-time geocoding). Compiled out of builds.
#[cfg(test)]
pub(crate) mod test_hooks {
    use std::sync::atomic::{AtomicU64, Ordering};

    static CALLS: AtomicU64 = AtomicU64::new(0);

    pub(crate) fn record() {
        CALLS.fetch_add(1, Ordering::SeqCst);
    }

    // Read from callers' tests (classifieds browse-no-geocode assertions).
    #[allow(dead_code)]
    pub(crate) fn geocode_calls() -> u64 {
        CALLS.load(Ordering::SeqCst)
    }
}

/// Forward-geocodes free-text place input (venue/city) to a WGS84 point.
///
/// Create-time only. Every failure returns `None`; callers store the
/// text-only place and carry on. Never blocks a creation on geocoding.
pub(crate) async fn geocode(text: &str) -> Option<(f64, f64)> {
    #[cfg(test)]
    test_hooks::record();
    let query = sanitize_query(text)?;
    LIMITER.wait().await;
    fetch_point(&CLIENT, NOMINATIM_BASE, &query).await
}

/// The request/response half, split out so failure-mode tests can point it
/// at a local stub (no Nominatim traffic, no limiter — the policy governs
/// the real service only).
async fn fetch_point(
    client: &reqwest::Client,
    base: &str,
    query: &str,
) -> Option<(f64, f64)> {
    let response = client
        .get(base)
        .query(&[("format", "json"), ("limit", "1"), ("q", query)])
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let body = response.text().await.ok()?;
    parse_search_response(&body)
}

const BASE32: &[u8; 32] = b"0123456789bcdefghjkmnpqrstuvwxyz";

/// Local base32 geohash (precision 7 ≈ 150 m) for the classifieds
/// `geohash` column. Storage only — no querying in this change.
pub(crate) fn geohash(lat: f64, lng: f64, precision: usize) -> String {
    let mut out = String::with_capacity(precision);
    let mut lat_range = (-90.0f64, 90.0f64);
    let mut lng_range = (-180.0f64, 180.0f64);
    let mut bit = 0u32;
    let mut ch = 0u8;
    let mut even = true;
    while out.len() < precision {
        if even {
            let mid = (lng_range.0 + lng_range.1) / 2.0;
            if lng > mid {
                ch = (ch << 1) | 1;
                lng_range.0 = mid;
            } else {
                ch <<= 1;
                lng_range.1 = mid;
            }
        } else {
            let mid = (lat_range.0 + lat_range.1) / 2.0;
            if lat > mid {
                ch = (ch << 1) | 1;
                lat_range.0 = mid;
            } else {
                ch <<= 1;
                lat_range.1 = mid;
            }
        }
        even = !even;
        if bit == 4 {
            out.push(BASE32[ch as usize] as char);
            bit = 0;
            ch = 0;
        } else {
            bit += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── Sanitization ────────────────────────────────────────────────────

    #[test]
    fn sanitize_strips_control_chars_and_trims() {
        assert_eq!(
            sanitize_query("  Neue Natio\u{0}nalgalerie,\u{7} Berlin  ").as_deref(),
            Some("Neue Nationalgalerie, Berlin")
        );
    }

    #[test]
    fn sanitize_caps_length_at_200_chars() {
        let long = "é".repeat(300);
        let out = sanitize_query(&long).expect("sendable");
        assert_eq!(out.chars().count(), 200);
    }

    #[test]
    fn sanitize_empty_or_control_only_is_unsendable() {
        assert_eq!(sanitize_query(""), None);
        assert_eq!(sanitize_query("   \u{0}\u{1}  "), None);
    }

    // ── Response parsing / bounds validation ────────────────────────────

    #[test]
    fn parse_first_result_string_coords() {
        let body = r#"[{"lat":"52.516275","lon":"13.377704","display_name":"Berlin"}]"#;
        assert_eq!(parse_search_response(body), Some((52.516275, 13.377704)));
    }

    #[test]
    fn parse_tolerates_numeric_coords() {
        let body = r#"[{"lat":48.8584,"lon":2.2945}]"#;
        assert_eq!(parse_search_response(body), Some((48.8584, 2.2945)));
    }

    #[test]
    fn parse_rejects_out_of_bounds_and_junk() {
        assert_eq!(parse_search_response(r#"[{"lat":"91","lon":"13"}]"#), None);
        assert_eq!(parse_search_response(r#"[{"lat":"52","lon":"181"}]"#), None);
        assert_eq!(parse_search_response(r#"[{"lat":"abc","lon":"13"}]"#), None);
        assert_eq!(parse_search_response(r#"[{"lat":"NaN","lon":"13"}]"#), None);
        assert_eq!(parse_search_response(r#"[{"lon":"13"}]"#), None);
    }

    #[test]
    fn parse_empty_or_non_json_is_none() {
        assert_eq!(parse_search_response("[]"), None);
        assert_eq!(parse_search_response("<html>rate limited</html>"), None);
    }

    #[test]
    fn valid_point_rejects_non_finite_and_out_of_range() {
        assert_eq!(valid_point(0.0, 0.0), Some((0.0, 0.0)));
        assert_eq!(valid_point(f64::NAN, 0.0), None);
        assert_eq!(valid_point(90.0001, 0.0), None);
        assert_eq!(valid_point(0.0, -180.0001), None);
    }

    // ── Limiter spacing ─────────────────────────────────────────────────

    #[tokio::test]
    async fn limiter_spaces_calls_at_least_one_interval() {
        let limiter = RateLimiter::new(Duration::from_millis(60));
        let start = Instant::now();
        limiter.wait().await;
        limiter.wait().await;
        limiter.wait().await;
        let elapsed = start.elapsed();
        // Three calls → two enforced gaps.
        assert!(
            elapsed >= Duration::from_millis(120),
            "3 calls took {elapsed:?}; expected ≥ 2×60ms of spacing"
        );
    }

    #[tokio::test]
    async fn limiter_first_call_is_immediate() {
        let limiter = RateLimiter::new(Duration::from_secs(60));
        let start = Instant::now();
        limiter.wait().await;
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    // ── None-on-failure semantics (local stubs, no network) ─────────────

    fn stub_client(timeout: Duration) -> reqwest::Client {
        reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(timeout)
            .build()
            .expect("client")
    }

    #[tokio::test]
    async fn unreachable_geocoder_is_none_not_error() {
        // Connection refused (port 1 is never open) → graceful None.
        let out = fetch_point(&stub_client(Duration::from_secs(1)), "http://127.0.0.1:1/search", "Berlin").await;
        assert_eq!(out, None);
    }

    #[tokio::test]
    async fn http_error_status_is_none() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.expect("accept");
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf).await;
            let _ = sock
                .write_all(b"HTTP/1.1 429 Too Many Requests\r\ncontent-length: 0\r\n\r\n")
                .await;
        });
        let out = fetch_point(
            &stub_client(Duration::from_secs(2)),
            &format!("http://{addr}/search"),
            "Berlin",
        )
        .await;
        assert_eq!(out, None);
    }

    #[tokio::test]
    async fn timeout_is_none() {
        // Accepts the connection and never responds → bounded by the client
        // timeout, and the failure maps to None.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            let (_sock, _) = listener.accept().await.expect("accept");
            std::future::pending::<()>().await;
        });
        let out = fetch_point(
            &stub_client(Duration::from_millis(100)),
            &format!("http://{addr}/search"),
            "Berlin",
        )
        .await;
        assert_eq!(out, None);
    }

    #[tokio::test]
    async fn empty_result_body_is_none() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.expect("accept");
            use tokio::io::{AsyncReadExt, AsyncWriteExt};
            let mut buf = [0u8; 1024];
            let _ = sock.read(&mut buf).await;
            let body = b"[]";
            let _ = sock
                .write_all(
                    format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await;
            let _ = sock.write_all(body).await;
        });
        let out = fetch_point(
            &stub_client(Duration::from_secs(2)),
            &format!("http://{addr}/search"),
            "Nowhereville",
        )
        .await;
        assert_eq!(out, None);
    }

    // ── Geohash ─────────────────────────────────────────────────────────

    #[test]
    fn geohash_matches_known_vector() {
        // Classic geohash example: 57.64911, 10.40744 (Wikipedia).
        assert_eq!(geohash(57.64911, 10.40744, 11), "u4pruydqqvj");
    }

    #[test]
    fn geohash_precision_7_for_storage() {
        let hash = geohash(52.516275, 13.377704, 7);
        assert_eq!(hash.len(), 7);
        assert!(hash.starts_with(&geohash(52.516275, 13.377704, 4)));
    }
}
