//! Fediverse content-source registry for the standing ActivityPub feed puller.
//!
//! The AP feed is populated by polling public timelines on a broad, managed set
//! of fediverse instances (Mastodon / Pixelfed / Lemmy / generic). Each instance
//! is a row in `ap_sources` carrying health/verification state so the source set
//! can evolve on its own:
//!
//! * **Seed** — a broad initial list of well-known healthy instances
//!   ([`seed_defaults`]).
//! * **Discovery** — every ingested `https://…` post reveals its host, which is
//!   upserted here ([`upsert_discovered`]) with an inferred `kind`. The registry
//!   therefore grows to cover more of the fediverse as content flows in.
//! * **Verification** — a host that keeps failing fetches (or yields nothing)
//!   is cooled down after [`COOLDOWN_AFTER`] consecutive failures and
//!   periodically re-probed for recovery ([`reprobe`]). This is the "criterion
//!   of verification": reachability + content yield, tunable here.
//!
//! The poller takes the least-recently-fetched enabled source each pass
//! ([`next_due`]) so load is spread across the set.

use sqlx::Row;

/// Consecutive failures before a host is cooled down (`enabled = false`).
pub const COOLDOWN_AFTER: i32 = 5;

/// How many cooled-down hosts to re-probe per [`reprobe`] pass.
const REPROBE_BATCH: i64 = 8;

#[derive(Debug, Clone)]
pub struct ApSource {
    pub host: String,
    pub kind: String,
}

/// Insert a broad initial source set if absent. Idempotent (`ON CONFLICT DO
/// NOTHING`), so it is safe to run at startup. Well-known, high-uptime,
/// public-timeline-enabled instances across the three named networks plus
/// broader Mastodon-compatible ones.
pub async fn seed_defaults(pool: &sqlx::PgPool) -> Result<usize, sqlx::Error> {
    let defaults: &[(&str, &str)] = &[
        // Mastodon (and Mastodon-compatible)
        ("mastodon.social", "mastodon"),
        ("mstdn.social", "mastodon"),
        ("fosstodon.org", "mastodon"),
        ("hachyderm.io", "mastodon"),
        ("mastodon.online", "mastodon"),
        ("mas.to", "mastodon"),
        ("techhub.social", "mastodon"),
        ("geneseo.social", "mastodon"),
        // Pixelfed
        ("pixelfed.social", "pixelfed"),
        ("pixelfed.net", "pixelfed"),
        ("pixey.org", "pixelfed"),
        // Lemmy
        ("lemmy.world", "lemmy"),
        ("lemmy.ml", "lemmy"),
        ("sh.itjust.works", "lemmy"),
        ("beehaw.org", "lemmy"),
        ("sopuli.xyz", "lemmy"),
        ("programming.dev", "lemmy"),
    ];
    let mut n = 0usize;
    for (host, kind) in defaults {
        let r = sqlx::query(
            "INSERT INTO ap_sources (host, kind) VALUES ($1, $2) ON CONFLICT (host) DO NOTHING",
        )
        .bind(host)
        .bind(kind)
        .execute(pool)
        .await?;
        n += r.rows_affected() as usize;
    }
    Ok(n)
}

/// Infer `kind` from a URL or bare host. Path-shape detection is more reliable
/// than host names (e.g. `sh.itjust.works` is Lemmy without "lemmy" in the name).
pub fn infer_kind(url_or_host: &str) -> String {
    let lower = url_or_host.to_ascii_lowercase();
    // Lemmy actor/object paths: /post/, /comment/, /c/, /u/, /m/.
    if lower.contains("/post/")
        || lower.contains("/comment/")
        || lower.contains("/c/")
        || lower.contains("/u/")
        || lower.contains("/m/")
        || lower.contains("lemmy")
    {
        return "lemmy".to_string();
    }
    if lower.contains("pixelfed") || lower.contains("/p/") || lower.contains("/stories/") {
        return "pixelfed".to_string();
    }
    if lower.contains("mastodon") || lower.contains("/users/") || lower.contains("/statuses/") {
        return "mastodon".to_string();
    }
    "generic".to_string()
}

/// Record a host revealed by ingested content. Idempotent upsert; keeps any
/// existing health state but refreshes `kind` when it was a generic guess.
pub async fn upsert_discovered(pool: &sqlx::PgPool, url_or_host: &str) -> Result<(), sqlx::Error> {
    let Some(host) = host_of(url_or_host) else {
        return Ok(());
    };
    let kind = infer_kind(url_or_host);
    sqlx::query(
        "INSERT INTO ap_sources (host, kind) VALUES ($1, $2) \
         ON CONFLICT (host) DO UPDATE SET \
           kind = CASE WHEN ap_sources.kind = 'generic' THEN EXCLUDED.kind ELSE ap_sources.kind END, \
           updated_at = now()",
    )
    .bind(host)
    .bind(kind)
    .execute(pool)
    .await?;
    Ok(())
}

/// The least-recently-fetched enabled sources, spread across kinds, for the
/// poller to process this pass. `limit` caps how many hosts one pass touches.
pub async fn next_due(pool: &sqlx::PgPool, limit: i64) -> Result<Vec<ApSource>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT host, kind FROM ap_sources \
         WHERE enabled = TRUE \
         ORDER BY fetched_at NULLS FIRST, last_items ASC \
         LIMIT $1",
    )
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| ApSource {
            host: r.get("host"),
            kind: r.get("kind"),
        })
        .collect())
}

/// Mark a successful fetch: reset the failure streak and record yield + time.
pub async fn record_ok(pool: &sqlx::PgPool, host: &str, items: i32) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE ap_sources SET failures = 0, last_ok_at = now(), last_items = $2, \
           fetched_at = now(), enabled = TRUE, updated_at = now() WHERE host = $1",
    )
    .bind(host)
    .bind(items)
    .execute(pool)
    .await?;
    Ok(())
}

/// Mark a failed fetch: bump the failure streak and cool the host down once it
/// crosses [`COOLDOWN_AFTER`].
pub async fn record_fail(pool: &sqlx::PgPool, host: &str) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE ap_sources SET failures = failures + 1, fetched_at = now(), \
           enabled = (failures + 1 < $2), updated_at = now() WHERE host = $1",
    )
    .bind(host)
    .bind(COOLDOWN_AFTER)
    .execute(pool)
    .await?;
    Ok(())
}

/// Re-probe a sample of cooled-down hosts by clearing their failure streak and
/// re-enabling them, so a transiently-down instance recovers instead of being
/// retired forever. Run this on a slower cadence than the poller.
pub async fn reprobe(pool: &sqlx::PgPool) -> Result<usize, sqlx::Error> {
    let r = sqlx::query(
        "WITH cooled AS (SELECT host FROM ap_sources WHERE enabled = FALSE LIMIT $1) \
         UPDATE ap_sources SET enabled = TRUE, failures = 0, updated_at = now() \
         WHERE host IN (SELECT host FROM cooled)",
    )
    .bind(REPROBE_BATCH)
    .execute(pool)
    .await?;
    Ok(r.rows_affected() as usize)
}

/// Host of an `http(s)://host/...` URL or a bare host, lowercased.
fn host_of(url_or_host: &str) -> Option<String> {
    let s = url_or_host.trim();
    if let Some(rest) = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")) {
        let host = rest.split(['/', '?', '#']).next()?;
        return Some(host.to_ascii_lowercase());
    }
    // Bare host (no scheme, no path).
    if !s.is_empty() && !s.contains('/') {
        return Some(s.to_ascii_lowercase());
    }
    None
}
