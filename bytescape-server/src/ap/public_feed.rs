//! Standing ActivityPub feed puller.
//!
//! Polls public timelines on the managed source set ([`crate::ap::sources`]) and
//! ingests them through the single write path [`crate::ap::ingest::ingest_activity`]
//! (idempotent upsert keyed by AP object URL). This is what puts ActivityPub
//! content — Mastodon, Pixelfed, Lemmy and any other AP software — into
//! `appview_posts`, which the feed reads.
//!
//! Two REST dialects are normalized to the same `Create { object: Note }` shape:
//!
//! * **Mastodon / Pixelfed** — `GET /api/v1/timelines/public` (the *federated*
//!   timeline: posts from every instance the host knows about, so coverage grows
//!   across the fediverse). Boosts are un-wrapped to their original status.
//! * **Lemmy** — `GET /api/v3/post/list?sort=New`, mapped from Lemmy's
//!   `post`/`creator`/`community` shape.
//!
//! Every ingested author reveals a live fediverse host, which is upserted into
//! the source registry ([`crate::ap::sources::upsert_discovered`]) so the set of
//! polled instances expands on its own. Fetching is SSRF-safe via
//! [`crate::ap::remote::{guard_url, guarded_client}`].

use serde_json::Value;

/// Statuses pulled per source per pass.
pub const PER_SOURCE_LIMIT: usize = 40;
/// Hosts touched per pass.
pub const SOURCES_PER_PASS: i64 = 6;
/// Politeness pause between host fetches.
const PACE_SECS: u64 = 2;
/// Gap between full passes over the source set (~5 min).
const PASS_INTERVAL_SECS: u64 = 300;
/// Re-probe cooled-down hosts every N passes (≈ hourly at the default cadence).
const REPROBE_EVERY: u32 = 12;

const USER_AGENT: &str = "Bytescape/1.0 (+https://bytescape.social)";

/// Fetch and ingest one source's public timeline. Returns rows ingested.
/// `Err(String)` on transport/shape failure (the caller records it as a miss).
pub async fn fetch_and_ingest_source(
    pool: &sqlx::PgPool,
    host: &str,
    kind: &str,
    limit: usize,
) -> Result<usize, String> {
    if limit == 0 {
        return Ok(0);
    }
    match kind {
        "lemmy" => fetch_lemmy(pool, host, limit).await,
        _ => fetch_mastodon_like(pool, host, limit).await,
    }
}

/// Mastodon/Pixelfed federated public timeline → activities → ingest.
async fn fetch_mastodon_like(
    pool: &sqlx::PgPool,
    host: &str,
    limit: usize,
) -> Result<usize, String> {
    let url = format!("https://{host}/api/v1/timelines/public?limit={limit}");
    let v = get_json(&url).await?;
    let statuses = v
        .as_array()
        .ok_or_else(|| format!("GET {url}: expected a status list"))?;
    let mut total = 0usize;
    for status in statuses.iter().take(limit) {
        // A boost carries the original post in `reblog`; index that instead of
        // the (usually empty) boost wrapper.
        let status = status
            .get("reblog")
            .filter(|r| r.is_object())
            .unwrap_or(status);
        let Some(activity) = super::follow_feed::create_activity_from_rest_status(status) else {
            continue;
        };
        if let Some(actor) = status.pointer("/account/url").and_then(Value::as_str) {
            let _ = super::sources::upsert_discovered(pool, actor).await;
        }
        if let Err(e) = super::ingest::ingest_activity(pool, &activity, None).await {
            tracing::debug!("[ap-pull] mastodon entry skipped: {e}");
        } else {
            total += 1;
        }
    }
    Ok(total)
}

/// Lemmy `/api/v3/post/list` → activities → ingest.
async fn fetch_lemmy(pool: &sqlx::PgPool, host: &str, limit: usize) -> Result<usize, String> {
    let url = format!("https://{host}/api/v3/post/list?limit={limit}&sort=New");
    let v = get_json(&url).await?;
    let posts = v
        .get("posts")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("GET {url}: expected a posts list"))?;
    let mut total = 0usize;
    for post_view in posts.iter().take(limit) {
        let Some(activity) = lemmy_post_to_activity(post_view) else {
            continue;
        };
        if let Some(actor) = activity
            .pointer("/object/attributedTo")
            .and_then(Value::as_str)
        {
            let _ = super::sources::upsert_discovered(pool, actor).await;
        }
        if let Err(e) = super::ingest::ingest_activity(pool, &activity, None).await {
            tracing::debug!("[ap-pull] lemmy entry skipped: {e}");
        } else {
            total += 1;
        }
    }
    Ok(total)
}

/// Bridge one Lemmy `post_view` into the AP `Create { object: Note }` shape the
/// ingest dispatches on. Title + body become the note content; the thumbnail /
/// external URL becomes an attachment; the community + any tags become tags.
fn lemmy_post_to_activity(post_view: &Value) -> Option<Value> {
    let post = post_view.get("post")?;
    let creator = post_view.get("creator");
    let ap_id = post.get("ap_id").and_then(Value::as_str)?;
    let actor = creator
        .and_then(|c| c.get("actor_id"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if actor.is_empty() {
        return None;
    }

    let title = post.get("name").and_then(Value::as_str).unwrap_or("");
    let body = post.get("body").and_then(Value::as_str).unwrap_or("");
    let content = match (title.is_empty(), body.is_empty()) {
        (false, false) => format!("{title}\n\n{body}"),
        (false, true) => title.to_string(),
        (true, false) => body.to_string(),
        (true, true) => String::new(),
    };

    // Media: thumbnail or the external link target. A link-only post keeps its
    // URL as an attachment so it is not dropped as empty.
    let mut attachment = Vec::new();
    if let Some(thumb) = post.get("thumbnail_url").and_then(Value::as_str) {
        if !thumb.is_empty() {
            attachment.push(serde_json::json!({ "type": "Image", "url": thumb }));
        }
    }
    if attachment.is_empty() {
        if let Some(url) = post.get("url").and_then(Value::as_str) {
            if !url.is_empty() {
                attachment.push(serde_json::json!({ "type": "Link", "url": url }));
            }
        }
    }

    // Tags: the community (rendered as a #community tag) plus any explicit tags.
    let mut tags = Vec::new();
    if let Some(comm) = post_view
        .pointer("/community/name")
        .and_then(Value::as_str)
    {
        tags.push(serde_json::json!({ "type": "Hashtag", "name": format!("#{comm}") }));
    }

    let published = post.get("published").and_then(Value::as_str).unwrap_or("");
    if published.is_empty() {
        return None;
    }

    Some(serde_json::json!({
        "type": "Create",
        "actor": actor,
        "object": {
            "type": "Note",
            "id": ap_id,
            "url": ap_id,
            "attributedTo": actor,
            "content": content,
            "published": published,
            "attachment": attachment,
            "tag": tags,
        }
    }))
}

/// SSRF-safe JSON GET (HTTPS-only, private ranges rejected, redirects
/// re-guarded, bounded timeout).
async fn get_json(url: &str) -> Result<Value, String> {
    super::remote::guard_url(url)?;
    let client = super::remote::guarded_client()?;
    let resp = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .send()
        .await
        .map_err(|e| format!("GET {url}: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("GET {url}: HTTP {status}"));
    }
    resp.json().await.map_err(|e| format!("GET {url}: {e}"))
}

/// The standing worker: seed the source registry, then loop — pull the
/// least-recently-fetched enabled sources, record health, periodically re-probe
/// cooled-down hosts, and wait out the pass interval. Spawned once from `main`.
pub fn spawn_ap_public_feed_worker(db: sqlx::PgPool, jwt_secret: String) {
    tokio::spawn(async move {
        match super::sources::seed_defaults(&db).await {
            Ok(n) if n > 0 => tracing::info!("[ap-pull] seeded {n} fediverse sources"),
            Ok(_) => {}
            Err(e) => tracing::warn!("[ap-pull] source seed failed: {e}"),
        }
        let _ = jwt_secret; // reserved for signed fetches when actors are issued
        let mut since_reprobe: u32 = 0;
        loop {
            match super::sources::next_due(&db, SOURCES_PER_PASS).await {
                Ok(sources) => {
                    for s in sources {
                        match fetch_and_ingest_source(&db, &s.host, &s.kind, PER_SOURCE_LIMIT).await
                        {
                            Ok(n) => {
                                let _ = super::sources::record_ok(&db, &s.host, n as i32).await;
                                if n > 0 {
                                    tracing::info!("[ap-pull] {}/{} → {} rows", s.kind, s.host, n);
                                }
                            }
                            Err(e) => {
                                let _ = super::sources::record_fail(&db, &s.host).await;
                                tracing::debug!("[ap-pull] {} failed: {e}", s.host);
                            }
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(PACE_SECS)).await;
                    }
                }
                Err(e) => tracing::warn!("[ap-pull] source query failed: {e}"),
            }
            since_reprobe += 1;
            if since_reprobe >= REPROBE_EVERY {
                since_reprobe = 0;
                match super::sources::reprobe(&db).await {
                    Ok(n) if n > 0 => tracing::info!("[ap-pull] re-probed {n} cooled sources"),
                    _ => {}
                }
            }
            tokio::time::sleep(std::time::Duration::from_secs(PASS_INTERVAL_SECS)).await;
        }
    });
}
