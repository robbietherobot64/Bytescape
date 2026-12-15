//! Standing ActivityPub feed puller.
//!
//! Polls public timelines on the managed source set ([`crate::ap::sources`]) and
//! ingests them through the single write path [`crate::ap::ingest::ingest_activity`]
//! (idempotent upsert keyed by AP object URL). This is what puts ActivityPub
//! content — Mastodon, Pixelfed, Lemmy, PieFed, Mobilizon, and any other AP
//! software — into `appview_posts` / `calendar_events`, which the feed and the
//! events surface read.
//!
//! Three REST/GraphQL dialects are normalized to the AP shapes the ingest
//! dispatches on:
//!
//! * **Mastodon / Pixelfed / generic** — `GET /api/v1/timelines/public` (the
//!   *federated* timeline: posts from every instance the host knows about, so
//!   coverage grows across the fediverse). Boosts are un-wrapped to their
//!   original status.
//! * **Lemmy** — `GET /api/v3/post/list?sort=New`, mapped from Lemmy's
//!   `post`/`creator`/`community` shape to `Create { object: Note }`.
//! * **PieFed** — `GET /api/alpha/post/list?sort=New`; PieFed speaks the same
//!   `post_view` shape as Lemmy (title lives in `post.title`), so both share
//!   [`post_view_to_activity`]. PieFed has no `/api/v3` route — polling it as
//!   Lemmy 404s on every host.
//! * **Mobilizon** — no public timeline at all: `POST /api` GraphQL
//!   `searchEvents` lists public events, and each event's ActivityPub `Event`
//!   object is then fetched and ingested into `calendar_events`.
//!
//! Every ingested author reveals a live fediverse host, which is upserted into
//! the source registry ([`crate::ap::sources::upsert_discovered`]) so the set of
//! polled instances expands on its own. Fetching is SSRF-safe via
//! [`crate::ap::remote::{guard_url, guarded_client}`].

use serde_json::Value;

/// Hosts with content history polled per pass (the main lane).
///
/// Cycle math (audit 2026-11: 1,662 healthy sources, ~312 s per pass including
/// [`PACE_SECS`] pacing and [`PASS_INTERVAL_SECS`]): `ceil(1662 / 24) * 312 s
/// ≈ 6.0 h` per full sweep. At the previous value of 6 the same set took
/// ~24 h, and the pre-hygiene registry (3,169 rows, untried hosts competing
/// for the same slots) took ~46 h.
pub const SOURCES_PER_PASS: i64 = 24;
/// Never-successful hosts probed per pass (the probe lane). ~1,500 untried
/// hosts ÷ 4 ≈ 32 h to sweep once; a probe that yields content promotes the
/// host into the main lane, and a probe that keeps failing cools down into the
/// `reprobe` cycle instead of consuming these slots forever.
pub const PROBE_PER_PASS: i64 = 4;
/// Items requested from one source per pass.
pub const PER_SOURCE_LIMIT: usize = 40;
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
        "piefed" => fetch_piefed(pool, host, limit).await,
        "mobilizon" => fetch_mobilizon(pool, host, limit).await,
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
    let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
    for status in statuses.iter().take(limit) {
        // A boost carries the original post in `reblog`; index that instead
        // of the (usually empty) boost wrapper.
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
        if let Err(e) = super::ingest::ingest_activity(&mut conn, &activity, None).await {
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
    ingest_post_views(pool, &url, posts, limit, "lemmy").await
}

/// PieFed `/api/alpha/post/list` → activities → ingest. PieFed has no
/// `/api/v3` route (verified: 404 on every host), but its `alpha` post list
/// speaks the same `post_view` shape as Lemmy — only the title field name
/// differs (`post.title`, handled by [`post_view_to_activity`]).
async fn fetch_piefed(pool: &sqlx::PgPool, host: &str, limit: usize) -> Result<usize, String> {
    let url = format!("https://{host}/api/alpha/post/list?limit={limit}&sort=New");
    let v = get_json(&url).await?;
    let posts = v
        .get("posts")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("GET {url}: expected a posts list"))?;
    ingest_post_views(pool, &url, posts, limit, "piefed").await
}

/// Shared Lemmy/PieFed ingest loop: bridge each `post_view` to an AP
/// `Create{Note}` (discovering the author's host on the way) and hand it to
/// the single ingest path. `kind` (`"lemmy"`/`"piefed"`) is stamped on each
/// bridged post_view so the group registry records which software produced
/// the community.
async fn ingest_post_views(
    pool: &sqlx::PgPool,
    url: &str,
    posts: &[Value],
    limit: usize,
    kind: &str,
) -> Result<usize, String> {
    let mut total = 0usize;
    let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
    for post_view in posts.iter().take(limit) {
        // Stamp the fetcher's software kind before bridging — the bridge
        // copies it into `_bytescape_group.kind` for the group registry.
        let mut post_view = post_view.clone();
        if post_view.is_object() {
            post_view["_bytescape_kind"] = Value::String(kind.to_string());
        }
        let Some(activity) = post_view_to_activity(&post_view) else {
            continue;
        };
        if let Some(actor) = activity
            .pointer("/object/attributedTo")
            .and_then(Value::as_str)
        {
            let _ = super::sources::upsert_discovered(pool, actor).await;
        }
        match super::ingest::ingest_activity(&mut conn, &activity, None).await {
            Ok(n) => total += n,
            Err(e) => tracing::debug!("[ap-pull] {url}: post entry skipped: {e}"),
        }
    }
    Ok(total)
}

/// Bridge one Lemmy/PieFed `post_view` into the AP `Create { object: Note }`
/// shape the ingest dispatches on.
///
/// True when `url` is the media file itself, not an article that merely
/// carries a preview thumbnail: an image/video file extension, or a pictrs
/// path (Lemmy serves images from `/pictrs/` on the *origin* instance, so a
/// host comparison against the thumbnail would misclassify cross-instance
/// image posts — real Lemmy rows keep the origin host in `url` while the
/// thumbnail lives on the serving host). Article URLs never end in an image
/// extension nor contain `/pictrs/`.
fn looks_like_media(url: &str) -> bool {
    const EXT: [&str; 9] = [
        ".png", ".jpg", ".jpeg", ".webp", ".gif", ".avif", ".webm", ".mp4", ".mkv",
    ];
    let path = url.split(['?', '#']).next().unwrap_or(url).to_ascii_lowercase();
    EXT.iter().any(|e| path.ends_with(e)) || path.contains("/pictrs/")
}

/// Title + body become the note content (the feed renders the first line as
/// the title); the thumbnail / external URL becomes an attachment; the
/// community plus any explicit tags become `Hashtag` entries (which the ingest
/// writes into the tag index, so subscribed interests match communities); the
/// software's `nsfw` flag becomes `sensitive` (which the ingest maps to the
/// NSFW label).
///
/// Lemmy spells the title `post.name`, PieFed spells it `post.title`; every
/// other field used here is identical across the two.
fn post_view_to_activity(post_view: &Value) -> Option<Value> {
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

    let title = post
        .get("name")
        .or_else(|| post.get("title"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let body = post.get("body").and_then(Value::as_str).unwrap_or("");
    let content = match (title.is_empty(), body.is_empty()) {
        (false, false) => format!("{title}\n\n{body}"),
        (false, true) => title.to_string(),
        (true, false) => body.to_string(),
        (true, true) => String::new(),
    };

    // Media vs link (owner bugs 1 & 2, 2026-11-23): a `url` that IS the media
    // file (image/video extension, or a pictrs path) keeps the old image-post
    // rendering — the thumbnail wins as media. Any other external URL is an
    // article that merely carries an og:image preview, so it stays a `Link`
    // (clickable link card, never a lightbox image); the web card fetches the
    // preview via `/api/og`, exactly like a thumbless link post. A link-only
    // post keeps its URL as an attachment so it is not dropped as empty; a
    // thumb with no distinct URL keeps the old Image behaviour (`url == ap_id`
    // is the post itself, not an external link).
    let thumb = post
        .get("thumbnail_url")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let url = post.get("url").and_then(Value::as_str).filter(|s| !s.is_empty());
    let mut attachment = Vec::new();
    match (thumb, url) {
        (Some(t), Some(u)) if u != ap_id && !looks_like_media(u) => {
            attachment.push(serde_json::json!({ "type": "Link", "url": u }));
        }
        (Some(t), _) => attachment.push(serde_json::json!({ "type": "Image", "url": t })),
        (None, Some(u)) => attachment.push(serde_json::json!({ "type": "Link", "url": u })),
        (None, None) => {}
    }

    // Tags: the community (rendered as a #community tag) plus any explicit
    // tags. PieFed carries `post.tags` as a comma-separated string; tolerate
    // an array too.
    let mut tags = Vec::new();
    if let Some(comm) = post_view
        .pointer("/community/name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        tags.push(serde_json::json!({ "type": "Hashtag", "name": format!("#{comm}") }));
    }
    let explicit: Vec<String> = match post.get("tags") {
        Some(Value::String(s)) => s
            .split(',')
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect(),
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|t| t.as_str())
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .collect(),
        _ => Vec::new(),
    };
    for tag in explicit {
        let name = format!("#{}", tag.trim_start_matches('#'));
        if !tags.iter().any(|t| t.get("name").and_then(Value::as_str) == Some(name.as_str())) {
            tags.push(serde_json::json!({ "type": "Hashtag", "name": name }));
        }
    }

    let published = post.get("published").and_then(Value::as_str).unwrap_or("");
    if published.is_empty() {
        return None;
    }

    // Community/group + fetcher vote counts, carried as private in-process
    // keys (`_bytescape_group`, `_bytescape_counts`) that `parse_note` reads
    // back and `ingest_note` persists. Never serialized to the wire: this
    // Value goes straight from the fetcher bridge to the ingest parser in the
    // same process.
    let community = post_view.get("community");
    let group = community
        .and_then(|c| c.get("actor_id").and_then(Value::as_str))
        .filter(|s| !s.is_empty())
        .zip(
            community
                .and_then(|c| c.get("name").and_then(Value::as_str))
                .filter(|s| !s.is_empty()),
        )
        .map(|(actor_id, name)| {
            // Instance is the host of the community actor id.
            let instance = actor_id
                .split("://")
                .nth(1)
                .and_then(|rest| rest.split('/').next())
                .unwrap_or("")
                .to_string();
            serde_json::json!({
                "actor_id": actor_id,
                "name": name,
                "title": community.and_then(|c| c.get("title").and_then(Value::as_str)).unwrap_or(""),
                "instance": instance,
                // PieFed is detected by the fetcher URL shape; the generic
                // Lemmy/PieFed path here cannot tell them apart, so the
                // caller passes the kind through post_view when it knows it
                // (`_bytescape_kind` set by the fetcher) and falls back to
                // "lemmy" (both are Lemmy-compatible forum software).
                "kind": post_view.get("_bytescape_kind").and_then(Value::as_str).unwrap_or("lemmy"),
                "nsfw": community.and_then(|c| c.get("nsfw").and_then(Value::as_bool)).unwrap_or(false),
            })
        });
    let counts = post_view.get("counts").map(|c| {
        serde_json::json!({
            "upvotes": c.get("upvotes").and_then(Value::as_i64).unwrap_or(0),
            "downvotes": c.get("downvotes").and_then(Value::as_i64).unwrap_or(0),
            "comments": c.get("comments").and_then(Value::as_i64).unwrap_or(0),
        })
    });

    let mut object = serde_json::json!({
        "type": "Note",
        "id": ap_id,
        "url": ap_id,
        "attributedTo": actor,
        "content": content,
        "published": published,
        "sensitive": post.get("nsfw").and_then(Value::as_bool).unwrap_or(false),
        "attachment": attachment,
        "tag": tags,
    });
    if let Some(g) = group {
        object["_bytescape_group"] = g;
    }
    if let Some(c) = counts {
        object["_bytescape_counts"] = c;
    }

    Some(serde_json::json!({
        "type": "Create",
        "actor": actor,
        "object": object,
    }))
}

/// Fetch a Lemmy/PieFed post's comment thread and ingest each comment with
/// `reply_parent = post_uri` so it attaches to the post's thread. Called
/// lazily by the comments endpoint when a group post has no indexed comments
/// yet (design D5). Idempotent (`ingest_activity` upserts); bounded to
/// [`COMMENTS_FETCH_LIMIT`] comments per request.
///
/// The post URL (`https://host/post/{id}` or `https://host/post/{id}/slug`) is
/// resolved to `(host, post_id)`; the comment list is fetched from the
/// software's REST API (Lemmy `/api/v3/comment/list`, PieFed
/// `/api/alpha/comment/list`), and each `comment_view.comment` is bridged to
/// a `Create { object: Note }` whose `inReplyTo` is the post URL (top-level
/// comments) or the parent comment URL (nested replies — `comment.path`
/// carries the thread path).
pub async fn fetch_and_ingest_comments(
    pool: &sqlx::PgPool,
    post_url: &str,
) -> Result<usize, String> {
    let Some((host, post_id)) = post_url_to_host_and_id(post_url) else {
        return Err(format!("not a fetchable post URL: {post_url}"));
    };
    let mut total = 0usize;
    let mut seen = 0i32;
    // Fetch ALL comment pages (bounded) — a single page misses deep threads.
    for page in 1..=COMMENTS_MAX_PAGES {
        // Lemmy serves /api/v3, PieFed serves /api/alpha. Try Lemmy first.
        let v = match get_json(&format!(
            "https://{host}/api/v3/comment/list?post_id={post_id}&type_=All&sort=New&limit={COMMENTS_FETCH_LIMIT}&page={page}"
        ))
        .await
        {
            Ok(v) => Some(v),
            Err(_) => get_json(&format!(
                "https://{host}/api/alpha/comment/list?post_id={post_id}&type_=All&sort=New&limit={COMMENTS_FETCH_LIMIT}&page={page}"
            ))
            .await
            .ok(),
        };
        let Some(v) = v else { break };
        let Some(comments) = v.get("comments").and_then(Value::as_array) else {
            break;
        };
        if comments.is_empty() {
            break;
        }
        seen += comments.len().min(COMMENTS_FETCH_LIMIT) as i32;
        let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
        for cv in comments.iter().take(COMMENTS_FETCH_LIMIT) {
            let Some(comment) = cv.get("comment") else { continue };
            let Some(activity) = comment_view_to_activity(comment, cv, post_url) else {
                continue;
            };
            match super::ingest::ingest_activity(&mut conn, &activity, None).await {
                Ok(n) => total += n,
                Err(e) => tracing::debug!("[ap-pull] {host} comment skipped: {e}"),
            }
        }
        if comments.len() < COMMENTS_FETCH_LIMIT {
            break; // last page
        }
    }
    // The card's comment count must match the thread that was just indexed
    // (owner: card said "0 comments" over a thread that renders).
    write_thread_count(pool, post_url, seen).await;
    Ok(total)
}

/// Comments fetched per lazy thread pull (politeness + latency bound).
const COMMENTS_FETCH_LIMIT: usize = 50;
/// Max comment pages followed per thread pull (bounded).
const COMMENTS_MAX_PAGES: usize = 5;

/// `(host, numeric_or_slug post id)` from a Lemmy/PieFed post URL. Handles
/// `https://host/post/{id}` (Lemmy), `https://host/post/{id}/slug`, PieFed's
/// `https://host/c/{name}/p/{id}[/slug]`, and bare PieFed `https://host/p/{id}`.
fn post_url_to_host_and_id(post_url: &str) -> Option<(String, String)> {
    let rest = post_url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    let host = host.to_string();
    let segs: Vec<&str> = path.split('/').collect();
    // Prefer the segment after a `post` marker (Lemmy `/post/{id}`).
    let id = match segs.iter().position(|s| *s == "post") {
        Some(i) => segs.get(i + 1).copied().unwrap_or(""),
        // PieFed: `/p/{id}[/slug]` — but only trust a bare `p` when the next
        // segment is all digits; Pixelfed's `/p/{handle}/{id}` carries a
        // non-numeric handle and must not be misread as a post id.
        None => {
            let i = segs.iter().position(|s| *s == "p")?;
            let cand = segs.get(i + 1).copied().unwrap_or("");
            if cand.is_empty() || !cand.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            cand
        }
    };
    if id.is_empty() {
        return None;
    }
    Some((host, id.to_string()))
}

/// `(host, id)` for a comment URL — Lemmy `/comment/{id}` and PieFed
/// `/post/{post}/comment/{id}` — so a count refresh hits the comment REST
/// endpoint instead of the post endpoint. The id must be all digits (a
/// fragment such as `#context` is dropped); anything else is not treated as a
/// comment URL and the caller falls through to the post/AP branches.
fn comment_url_to_host_and_id(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    let segs: Vec<&str> = path.split('/').collect();
    let i = segs.iter().position(|s| *s == "comment")?;
    let cand = segs.get(i + 1)?.split('#').next().unwrap_or("");
    if cand.is_empty() || !cand.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some((host.to_string(), cand.to_string()))
}

/// `(host, status_id)` for the unauthenticated Mastodon REST status endpoint
/// (`GET /api/v1/statuses/{id}`) — the only public place a Mastodon status
/// reports `favourites_count` / `replies_count`. Accepts the canonical
/// `/users/{acct}/statuses/{id}` and web `/@{acct}/{id}` shapes only: a Lemmy
/// `/post/{id}` tail is numeric too, but it belongs to the REST post branch
/// and must never be probed against `/api/v1/statuses/`. `None` for anything
/// else (Bluesky `at://`, non-numeric tails — never guessed, matching
/// [`crate::oauth::mastodon::status_id_from_uri`]).
fn mastodon_status_endpoint(uri: &str) -> Option<(String, String)> {
    if !(uri.contains("/statuses/") || uri.contains("/@")) {
        return None;
    }
    let rest = uri.strip_prefix("https://")?;
    let (host, _) = rest.split_once('/')?;
    let id = crate::oauth::mastodon::status_id_from_uri(uri)?;
    Some((host.to_string(), id))
}

/// `(favourites, replies)` from a Mastodon status JSON. `None` when NEITHER
/// field is present — the source reports no counts, so stored values are left
/// alone (never treated as a zero; see the NEVER-zero contract on
/// [`refresh_one_counts`]). A single missing field reads as `0` beside its
/// present sibling.
fn status_counts_from_json(v: &Value) -> Option<(i32, i32)> {
    let fav = v.get("favourites_count").and_then(Value::as_i64);
    let rep = v.get("replies_count").and_then(Value::as_i64);
    if fav.is_none() && rep.is_none() {
        return None;
    }
    Some((fav.unwrap_or(0) as i32, rep.unwrap_or(0) as i32))
}

/// Bridge one Lemmy/PieFed `comment_view.comment` (+ its `creator`) into a
/// `Create { object: Note }` whose `inReplyTo` is the post URL (or the parent
/// comment for nested replies). `path` is Lemmy's thread path
/// (`0.{post_id}.{comment_id}` / `0.{post_id}.{parent_id}.{comment_id}`) —
/// the second-to-last segment (after the post id) is the parent comment.
fn comment_view_to_activity(comment: &Value, cv: &Value, post_url: &str) -> Option<Value> {
    let ap_id = comment.get("ap_id").and_then(Value::as_str)?;
    let actor = cv
        .pointer("/creator/actor_id")
        .and_then(Value::as_str)
        .unwrap_or("");
    if actor.is_empty() {
        return None;
    }
    let content = comment.get("content").and_then(Value::as_str).unwrap_or("");
    let published = comment.get("published").and_then(Value::as_str).unwrap_or("");
    if published.is_empty() {
        return None;
    }
    // Parent: nested replies have a `path` of `0.<post>.<parent…>.<self>`;
    // top-level comments have `0.<post>.<self>`. Use the parent comment URL
    // when nested, else the post URL.
    let in_reply_to = comment
        .get("path")
        .and_then(Value::as_str)
        .and_then(|path| {
            let segs: Vec<&str> = path.split('.').collect();
            // path = [0, post_id, ...parents..., self]; the parent is the
            // segment before the last when there are >3 segments.
            if segs.len() > 3 {
                let parent_id = segs[segs.len() - 2];
                // The parent is a comment (same /comment/ collection as self),
                // so derive the base from the comment's own ap_id — NOT the
                // post URL (which would build /post/<comment_id>).
                let base = ap_id.rsplit_once('/').map(|(b, _)| b).unwrap_or(post_url);
                Some(format!("{base}/{parent_id}"))
            } else {
                None
            }
        })
        .unwrap_or_else(|| post_url.to_string());
    // Vote tallies ride along as `_bytescape_counts` (same convention as
    // `post_view_to_activity`): AP Notes carry no totals of their own, so this
    // is the only chance to persist what the remote `comment_view.counts`
    // reported. `comments` is deliberately omitted — for a comment row it has
    // no meaning and would clobber `comment_count` on upsert.
    let mut object = serde_json::json!({
        "type": "Note",
        "id": ap_id,
        "url": ap_id,
        "attributedTo": actor,
        "content": content,
        "published": published,
        "inReplyTo": in_reply_to,
    });
    if let Some(counts) = cv.pointer("/counts") {
        let up = counts.get("upvotes").and_then(Value::as_i64).unwrap_or(0).max(0);
        let down = counts.get("downvotes").and_then(Value::as_i64).unwrap_or(0).max(0);
        object["_bytescape_counts"] = serde_json::json!({ "upvotes": up, "downvotes": down });
    }
    Some(serde_json::json!({
        "type": "Create",
        "actor": actor,
        "object": object
    }))
}

/// Events requested from one Mobilizon instance per pass. Each event costs one
/// AP fetch, so this is the politeness bound that matters (not the timeline
/// `limit`, which is sized for one batched request).
const MOBILIZON_EVENTS_PER_PASS: usize = 12;

/// Mobilizon `/api` GraphQL `searchEvents` → each event's AP object → ingest.
///
/// Mobilizon has **no public timeline**: `/api/v1/timelines/public` answers
/// `400 No query document supplied` (it is a GraphQL server), so the
/// Mastodon-shaped fetcher can never work for it. Events are listed over
/// GraphQL (upcoming only — `beginsOn` is an inclusive lower bound), then each
/// event's canonical URL is fetched as ActivityPub and ingested, where the
/// `Event` arm of [`crate::ap::ingest::ingest_activity`] writes
/// `calendar_events` with `source='activitypub'`.
async fn fetch_mobilizon(pool: &sqlx::PgPool, host: &str, limit: usize) -> Result<usize, String> {
    let url = format!("https://{host}/api");
    let count = limit.min(MOBILIZON_EVENTS_PER_PASS);
    let begins_on = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    // `count` and `begins_on` are server-controlled (a usize and an RFC3339
    // timestamp) — no caller input reaches the query string.
    let query = format!(
        "query {{ searchEvents(term: \"\", beginsOn: \"{begins_on}\", page: 1, limit: {count}) \
         {{ elements {{ title url }} }} }}"
    );
    let v = post_json(&url, &serde_json::json!({ "query": query })).await?;
    if let Some(errors) = v.get("errors") {
        return Err(format!("POST {url}: graphql errors: {errors}"));
    }
    let elements = v
        .pointer("/data/searchEvents/elements")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("POST {url}: expected searchEvents elements"))?;

    let mut total = 0usize;
    for element in elements.iter().take(count) {
        let mut conn = pool.acquire().await.map_err(|e| e.to_string())?;
        let Some(event_url) = element
            .get("url")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let object = match get_json_as(event_url, "application/activity+json").await {
            Ok(o) => o,
            Err(e) => {
                tracing::debug!("[ap-pull] mobilizon event fetch skipped: {e}");
                continue;
            }
        };
        if let Some(actor) = object.get("attributedTo").and_then(|a| {
            a.as_str()
                .or_else(|| a.get("id").and_then(Value::as_str))
        }) {
            let _ = super::sources::upsert_discovered(pool, actor).await;
        }
        match super::ingest::ingest_activity(&mut conn, &object, None).await {
            Ok(n) => total += n,
            Err(e) => tracing::debug!("[ap-pull] mobilizon event skipped: {e}"),
        }
    }
    Ok(total)
}

/// SSRF-safe JSON GET (HTTPS-only, private ranges rejected, redirects
/// re-guarded, bounded timeout).
async fn get_json(url: &str) -> Result<Value, String> {
    get_json_as(url, "application/json").await
}

/// SSRF-safe JSON GET with an explicit `Accept` header — AP object endpoints
/// need `application/activity+json` to answer with the JSON-LD document
/// instead of the HTML page.
async fn get_json_as(url: &str, accept: &str) -> Result<Value, String> {
    super::remote::guard_url(url)?;
    let client = super::remote::guarded_client()?;
    let resp = client
        .get(url)
        .header(reqwest::header::ACCEPT, accept)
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

/// SSRF-safe JSON POST (same guardrails as [`get_json_as`]).
async fn post_json(url: &str, body: &Value) -> Result<Value, String> {
    super::remote::guard_url(url)?;
    let client = super::remote::guarded_client()?;
    let resp = client
        .post(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .json(body)
        .send()
        .await
        .map_err(|e| format!("POST {url}: {e}"))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("POST {url}: HTTP {status}"));
    }
    resp.json().await.map_err(|e| format!("POST {url}: {e}"))
}

/// The standing worker: seed the source registry, then loop — pull the due
/// sources (main lane + probe lane, see [`crate::ap::sources::next_due`]),
/// record health, periodically re-probe cooled-down hosts, and wait out the
/// pass interval. Spawned once from `main`.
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
            match super::sources::next_due(&db, SOURCES_PER_PASS, PROBE_PER_PASS).await {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A Lemmy `/api/v3/post/list` entry (title lives in `post.name`).
    fn lemmy_post_view() -> Value {
        serde_json::json!({
            "post": {
                "ap_id": "https://lemmy.world/post/55353427",
                "name": "Down With Data Centers",
                "body": "Global weekend of action.",
                "url": "https://example.com/article",
                "thumbnail_url": "",
                "published": "2026-11-15T21:15:41.081Z",
                "nsfw": false
            },
            "creator": {"actor_id": "https://lemmy.world/u/alice"},
            "community": {"name": "technology"}
        })
    }

    /// A PieFed `/api/alpha/post/list` entry — same shape, but the title is
    /// `post.title`, tags are a comma string, and `nsfw` is a real flag.
    fn piefed_post_view() -> Value {
        serde_json::json!({
            "post": {
                "ap_id": "https://piefed.social/c/piefed_meta@piefed.social/p/2603915/piefed-v1-9-is-released",
                "title": "PieFed v1.9 is released",
                "body": "## New features",
                "url": "https://codeberg.org/rimu/pyfedi/releases/tag/v1.9.0",
                "thumbnail_url": "https://media.piefed.social/posts/T1/yX/T1yX6Wq9GQZK8at.webp",
                "published": "2026-11-15T00:10:49.199Z",
                "tags": "PieFed, Release",
                "nsfw": true
            },
            "creator": {"actor_id": "https://piefed.social/u/rimu"},
            "community": {"name": "piefed_meta"}
        })
    }

    fn tag_names(activity: &Value) -> Vec<String> {
        activity["object"]["tag"]
            .as_array()
            .expect("tag array")
            .iter()
            .filter_map(|t| t.get("name").and_then(Value::as_str))
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn post_view_maps_lemmy_title_and_community_tag() {
        let a = post_view_to_activity(&lemmy_post_view()).expect("lemmy post maps");
        assert_eq!(a["object"]["type"], "Note");
        assert_eq!(a["object"]["id"], "https://lemmy.world/post/55353427");
        assert_eq!(
            a["object"]["attributedTo"], "https://lemmy.world/u/alice",
            "actor comes from creator.actor_id"
        );
        assert_eq!(
            a["object"]["content"], "Down With Data Centers\n\nGlobal weekend of action.",
            "title + body become the note content"
        );
        // No thumbnail → the external URL is a Link attachment (never an image).
        assert_eq!(a["object"]["attachment"][0]["type"], "Link");
        assert_eq!(a["object"]["attachment"][0]["url"], "https://example.com/article");
        assert_eq!(a["object"]["sensitive"], false);
        assert_eq!(tag_names(&a), vec!["#technology"]);
    }

    #[test]
    fn post_view_maps_piefed_title_tags_and_nsfw() {
        let a = post_view_to_activity(&piefed_post_view()).expect("piefed post maps");
        assert_eq!(
            a["object"]["content"], "PieFed v1.9 is released\n\n## New features",
            "PieFed spells the title `post.title`"
        );
        assert_eq!(
            a["object"]["sensitive"], true,
            "the software's nsfw flag becomes sensitive (→ labels at ingest)"
        );
        assert_eq!(
            tag_names(&a),
            vec!["#piefed_meta", "#PieFed", "#Release"],
            "community + the comma-separated `post.tags`"
        );
        // The article URL is a link post even though it carries an og:image
        // thumbnail (owner bugs 1 & 2): the card must render a clickable link
        // with the preview, never an Image attachment the lightbox opens.
        assert_eq!(a["object"]["attachment"][0]["type"], "Link");
        assert_eq!(
            a["object"]["attachment"][0]["url"],
            "https://codeberg.org/rimu/pyfedi/releases/tag/v1.9.0"
        );
        assert_eq!(
            a["object"]["attachment"].as_array().unwrap().len(),
            1,
            "the og:image thumbnail rides along only as a thumbnail — never a second attachment"
        );
        assert!(
            a["object"]["attachment"][0].get("image").is_none(),
            "a Link carries just its url; the card fetches the preview via /api/og"
        );
        assert_eq!(
            a["object"]["published"], "2026-11-15T00:10:49.199Z"
        );
    }

    /// A genuine image post: `url` IS the image file, so the thumbnail wins as
    /// media and the card gets a lightbox image (round-11 media-first order).
    #[test]
    fn post_view_keeps_media_urls_as_images() {
        let mut pv = lemmy_post_view();
        pv["post"]["url"] = serde_json::json!(
            "https://lemmy.world/pictrs/image/abc123.png?format=webp&thumbnail=256"
        );
        pv["post"]["thumbnail_url"] =
            serde_json::json!("https://lemmy.world/pictrs/image/abc123.webp");
        let a = post_view_to_activity(&pv).expect("image post maps");
        assert_eq!(a["object"]["attachment"][0]["type"], "Image");
        assert_eq!(
            a["object"]["attachment"][0]["url"],
            "https://lemmy.world/pictrs/image/abc123.webp"
        );
    }

    /// Extension-less pictrs url is still an image post (Lemmy omits
    /// extensions on some pictrs paths).
    #[test]
    fn post_view_recognizes_extension_less_pictrs_paths() {
        let mut pv = lemmy_post_view();
        pv["post"]["url"] = serde_json::json!("https://lemmy.world/pictrs/image/abc123");
        pv["post"]["thumbnail_url"] =
            serde_json::json!("https://lemmy.world/pictrs/thumb/abc123.webp");
        let a = post_view_to_activity(&pv).expect("pictrs post maps");
        assert_eq!(a["object"]["attachment"][0]["type"], "Image");
        assert_eq!(
            a["object"]["attachment"][0]["url"],
            "https://lemmy.world/pictrs/thumb/abc123.webp"
        );
    }

    /// A pictrs path on a *different* host than the thumbnail is still media:
    /// Lemmy image posts keep the origin instance in `url` while the thumbnail
    /// lives on the serving instance (verified against live Lemmy rows).
    #[test]
    fn post_view_treats_foreign_pictrs_paths_as_media() {
        let mut pv = lemmy_post_view();
        pv["post"]["url"] = serde_json::json!("https://other.host/pictrs/image/abc123");
        pv["post"]["thumbnail_url"] =
            serde_json::json!("https://lemmy.world/pictrs/thumb/abc123.webp");
        let a = post_view_to_activity(&pv).expect("post maps");
        assert_eq!(a["object"]["attachment"][0]["type"], "Image");
        assert_eq!(
            a["object"]["attachment"][0]["url"],
            "https://lemmy.world/pictrs/thumb/abc123.webp"
        );
    }

    /// A thumbnail whose `url` is the post's own `ap_id` (no external target)
    /// stays on the old image path.
    #[test]
    fn post_view_self_url_keeps_thumbnail_as_image() {
        let pv = lemmy_post_view(); // url = example.com/article, ap_id = lemmy.world/post/…
        let mut pv = pv;
        pv["post"]["url"] = serde_json::json!("https://lemmy.world/post/55353427");
        pv["post"]["thumbnail_url"] = serde_json::json!("https://lemmy.world/pictrs/t.webp");
        let a = post_view_to_activity(&pv).expect("self post maps");
        assert_eq!(a["object"]["attachment"][0]["type"], "Image");
    }

    #[test]
    fn post_view_survives_a_title_only_link_post() {
        let mut pv = lemmy_post_view();
        pv["post"]["body"] = serde_json::json!("");
        pv["post"]["url"] = serde_json::json!("https://example.com/only-link");
        let a = post_view_to_activity(&pv).expect("link post maps");
        assert_eq!(a["object"]["content"], "Down With Data Centers");
        assert_eq!(
            a["object"]["attachment"][0]["url"], "https://example.com/only-link"
        );
    }

    /// Every kind in the registry must have a fetcher; `infer_kind` is the only
    /// producer of kinds, so an unmapped value means permanently-dead hosts.
    #[test]
    fn every_inferred_kind_has_a_fetcher() {
        for (sample, expected) in [
            ("https://lemmy.world/post/1", "lemmy"),
            ("https://piefed.social/u/rimu", "piefed"),
            ("https://mobilizon.fr/events/abc", "mobilizon"),
            ("https://pixelfed.social/p/alice/1", "pixelfed"),
            ("https://mastodon.social/users/alice/statuses/1", "mastodon"),
            ("https://sh.itjust.works/post/1", "lemmy"),
            ("https://example.test/something", "generic"),
        ] {
            assert_eq!(
                super::super::sources::infer_kind(sample),
                expected,
                "kind inference for {sample}",
            );
        }
    }

    // ── Round-15: comment vote tallies (bridge + fast path + URL parser) ──

    /// A Lemmy `/api/v3/comment/list` entry — `counts` carries the vote
    /// tallies; the `comment` row itself has no totals.
    fn lemmy_comment_view() -> Value {
        serde_json::json!({
            "comment": {
                "ap_id": "https://lemmy.world/comment/26860538",
                "content": "a reply",
                "published": "2026-11-16T12:00:00Z",
                "path": "0.58857491.26860538"
            },
            "creator": {"actor_id": "https://lemmy.world/u/alice"},
            "counts": {"comment_id": 26860538, "score": 4, "upvotes": 5, "downvotes": 1, "child_count": 0}
        })
    }

    /// Owner bug 1: group comment vote counts never displayed — AP Notes carry
    /// no totals, so the bridge must ride the REST `counts` along as
    /// `_bytescape_counts` for the ingest upsert to read.
    #[test]
    fn comment_view_to_activity_bridges_vote_counts() {
        let cv = lemmy_comment_view();
        let a = comment_view_to_activity(&cv["comment"], &cv, "https://lemmy.world/post/58857491")
            .expect("comment maps");
        let counts = &a["object"]["_bytescape_counts"];
        assert_eq!(counts["upvotes"], 5, "upvotes ride the bridged Note");
        assert_eq!(counts["downvotes"], 1, "downvotes ride the bridged Note");
        assert!(
            counts.get("comments").is_none(),
            "a comment row carries no comment total — `comments` must never be bridged"
        );
    }

    /// Notes that arrive over the wire have no tallies — the private key must
    /// simply be absent (ingest then leaves stored counts alone).
    #[test]
    fn comment_view_to_activity_omits_counts_when_the_remote_reports_none() {
        let mut cv = lemmy_comment_view();
        cv.as_object_mut().unwrap().remove("counts");
        let a = comment_view_to_activity(&cv["comment"], &cv, "https://lemmy.world/post/58857491")
            .expect("comment maps");
        assert!(
            a["object"].get("_bytescape_counts").is_none(),
            "no counts reported → no _bytescape_counts key"
        );
    }

    /// The render-before-ingest fast path never reaches
    /// `hydrate_comment_reactions`, so its rows must arrive with tallies
    /// folded into `reaction_counts` (👍/👎 chips) — same rule as hydration:
    /// positive counts create the chip, an all-zero comment stays `None`.
    #[test]
    fn comment_view_to_item_folds_vote_tallies_for_the_fast_path() {
        let item = comment_view_to_item(&lemmy_comment_view()).expect("item maps");
        assert_eq!(item.upvotes, Some(5));
        assert_eq!(item.downvotes, Some(1));
        assert_eq!(item.likes_count, 5, "heart falls back to counts.upvotes");
        let rc = item.reaction_counts.as_ref().expect("chips present");
        assert_eq!(rc.get("👍"), Some(&5));
        assert_eq!(rc.get("👎"), Some(&1));

        let mut zero = lemmy_comment_view();
        zero["counts"]["upvotes"] = serde_json::json!(0);
        zero["counts"]["downvotes"] = serde_json::json!(0);
        let item = comment_view_to_item(&zero).expect("item maps");
        assert_eq!(item.upvotes, Some(0));
        assert!(
            item.reaction_counts.is_none(),
            "an all-zero comment omits reaction_counts (never an empty map)"
        );
    }

    /// Comment URIs must resolve against the comment REST endpoint — including
    /// PieFed's nested `/post/{post}/comment/{id}` shape, which the post
    /// parser would otherwise match and refresh the WRONG object.
    #[test]
    fn comment_url_parser_matches_lemmy_and_piefed_shapes() {
        assert_eq!(
            comment_url_to_host_and_id("https://lemmy.world/comment/30418840"),
            Some(("lemmy.world".to_string(), "30418840".to_string()))
        );
        assert_eq!(
            comment_url_to_host_and_id("https://piefed.ca/post/123/comment/456"),
            Some(("piefed.ca".to_string(), "456".to_string()))
        );
        assert_eq!(
            comment_url_to_host_and_id("https://lemmy.world/comment/7#context"),
            Some(("lemmy.world".to_string(), "7".to_string())),
            "an AP id fragment is dropped"
        );
        // Not comment URLs → the caller falls through to the post/AP branches.
        assert_eq!(comment_url_to_host_and_id("https://lemmy.world/post/9"), None);
        assert_eq!(comment_url_to_host_and_id("https://lemmy.world/comment/new"), None);
        assert_eq!(comment_url_to_host_and_id("http://lemmy.world/comment/9"), None);
    }

    /// Issue #25: the REST fallback must accept both Mastodon status-URI
    /// shapes (canonical + web permalink) and nothing else — a Lemmy
    /// `/post/{id}` tail is numeric too but belongs to the post branch, and a
    /// non-numeric or non-https id is never guessed (per
    /// `status_id_from_uri`'s contract).
    #[test]
    fn mastodon_status_endpoint_pins_host_and_status_id() {
        assert_eq!(
            mastodon_status_endpoint("https://mastodon.test/users/alice/statuses/12345"),
            Some(("mastodon.test".to_string(), "12345".to_string())),
            "canonical status URI"
        );
        assert_eq!(
            mastodon_status_endpoint("https://mastodon.test/@alice/12345"),
            Some(("mastodon.test".to_string(), "12345".to_string())),
            "web permalink"
        );
        assert_eq!(
            mastodon_status_endpoint("https://lemmy.test/post/9"),
            None,
            "Lemmy post tails must never probe /api/v1/statuses/"
        );
        assert_eq!(
            mastodon_status_endpoint("https://mastodon.test/users/alice/statuses/abc"),
            None,
            "a non-numeric tail is not an id"
        );
        assert_eq!(
            mastodon_status_endpoint("at://did:plc:x/app.bsky.feed.post/1"),
            None,
            "Bluesky at:// is reconciled separately, never probed"
        );
    }

    /// Issue #25: the status JSON reader needs both totals present-or-absent
    /// semantics — a source with neither field reports NO counts (never a
    /// zero), while a single present field reads beside its absent sibling as
    /// `0`.
    #[test]
    fn status_counts_reads_favourites_and_replies() {
        let both = serde_json::json!({"favourites_count": 3, "replies_count": 1});
        assert_eq!(status_counts_from_json(&both), Some((3, 1)));
        let fav_only = serde_json::json!({"favourites_count": 0});
        assert_eq!(status_counts_from_json(&fav_only), Some((0, 0)));
        let rep_only = serde_json::json!({"replies_count": 2});
        assert_eq!(status_counts_from_json(&rep_only), Some((0, 2)));
        let neither = serde_json::json!({"id": "1"});
        assert_eq!(status_counts_from_json(&neither), None, "no counts → None");
        let nulled = serde_json::json!({"favourites_count": null, "replies_count": null});
        assert_eq!(status_counts_from_json(&nulled), None, "nulls are absent too");
    }

    // ── Count reconciliation (DB-gated: skipped without DATABASE_URL) ──

    /// A caller-supplied `fresh_secs` replaces BOTH age-scaled windows: a row
    /// reconciled a moment ago falls outside a 1 h window (ineligible) yet
    /// inside a 0 s window (eligible) — the 5 s poll gate in one assertion pair.
    #[tokio::test]
    async fn eligible_refresh_uris_honors_fresh_secs() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let uri = format!("https://fresh.test/post/{u}");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, counts_refreshed_at) \
             VALUES ($1, $2, $3, 'fresh window test', now(), now())",
        )
        .bind(&uri)
        .bind(format!("cidfresh{u}"))
        .bind(format!("did:plc:fresh{u}"))
        .execute(&pool)
        .await
        .expect("row insert");
        let uris = vec![uri.clone()];

        let with_window =
            eligible_refresh_uris(&pool, &uris, Some(3600.0)).await;
        assert!(
            !with_window.contains(&uri),
            "row refreshed now must be ineligible under a 1h window"
        );

        let zero_window = eligible_refresh_uris(&pool, &uris, Some(0.0)).await;
        assert!(
            zero_window.contains(&uri),
            "same row must be eligible under a 0s window"
        );

        // A URI in failure backoff drops out of the eligible set (a dead
        // source must not re-enter every pass and starve the budget), and a
        // recorded success clears it back into the window.
        record_failure(&uri);
        let blocked = eligible_refresh_uris(&pool, &uris, Some(0.0)).await;
        assert!(
            !blocked.contains(&uri),
            "URI in failure backoff must be excluded from eligibility"
        );
        record_success(&uri);
        let cleared = eligible_refresh_uris(&pool, &uris, Some(0.0)).await;
        assert!(
            cleared.contains(&uri),
            "record_success must restore eligibility"
        );

        // The vote-freeze gate (migration 121): a fresh vote stamp excludes
        // the row even under a 0s freshness window, an expired stamp (past
        // VOTE_REFRESH_GRACE_SECS) does not, and clearing back to NULL keeps
        // the pre-stamp behavior.
        sqlx::query("UPDATE appview_posts SET counts_vote_at = now() WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("vote stamp");
        let frozen = eligible_refresh_uris(&pool, &uris, Some(0.0)).await;
        assert!(
            !frozen.contains(&uri),
            "a freshly vote-stamped row must be ineligible until the grace passes"
        );
        sqlx::query(
            "UPDATE appview_posts \
             SET counts_vote_at = now() - make_interval(secs => $2) WHERE uri = $1",
        )
        .bind(&uri)
        .bind(VOTE_REFRESH_GRACE_SECS + 1.0)
        .execute(&pool)
        .await
        .expect("grace expiry");
        let expired = eligible_refresh_uris(&pool, &uris, Some(0.0)).await;
        assert!(
            expired.contains(&uri),
            "an expired vote stamp must not block reconciliation"
        );
        sqlx::query("UPDATE appview_posts SET counts_vote_at = NULL WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await
            .expect("stamp clear");

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await;
    }

    // ── Vote-bounce freeze (DECISIONS.md 2026-12-03): write-path guards ──

    /// Symptom 3, arm 1 (race TOCTOU): a vote interaction stamps
    /// `counts_vote_at` and the optimistic delta lands first; a reconciliation
    /// that slips in after the stamp must NOT overwrite it (the N+1 → N
    /// bounce). The pre-guard `update_counts` wrote unconditionally.
    #[tokio::test]
    async fn counts_write_honors_vote_stamp_race() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let uri = format!("https://race.test/post/{u}");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, \
             counts_refreshed_at, counts_vote_at, like_count, upvote_count, downvote_count) \
             VALUES ($1, $2, $3, 'vote stamp race', now(), now(), now(), 5, 5, 0)",
        )
        .bind(&uri)
        .bind(format!("cidrace{u}"))
        .bind(format!("did:plc:race{u}"))
        .execute(&pool)
        .await
        .expect("row insert");

        let wrote = update_counts(&pool, &uri, 9, 9, 0, 0).await;
        assert!(
            !wrote,
            "a fresh vote stamp must block the count write (TOCTOU race)"
        );
        let (like, up): (i32, i32) = sqlx::query_as(
            "SELECT like_count, upvote_count FROM appview_posts WHERE uri = $1",
        )
        .bind(&uri)
        .fetch_one(&pool)
        .await
        .expect("read back");
        assert_eq!(
            (like, up),
            (5, 5),
            "a blocked write must leave the optimistic vote counts untouched"
        );

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await;
    }

    /// Comment-row mirror of `counts_write_honors_vote_stamp_race`: comment
    /// tally rows are stamped by the same `/api/groups/vote` path, so the
    /// comment write (`update_comment_counts`) must refuse a reconciliation
    /// that slips in while the row's optimistic counts are frozen — the same
    /// ms-scale race the post-path write already guards.
    #[tokio::test]
    async fn comment_counts_write_honors_vote_stamp_race() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let uri = format!("https://race.test/comment/{u}");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, \
             counts_refreshed_at, counts_vote_at, like_count, upvote_count, downvote_count) \
             VALUES ($1, $2, $3, 'comment vote stamp race', now(), now(), now(), 5, 5, 0)",
        )
        .bind(&uri)
        .bind(format!("cidcrace{u}"))
        .bind(format!("did:plc:crace{u}"))
        .execute(&pool)
        .await
        .expect("row insert");

        let wrote = update_comment_counts(&pool, &uri, 9, 9, 0).await;
        assert!(
            !wrote,
            "a fresh vote stamp must block the comment count write (TOCTOU race)"
        );
        let (like, up): (i32, i32) = sqlx::query_as(
            "SELECT like_count, upvote_count FROM appview_posts WHERE uri = $1",
        )
        .bind(&uri)
        .fetch_one(&pool)
        .await
        .expect("read back");
        assert_eq!(
            (like, up),
            (5, 5),
            "a blocked write must leave the optimistic comment vote counts untouched"
        );

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await;
    }

    /// Symptom 3, arms 2+3 (queue-aware freeze): with the stamp already
    /// lapsed, a local vote whose outbound delivery is still PENDING keeps the
    /// freeze armed — on BOTH the write path (`update_counts` refuses) and the
    /// read path (`eligible_refresh_uris` excludes). Delivery (`delivered`) or
    /// a dead-letter (`failed`) releases it: the source has either ingested
    /// the vote or given up on it.
    #[tokio::test]
    async fn counts_write_freeze_arms_against_pending_deliveries() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let uri = format!("https://queue.test/post/{u}");
        // Stamp already lapsed: only the pending-queue arm can block.
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, \
             counts_refreshed_at, counts_vote_at, like_count, upvote_count, downvote_count) \
             VALUES ($1, $2, $3, 'queue freeze test', now(), now(), \
                     now() - make_interval(secs => $4), 3, 3, 0)",
        )
        .bind(&uri)
        .bind(format!("cidqueue{u}"))
        .bind(format!("did:plc:queue{u}"))
        .bind(VOTE_REFRESH_GRACE_SECS + 10.0)
        .execute(&pool)
        .await
        .expect("row insert");

        let activity_id = format!("https://bytescape.social/activities/freeze-{u}");
        sqlx::query(
            "INSERT INTO ap_activities (id, actor_id, activity_type, object_id, \
             direction, payload) VALUES ($1, $2, 'Like', $3, 'out', '{}')",
        )
        .bind(&activity_id)
        .bind("https://bytescape.social/users/freeze-test/serviceActor")
        .bind(&uri)
        .execute(&pool)
        .await
        .expect("activity insert");
        sqlx::query(
            "INSERT INTO ap_delivery_queue (activity_id, inbox_url, status) \
             VALUES ($1, $2, 'pending')",
        )
        .bind(&activity_id)
        .bind(format!("https://queue.test/inbox/{u}"))
        .execute(&pool)
        .await
        .expect("queue insert");

        let uris = vec![uri.clone()];
        // Read path: a pending outbound vote keeps the row ineligible.
        let pending = eligible_refresh_uris(&pool, &uris, Some(0.0)).await;
        assert!(
            !pending.contains(&uri),
            "a row with a pending outbound vote must stay ineligible for refresh"
        );
        // Write path: the count write is refused too.
        let wrote = update_counts(&pool, &uri, 7, 7, 0, 0).await;
        assert!(
            !wrote,
            "a pending (non-delivered) outbound vote must block the count write"
        );
        let (up,): (i32,) = sqlx::query_as(
            "SELECT upvote_count FROM appview_posts WHERE uri = $1",
        )
        .bind(&uri)
        .fetch_one(&pool)
        .await
        .expect("read back");
        assert_eq!(up, 3, "a blocked write must leave stored counts untouched");

        // Delivered: the source ingested the Like — both paths release.
        sqlx::query("UPDATE ap_delivery_queue SET status = 'delivered' WHERE activity_id = $1")
            .bind(&activity_id)
            .execute(&pool)
            .await
            .expect("mark delivered");
        let delivered = eligible_refresh_uris(&pool, &uris, Some(0.0)).await;
        assert!(
            delivered.contains(&uri),
            "a delivered vote must restore refresh eligibility"
        );
        assert!(
            update_counts(&pool, &uri, 7, 7, 0, 0).await,
            "a delivered vote must release the count write"
        );

        // Dead-letter: delivery gave up (`failed`) — likewise releases.
        sqlx::query("UPDATE ap_delivery_queue SET status = 'failed' WHERE activity_id = $1")
            .bind(&activity_id)
            .execute(&pool)
            .await
            .expect("mark failed");
        assert!(
            update_counts(&pool, &uri, 8, 8, 0, 0).await,
            "a dead-lettered vote must release the count write"
        );

        let _ = sqlx::query("DELETE FROM ap_delivery_queue WHERE activity_id = $1")
            .bind(&activity_id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM ap_activities WHERE id = $1")
            .bind(&activity_id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await;
    }

    /// Pollution zeroing rides the same freeze ([`freeze_lapsed`]): a
    /// non-Lemmy row with a fresh vote stamp or a pending outbound vote keeps
    /// its optimistic counts (zeroing under the stamp would clobber the live
    /// delta); only a lapsed, queue-clean row is cleared. Lemmy-shaped rows
    /// are never zeroed — home platform owns the vote canon — regardless of
    /// stamp. The stamp/queue arms are the same predicate proven RED by
    /// `counts_write_honors_vote_stamp_race` /
    /// `counts_write_freeze_arms_against_pending_deliveries`.
    #[tokio::test]
    async fn clear_vote_pollution_honors_freeze() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let uri = format!("https://pollute.test/{u}");
        let lemmish_uri = format!("https://pollute.test/post/{u}");
        for (row_uri, stamp) in [(&uri, "now()"), (&lemmish_uri, "now()")] {
            sqlx::query(
                "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, \
                 counts_refreshed_at, counts_vote_at, like_count, upvote_count, downvote_count) \
                 VALUES ($1, $2, $3, 'pollution test', now(), now(), \
                         ($4::text)::timestamptz, 4, 4, 1)",
            )
            .bind(row_uri)
            .bind(format!("cidpoll{u}"))
            .bind(format!("did:plc:poll{u}"))
            .bind(stamp)
            .execute(&pool)
            .await
            .expect("row insert");
        }

        // Fresh stamp, non-Lemmy: zeroing blocked, counts untouched.
        assert!(
            !clear_vote_pollution(&pool, &uri, false).await,
            "a fresh vote stamp must block pollution zeroing"
        );
        let (up,): (i32,) =
            sqlx::query_as("SELECT upvote_count FROM appview_posts WHERE uri = $1")
                .bind(&uri)
                .fetch_one(&pool)
                .await
                .expect("read back");
        assert_eq!(up, 4, "a blocked zeroing must leave the optimistic delta intact");

        // Lemmy-shaped: never zeroed, stamp or not.
        assert!(
            !clear_vote_pollution(&pool, &lemmish_uri, true).await,
            "a lemmish row must never be zeroed"
        );

        // Stamp lapsed + no pending outbound vote: the stale pollution clears.
        sqlx::query(
            "UPDATE appview_posts SET counts_vote_at = now() - make_interval(secs => $2) \
             WHERE uri = $1",
        )
        .bind(&uri)
        .bind(VOTE_REFRESH_GRACE_SECS + 1.0)
        .execute(&pool)
        .await
        .expect("stamp expiry");
        assert!(
            clear_vote_pollution(&pool, &uri, false).await,
            "a lapsed stamp with a clean queue must release the zeroing"
        );
        let (up,): (i32,) =
            sqlx::query_as("SELECT upvote_count FROM appview_posts WHERE uri = $1")
                .bind(&uri)
                .fetch_one(&pool)
                .await
                .expect("read back after clear");
        assert_eq!(up, 0, "the stale AP-Like pollution must be zeroed");

        for row_uri in [&uri, &lemmish_uri] {
            let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
                .bind(row_uri)
                .execute(&pool)
                .await;
        }
    }

    /// N2 test (a): an `at://` row has no fetchable counts source —
    /// `refresh_one_counts` returns false WITHOUT touching the network or the
    /// stored counts (the pollution zeroing lives behind the https fetch).
    #[tokio::test]
    async fn refresh_one_counts_at_scheme_no_network_no_zero() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let uri = format!("at://did:plc:testat{u}/app.bsky.feed.post/{u}");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, \
             like_count, upvote_count, downvote_count) \
             VALUES ($1, $2, $3, 'at scheme refresh', now(), 4, 4, 1)",
        )
        .bind(&uri)
        .bind(format!("cidat{u}"))
        .bind(format!("did:plc:at{u}"))
        .execute(&pool)
        .await
        .expect("row insert");

        let refreshed = refresh_one_counts(&pool, &uri).await;
        assert!(!refreshed, "an at:// row has no fetchable counts source");
        let (like, up, down): (i32, i32, i32) = sqlx::query_as(
            "SELECT like_count, upvote_count, downvote_count FROM appview_posts WHERE uri = $1",
        )
        .bind(&uri)
        .fetch_one(&pool)
        .await
        .expect("read back");
        assert_eq!(
            (like, up, down),
            (4, 4, 1),
            "an unfetchable row's stored counts must be untouched"
        );

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await;
    }

    // ── Pure unit tests (no DB) ──

    #[test]
    fn next_backoff_secs_sequences_and_caps() {
        assert_eq!(
            [0u32, 1, 2, 3, 4, 5, 99].map(next_backoff_secs),
            [5u64, 10, 20, 40, 60, 60, 60],
            "5,10,20,40 then capped at 60"
        );
    }

    /// Per-URI failure backoff: arms on first failure, extends on repeat,
    /// clears on success (idempotently). Unique key — the BACKOFF map is a
    /// process-global static shared by parallel tests.
    #[test]
    fn per_uri_backoff_blocks_then_success_clears() {
        let uri = format!("https://backoff.test/post/{}", crate::ap::testutil::unique());
        assert!(backoff_ok(&uri), "unknown URI is immediately eligible");
        record_failure(&uri);
        assert!(!backoff_ok(&uri), "first failure arms a 5 s backoff");
        record_failure(&uri);
        assert!(!backoff_ok(&uri), "repeated failure extends the streak");
        record_success(&uri);
        assert!(backoff_ok(&uri), "success clears the backoff");
        record_success(&uri); // idempotent, like release()
        assert!(backoff_ok(&uri));
    }

    #[test]
    fn claim_release_dedupes_in_flight_uris() {
        let uri = format!("https://dedupe.test/post/{}", crate::ap::testutil::unique());
        assert!(claim(&uri), "fresh URI claims cleanly");
        assert!(
            !claim(&uri),
            "second claim fails while the first holder still holds it"
        );
        release(&uri);
        assert!(claim(&uri), "released URI claims again");
        release(&uri);
        release(&uri); // idempotent — never panics
    }

    async fn connect_pool() -> Option<sqlx::PgPool> {
        if std::env::var("DATABASE_URL").is_err() {
            let _ = dotenvy::dotenv();
        }
        let url = std::env::var("DATABASE_URL").ok()?;
        Some(sqlx::PgPool::connect(&url).await.expect("db connect"))
    }

    /// Owner bug: group cards showed 4 upvotes / 0 comments forever while the
    /// home instance had 36 / 11. Two invariants guard the reconciler's write:
    /// an empty fetch must never zero real numbers (the ingest upsert's
    /// established convention), and `reply_count` (the column most card
    /// queries read) must follow the fetched comment count up.
    #[tokio::test]
    async fn update_counts_never_zeroes_and_reconciles_reply_count() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let uri = format!("https://counts.test/post/{u}");
        let did = format!("did:plc:testcounts{u}");
        let inserted = sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, \
             upvote_count, downvote_count, comment_count, reply_count) \
             VALUES ($1, $2, $3, 'count reconciliation test', now(), 5, 1, 7, 2)",
        )
        .bind(&uri)
        .bind(format!("cid{u}"))
        .bind(&did)
        .execute(&pool)
        .await;
        assert!(inserted.is_ok(), "synthetic row inserts");

        // Empty fetch: every column keeps its real numbers.
        assert!(
            super::update_counts(&pool, &uri, 0, 0, 0, 0).await,
            "the row updates (freshness stamp) even for an empty fetch"
        );
        let (up, down, com, rep): (i32, i32, i32, i32) = sqlx::query_as(
            "SELECT upvote_count, downvote_count, comment_count, reply_count \
             FROM appview_posts WHERE uri = $1",
        )
        .bind(&uri)
        .fetch_one(&pool)
        .await
        .expect("row reads back");
        assert_eq!((up, down, com, rep), (5, 1, 7, 2), "an empty fetch never zeroes real counts");

        // Real fetch: counts land and reply_count follows the comment count up
        // (the card comment count reads reply_count on most feed paths). The
        // zero-guard keeps the stored downvote count: 0 never overwrites.
        assert!(super::update_counts(&pool, &uri, 9, 9, 0, 11).await);
        let (up, down, com, rep): (i32, i32, i32, i32) = sqlx::query_as(
            "SELECT upvote_count, downvote_count, comment_count, reply_count \
             FROM appview_posts WHERE uri = $1",
        )
        .bind(&uri)
        .fetch_one(&pool)
        .await
        .expect("row reads back");
        assert_eq!(
            (up, down, com, rep),
            (9, 1, 11, 11),
            "fetched counts land; replies reconcile up; a 0 never zeroes real numbers"
        );

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await;
    }

    /// A comment row's refresh writes ONLY the vote columns: `comment_count`
    /// / `reply_count` describe the POST the comment hangs off and must not
    /// move. Same zero-guard as the post reconciler.
    #[tokio::test]
    async fn update_comment_counts_writes_vote_columns_only() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let uri = format!("https://counts.test/comment/{u}");
        let did = format!("did:plc:testcc{u}");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, \
             like_count, upvote_count, downvote_count, comment_count, reply_count) \
             VALUES ($1, $2, $3, 'comment count test', now(), 3, 5, 1, 7, 2)",
        )
        .bind(&uri)
        .bind(format!("cid{u}"))
        .bind(&did)
        .execute(&pool)
        .await
        .expect("synthetic row inserts");

        // Real fetch: vote columns land, freshness stamps, post columns hold.
        assert!(super::update_comment_counts(&pool, &uri, 9, 9, 4).await);
        let (like, up, down, com, rep, fresh): (i32, i32, i32, i32, i32, bool) = sqlx::query_as(
            "SELECT like_count, upvote_count, downvote_count, comment_count, reply_count, \
             counts_refreshed_at IS NOT NULL FROM appview_posts WHERE uri = $1",
        )
        .bind(&uri)
        .fetch_one(&pool)
        .await
        .expect("row reads back");
        assert_eq!(
            (like, up, down, com, rep),
            (9, 9, 4, 7, 2),
            "vote columns land; comment_count/reply_count (the post's) never move"
        );
        assert!(fresh, "the freshness stamp lands");

        // Zero report: never zeroes stored counts.
        assert!(super::update_comment_counts(&pool, &uri, 0, 0, 0).await);
        let (like, up, down, com, rep): (i32, i32, i32, i32, i32) = sqlx::query_as(
            "SELECT like_count, upvote_count, downvote_count, comment_count, reply_count \
             FROM appview_posts WHERE uri = $1",
        )
        .bind(&uri)
        .fetch_one(&pool)
        .await
        .expect("row reads back");
        assert_eq!(
            (like, up, down, com, rep),
            (9, 9, 4, 7, 2),
            "an empty fetch never zeroes real counts"
        );

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await;
    }

    /// The lazy thread fetch renders N comments in the lightbox — the card
    /// count must match that N (owner: "0 comments" over a rendered thread),
    /// and a bounded fetch that saw only part of a thread must never lower a
    /// count the source already reported.
    #[tokio::test]
    async fn write_thread_count_matches_the_rendered_thread_without_lowering() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let uri = format!("https://counts.test/post/{u}");
        let did = format!("did:plc:testthread{u}");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, \
             comment_count, reply_count) \
             VALUES ($1, $2, $3, 'thread count test', now(), 11, 0)",
        )
        .bind(&uri)
        .bind(format!("cid{u}"))
        .bind(&did)
        .execute(&pool)
        .await
        .expect("synthetic row inserts");

        super::write_thread_count(&pool, &uri, 5).await;
        let (com, rep): (i32, i32) = sqlx::query_as(
            "SELECT comment_count, reply_count FROM appview_posts WHERE uri = $1",
        )
        .bind(&uri)
        .fetch_one(&pool)
        .await
        .expect("row reads back");
        assert_eq!((com, rep), (11, 11), "a partial thread fetch never lowers the count");

        super::write_thread_count(&pool, &uri, 14).await;
        let (com, rep): (i32, i32) = sqlx::query_as(
            "SELECT comment_count, reply_count FROM appview_posts WHERE uri = $1",
        )
        .bind(&uri)
        .fetch_one(&pool)
        .await
        .expect("row reads back");
        assert_eq!((com, rep), (14, 14), "the card count matches the rendered thread");

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&uri)
            .execute(&pool)
            .await;
    }
}

/// Refresh like/vote/comment counts for a batch of post URIs from their home
/// instances (owner bug: Mastodon likes showed 0 while the source had N).
/// Handles BOTH shapes:
/// * Lemmy/PieFed `/post/{id}` → REST `post_view/counts` (upvotes/downvotes/
///   comments); `like_count` (the ❤️) tracks the upvotes.
/// * Mastodon/AP `/statuses/…` (and any `https://` object) → the AP object's
///   `likes.totalItems` (❤️) / `replies.totalItems` — ❤️ only; an AP favourite
///   never touches `upvote_count` (home platform is canon for votes, see
///   [`refresh_one_counts`]).
/// Updates `like_count` (and vote columns only from vote-canon sources), so
/// the heart + votes never render a stale 0. Called fire-and-forget (async
/// spawn) so the first render is never blocked (refresh-on-view).
///
/// Budget: at most [`REFRESH_BUDGET`] posts per call, spent on the most-stale
/// rows first (never-reconciled first), skipping rows reconciled within
/// [`REFRESH_FRESH_SECS`] — so a repeated page view never re-hits a host and
/// every served post still converges (owner: a group post below the old
/// fixed `take(25)` window showed 4 upvotes / 0 comments forever while its
/// home instance had 36 / 11). Fetches run with small concurrency.
/// Returns `(updated, failed)`: rows successfully reconciled and rows whose
/// fetch failed (each failure arms that URI's [`record_failure`] backoff;
/// callers usually only need the first element).
pub async fn refresh_counts_for_posts(
    pool: &sqlx::PgPool,
    uris: &[String],
    fresh_secs: Option<f64>,
) -> (usize, usize) {
    let eligible = eligible_refresh_uris(pool, uris, fresh_secs).await;
    if eligible.is_empty() {
        return (0, 0);
    }
    // In-flight dedupe: a URI already being reconciled by a concurrent call
    // (render poll + endpoint poll + reconciler loop overlap) is skipped here
    // and re-considered by the next read / pass.
    let claimed: Vec<String> = eligible.iter().filter(|u| claim(u)).cloned().collect();
    if claimed.is_empty() {
        return (0, 0);
    }
    // Released synchronously when this future is dropped mid-await (timeout
    // cancellation), so a stalled fetch can never pin a URI forever; normal
    // completion releases per chunk below, shrinking the guard's list.
    let mut guard = ScopeGuard(claimed.clone());
    let mut updated = 0usize;
    let mut failed = 0usize;
    for chunk in claimed.chunks(REFRESH_CONCURRENCY) {
        let mut set = tokio::task::JoinSet::new();
        for uri in chunk {
            let pool = pool.clone();
            let uri = uri.clone();
            set.spawn(async move {
                let ok = refresh_one_counts(&pool, &uri).await;
                (uri, ok)
            });
        }
        while let Some(res) = set.join_next().await {
            if let Ok((uri, ok)) = res {
                // Per-URI failure backoff: a dead source must not re-enter
                // every pass and starve healthy rows out of the budget.
                if ok {
                    updated += 1;
                    record_success(&uri);
                } else {
                    failed += 1;
                    record_failure(&uri);
                }
            }
        }
        // The chunk's tasks are done — release its claims now so concurrent
        // callers can re-claim them (no `.await` here: a drop can't interleave).
        for uri in chunk {
            release(uri);
        }
        guard.0.retain(|u| !chunk.contains(u));
    }
    tracing::debug!("[counts] refresh-on-view: {updated}/{} rows reconciled", claimed.len());
    (updated, failed)
}

/// Count-reconciliation freshness window: a row stamped within this many
/// seconds is left alone (its counts are recent enough). Young posts accrue
/// votes/comments fast, so they re-reconcile on the short window and only
/// settle onto the long one after [`YOUNG_POST_SECS`].
const REFRESH_FRESH_SECS: f64 = 600.0;
const REFRESH_FRESH_SECS_YOUNG: f64 = 180.0;
const YOUNG_POST_SECS: f64 = 1800.0;
/// Max posts reconciled per served page.
const REFRESH_BUDGET: usize = 40;
/// SQL over-fetch before the backoff filter in [`eligible_refresh_uris`] —
/// wide enough to cover every realistic caller set (reconciler hot cap 200,
/// a rendered page ~50) so backoff-excluded dead rows never shrink the
/// eligible pool below [`REFRESH_BUDGET`] healthy rows.
const ELIGIBLE_OVERFETCH: usize = 200;
/// Concurrent fetches per refresh batch (politeness toward home instances).
const REFRESH_CONCURRENCY: usize = 8;

/// Freshness window shared by every "live" caller — render path, `POST
/// /api/counts`, and the reconciler loop: counts older than this are
/// re-reconciled from source before display, matching the client's ~4 s poll.
pub const LIVE_FRESH_SECS: f64 = 5.0;

/// URIs currently being reconciled by an in-flight refresh — one shared claim
/// per URI across every caller (render path, counts endpoint, reconciler loop),
/// so overlapping passes never fetch the same source twice concurrently.
static IN_FLIGHT: std::sync::LazyLock<parking_lot::Mutex<std::collections::HashSet<String>>> =
    std::sync::LazyLock::new(|| parking_lot::Mutex::new(std::collections::HashSet::new()));

/// Claim `uri` for reconciliation. Returns `false` when another caller already
/// holds it (the caller skips the URI this pass).
fn claim(uri: &str) -> bool {
    IN_FLIGHT.lock().insert(uri.to_string())
}

/// Release a claim taken by [`claim`] — idempotent (releasing an unclaimed URI
/// is a no-op, and the drop-guard path may race task completion).
fn release(uri: &str) {
    IN_FLIGHT.lock().remove(uri);
}

/// Seconds after a backoff wait expires during which the entry survives so a
/// re-failure extends its streak; untouched beyond that, it is pruned.
const BACKOFF_PRUNE_SECS: u64 = 600;

/// Per-URI refresh-failure backoff: `uri → (next_retry, streak)`. A URI whose
/// count refresh just failed is excluded from [`eligible_refresh_uris`] until
/// `next_retry`, so permanently-dead sources (moved instances, alpha-only
/// PieFed endpoints, 404 objects) can no longer occupy the whole
/// [`REFRESH_BUDGET`] and starve healthy stale rows out of every pass.
static BACKOFF: std::sync::LazyLock<
    parking_lot::Mutex<std::collections::HashMap<String, (std::time::Instant, u32)>>,
> = std::sync::LazyLock::new(|| {
    parking_lot::Mutex::new(std::collections::HashMap::new())
});

/// Drop entries whose wait expired more than [`BACKOFF_PRUNE_SECS`] ago — an
/// actively failing URI is re-recorded every pass and keeps its streak, while
/// a URI left unattempted for ~11 min starts a fresh streak later.
fn prune_backoff(
    m: &mut std::collections::HashMap<String, (std::time::Instant, u32)>,
    now: std::time::Instant,
) {
    m.retain(|_, (next, _)| now < *next + std::time::Duration::from_secs(BACKOFF_PRUNE_SECS));
}

/// Is `uri` free of an active failure backoff? Prunes expired entries first
/// (without resetting a live streak — an expired entry is eligible again but
/// still extends on the next failure).
fn backoff_ok(uri: &str) -> bool {
    let mut m = BACKOFF.lock();
    let now = std::time::Instant::now();
    prune_backoff(&mut m, now);
    m.get(uri).map_or(true, |&(next, _)| now >= next)
}

/// Record a failed refresh for `uri`: excluded from eligibility for
/// [`next_backoff_secs`]`(`streak`)` seconds (5, 10, 20, 40, then 60). A
/// repeated failure extends the streak; [`record_success`] clears it.
fn record_failure(uri: &str) {
    let mut m = BACKOFF.lock();
    let now = std::time::Instant::now();
    prune_backoff(&mut m, now);
    let streak = m.get(uri).map_or(0, |&(_, s)| s.saturating_add(1));
    let wait = next_backoff_secs(streak.saturating_sub(1));
    m.insert(uri.to_string(), (now + std::time::Duration::from_secs(wait), streak));
}

/// Clear `uri`'s failure backoff after a successful reconciliation.
fn record_success(uri: &str) {
    BACKOFF.lock().remove(uri);
}

/// Releases every claim it was constructed with on drop: covers the early
/// return paths of [`refresh_counts_for_posts`] AND future cancellation — a
/// timeout dropping the refresh future mid-`join` must not leave URIs claimed.
struct ScopeGuard(Vec<String>);

impl Drop for ScopeGuard {
    fn drop(&mut self) {
        for uri in &self.0 {
            release(uri);
        }
    }
}

/// After any local vote interaction on a post, source reconciliation is
/// frozen for this many seconds ([`groups::stamp_vote_window`] writes the
/// stamp into `appview_posts.counts_vote_at`). The vote applies a local +1
/// delta immediately, but the Like/Undo needs seconds-to-minutes to federate
/// into the source; without the freeze the next counts poll (5 s) re-fetches
/// source totals that predate our vote and clobbers the delta — the chip
/// visibly bounces N+1 → N right after clicking. 45 s covers typical
/// federation ingest with margin; after it, the source has ingested the vote
/// and reconciliation converges to source truth, which now includes it.
/// Independent of the caller's freshness window: freeze semantics never
/// scale with poller preference.
pub const VOTE_REFRESH_GRACE_SECS: f64 = 45.0;

/// The write-path half of the vote freeze, as a SQL predicate fragment for
/// use in a `WHERE` over `appview_posts`. True while the row's optimistic
/// counts must survive source reconciliation:
///
/// * the row's vote stamp (`counts_vote_at`) is still within
///   [`VOTE_REFRESH_GRACE_SECS`] (or was never stamped), OR — the write-path
///   arm added for symptom 3 — the row has an **undelivered outbound queue
///   entry**, i.e. a local vote (`Like`/`Dislike`, or an `Undo` of one, linked
///   through `ap_activities.object_id`) whose `ap_delivery_queue` row is still
///   `pending` with attempts remaining. A delivered or dead-lettered row no
///   longer freezes writes: the source has either ingested the vote or given
///   up on it.
///
/// `$grace` is the placeholder position carrying `VOTE_REFRESH_GRACE_SECS`.
/// Correlated on `appview_posts.uri` — usable from any statement over that
/// table (both the eligibility SELECT and the count UPDATEs).
fn freeze_lapsed(grace_param: u32) -> String {
    format!(
        "(counts_vote_at IS NULL \
         OR counts_vote_at < now() - make_interval(secs => ${grace})) \
         AND NOT EXISTS (SELECT 1 FROM ap_delivery_queue q \
           JOIN ap_activities a ON a.id = q.activity_id \
           WHERE q.status = 'pending' \
             AND q.attempts < q.max_attempts \
             AND ( \
               (a.direction = 'out' \
                AND a.activity_type IN ('Like', 'Dislike') \
                AND a.object_id = appview_posts.uri) \
               OR \
               (a.direction = 'out' \
                AND a.activity_type = 'Undo' \
                AND EXISTS (SELECT 1 FROM ap_activities o \
                            WHERE o.id = a.object_id \
                              AND o.activity_type IN ('Like', 'Dislike') \
                              AND o.object_id = appview_posts.uri)) \
             ))",
        grace = grace_param
    )
}

/// The subset of `uris` that needs a count reconciliation right now: rows
/// outside their freshness window, most-stale first, minus URIs in failure
/// backoff ([`backoff_ok`]), bounded to [`REFRESH_BUDGET`]. `fresh_secs =
/// Some(w)` replaces BOTH age-scaled windows with `w` (5 s for the render
/// path / endpoint / reconciler — "displayed counts equal the source at
/// display time"); `None` keeps the consts. The SQL fetch over-fetches
/// [`ELIGIBLE_OVERFETCH`] rows so backoff-filtered dead rows cannot crowd the
/// budget window: healthy stale rows below them in the ORDER are pulled in and
/// only then is the result sliced to [`REFRESH_BUDGET`].
async fn eligible_refresh_uris(
    pool: &sqlx::PgPool,
    uris: &[String],
    fresh_secs: Option<f64>,
) -> Vec<String> {
    // With a caller-supplied window the young/old distinction collapses: bind
    // the same value for both CASE arms (young window $2, old window $4).
    // The freeze predicate ($6 = VOTE_REFRESH_GRACE_SECS) keeps a post with a
    // fresh vote stamp — or an undelivered outbound vote — ineligible until
    // the source has had time to ingest the Like/Undo, so reconciliation
    // cannot clobber the local +/-1 delta (the N+1 → N bounce). See
    // [`freeze_lapsed`] / VOTE_REFRESH_GRACE_SECS; not caller-derived.
    let young = fresh_secs.unwrap_or(REFRESH_FRESH_SECS_YOUNG);
    let old = fresh_secs.unwrap_or(REFRESH_FRESH_SECS);
    let mut rows: Vec<String> = sqlx::query_as::<_, (String,)>(
        &format!(
            "SELECT uri FROM appview_posts \
             WHERE uri = ANY($1::text[]) \
               AND (counts_refreshed_at IS NULL \
                    OR counts_refreshed_at < now() - CASE \
                         WHEN created_at > now() - make_interval(secs => $3) \
                         THEN make_interval(secs => $2) \
                         ELSE make_interval(secs => $4) END) \
               AND {freeze} \
             ORDER BY counts_refreshed_at NULLS FIRST \
             LIMIT $5",
            freeze = freeze_lapsed(6),
        ),
    )
    .bind(uris)
    .bind(young)
    .bind(YOUNG_POST_SECS)
    .bind(old)
    .bind(ELIGIBLE_OVERFETCH as i64)
    .bind(VOTE_REFRESH_GRACE_SECS)
    .fetch_all(pool)
    .await
    .unwrap_or_default()
    .into_iter()
    .map(|(uri,)| uri)
    .collect();
    rows.retain(|u| backoff_ok(u));
    rows.truncate(REFRESH_BUDGET);
    rows
}

/// Per-URI failure backoff for [`record_failure`]: `5 << streak` seconds,
/// capped at 60 — 5, 10, 20, 40, then 60 forever. Pure for unit testing.
fn next_backoff_secs(streak: u32) -> u64 {
    match streak {
        0 => 5,
        1 => 10,
        2 => 20,
        3 => 40,
        _ => 60, // 5 << n overshoots the 60 s cap from here on
    }
}

/// Active count reconciler: every 10 s, re-reconcile the hot set — `https://`
/// rows created within the last 24 h, most-stale (never-reconciled) first,
/// capped at 200 — with the 5 s freshness window, so displayed counts converge
/// on the source even when no one is viewing the post. Failure handling is
/// per-URI ([`record_failure`]: a dead source drops out of eligibility for its
/// backoff window while healthy rows keep being attempted), so there is no
/// global pass backoff — a pass that attempted rows but updated none simply
/// warns and the per-URI windows carry the retry timing. Spawned from `main`
/// beside [`spawn_ap_public_feed_worker`] under the same `AP_INGEST_ENABLED`
/// gate.
pub fn spawn_counts_reconciler(pool: sqlx::PgPool) {
    tokio::spawn(async move {
        const PASS_INTERVAL: std::time::Duration = std::time::Duration::from_secs(10);
        let FRESH_SECS = LIVE_FRESH_SECS;
        loop {
            tokio::time::sleep(PASS_INTERVAL).await;
            let hot: Vec<String> = sqlx::query_scalar(
                "SELECT uri FROM appview_posts \
                 WHERE uri LIKE 'https://%' \
                   AND created_at > now() - interval '24 hours' \
                 ORDER BY counts_refreshed_at ASC NULLS FIRST \
                 LIMIT 200",
            )
            .fetch_all(&pool)
            .await
            .unwrap_or_default();
            if hot.is_empty() {
                continue;
            }
            let eligible = eligible_refresh_uris(&pool, &hot, Some(FRESH_SECS)).await;
            if eligible.is_empty() {
                continue; // everything fresh or in backoff — not a failure
            }
            let (updated, failed) =
                refresh_counts_for_posts(&pool, &hot, Some(FRESH_SECS)).await;
            if failed > 0 && updated == 0 {
                // Every attempted fetch failed (per-URI backoff now arms each
                // one); healthy rows were not among the attempts. `failed == 0`
                // with `updated == 0` means concurrent callers held every
                // claim — contention, not a failure, and logged silently.
                tracing::warn!(
                    "[counts] reconciler pass: all {failed} attempted fetches failed \
                     (0 updated) — per-URI backoff active"
                );
            } else if updated > 0 {
                tracing::info!(
                    "[counts] reconciler pass: {updated}/{eligible_len} eligible reconciled \
                     (hot set {hot_len})",
                    eligible_len = eligible.len(),
                    hot_len = hot.len(),
                );
            }
        }
    });
}

/// Refresh one post's counts. `like_count` = the ❤️ count; the 👍/👎 vote
/// columns carry upvotes/downvotes. Returns whether a row was updated.
///
/// A source that reports no counts at all (bot-challenged endpoint, AP object
/// without `likes`/`replies` totals) is treated as UNKNOWN, never as zero —
/// real numbers must not be zeroed by an empty fetch.
async fn refresh_one_counts(pool: &sqlx::PgPool, uri: &str) -> bool {
    // Comments FIRST: a PieFed comment URL (`/post/{post}/comment/{id}`) also
    // matches the post markers below, and refreshing it against the post
    // endpoint would stamp another object's counts onto the comment row.
    // Comment vote tallies come from `comment?id=` (`comment_view.counts`);
    // a host whose comment endpoint is dead (PieFed's alpha API rejects it)
    // must leave stored counts alone rather than fall through to the post
    // branch.
    if let Some((host, comment_id)) = comment_url_to_host_and_id(uri) {
        let v = match get_json(&format!("https://{host}/api/v3/comment?id={comment_id}")).await {
            Ok(v) => Some(v),
            Err(_) => get_json(&format!("https://{host}/api/alpha/comment?id={comment_id}"))
                .await
                .ok(),
        };
        if let Some(c) = v
            .as_ref()
            .and_then(|v| v.pointer("/comment_view/counts").or_else(|| v.get("counts")))
        {
            let up = c.get("upvotes").and_then(Value::as_i64).unwrap_or(0) as i32;
            let down = c.get("downvotes").and_then(Value::as_i64).unwrap_or(0) as i32;
            // ❤️ tracks the upvote total, as on posts.
            return update_comment_counts(pool, uri, up, up, down).await;
        }
        tracing::warn!("[counts] comment endpoint returned no counts for {uri} — leaving stored counts");
        return false;
    }
    // Lemmy / PieFed: REST post counts. BOTH take `id=` on the single-post
    // endpoint — `post_id=` is silently ignored (`couldnt_find_post` from
    // Lemmy, a validation error from PieFed), which made every group count
    // refresh a no-op (owner: "vote counts and comment threads are not
    // tracked for group content"). `id` first; the legacy names stay as a
    // fallback for forks.
    if let Some((host, post_id)) = post_url_to_host_and_id(uri) {
        let v = match get_json(&format!("https://{host}/api/v3/post?id={post_id}")).await {
            Ok(v) => Some(v),
            Err(_) => match get_json(&format!("https://{host}/api/alpha/post?id={post_id}")).await {
                Ok(v) => Some(v),
                Err(_) => {
                    get_json(&format!("https://{host}/api/v3/post?post_id={post_id}"))
                        .await
                        .ok()
                }
            },
        };
        if let Some(c) = v
            .as_ref()
            .and_then(|v| v.pointer("/post_view/counts").or_else(|| v.get("counts")))
        {
            let up = c.get("upvotes").and_then(Value::as_i64).unwrap_or(0) as i32;
            let down = c.get("downvotes").and_then(Value::as_i64).unwrap_or(0) as i32;
            let com = c
                .get("comments")
                .or_else(|| c.get("comment_count"))
                .and_then(Value::as_i64)
                .unwrap_or(0) as i32;
            // ❤️ (like) tracks the upvote total on forum posts.
            return update_counts(pool, uri, up, up, down, com).await;
        }
    }
    // Mastodon / AP object: `likes.totalItems` is the ❤️ count.
    if uri.starts_with("https://") {
        if let Ok(obj) = get_json_as(uri, "application/activity+json").await {
            let likes = obj
                .pointer("/likes/totalItems")
                .or_else(|| obj.get("likeCount"))
                .and_then(Value::as_i64)
                .map(|v| v as i32);
            let replies = obj
                .pointer("/replies/totalItems")
                .or_else(|| obj.get("replyCount"))
                .and_then(Value::as_i64)
                .map(|v| v as i32);
            if likes.is_none() && replies.is_none() {
                // Mastodon Notes carry NEITHER total on the AP object — the
                // public totals live behind the REST status endpoint, so every
                // mastodon row failed reconciliation forever and the ❤️ stayed
                // at 0 while the source showed 3 (owner: "post says 0 likes,
                // viewing on mastodon shows 3"). Public statuses answer an
                // unauthenticated GET; a host that answers 401/404 (or a
                // non-status URI that only looked like one) leaves stored
                // counts untouched — the same NEVER-zero contract as before.
                if let Some((host, status_id)) = mastodon_status_endpoint(uri) {
                    let status = get_json(&format!("https://{host}/api/v1/statuses/{status_id}"))
                        .await
                        .ok();
                    if let Some((fav, rep)) = status.as_ref().and_then(status_counts_from_json) {
                        // `up`/`down` stay 0: the non-zero guards keep the
                        // vote columns as they are — a Mastodon post has no
                        // 👍/👎, and writing the ❤️ total into `upvote_count`
                        // would render a duplicate vote chip beside the heart.
                        return update_counts(pool, uri, fav, 0, 0, rep).await;
                    }
                    tracing::warn!(
                        "[counts] status endpoint reported no counts for {uri} — leaving stored counts"
                    );
                    return false;
                }
                tracing::warn!("[counts] no counts on AP object for {uri} — leaving stored counts");
                return false;
            }
            // Canonicality ruling (DECISIONS.md 2026-12-03): the post's home
            // platform is canon for votes — Lemmy/PieFed owns the 👍/👎 vote
            // canon; a Mastodon favourite (AP `Like`) is a ❤️ ONLY and must
            // never land in `upvote_count` (it rendered spurious upvote
            // markers on non-discussion posts). A Lemmy-shaped URI that fell
            // through (REST endpoints dead) keeps AP-Like ≈ upvote: its home
            // platform still owns the vote canon. Non-Lemmy rows polluted by
            // the old mapping are actively cleared — the shared non-zero
            // guard would otherwise freeze them at the wrong value forever.
            let lemmish = post_url_to_host_and_id(uri).is_some()
                || comment_url_to_host_and_id(uri).is_some();
            let _ = clear_vote_pollution(pool, uri, lemmish).await;
            return update_counts(
                pool,
                uri,
                likes.unwrap_or(0),
                if lemmish { likes.unwrap_or(0) } else { 0 },
                0,
                replies.unwrap_or(0),
            )
            .await;
        }
    }
    tracing::warn!("[counts] refresh failed for {uri} (no fetchable counts source)");
    false
}

/// Persist refreshed counts (`like_count`, `upvote_count`, `downvote_count`,
/// `comment_count`) for `uri`, reconcile `reply_count` (the column the card
/// comment count reads on most feed paths) up to the fetched comment count,
/// and stamp `counts_refreshed_at` so the reconciler knows this row is fresh.
/// Per-column non-zero guard (same convention as the ingest upsert): a fetch
/// that reports 0 where the row has real numbers must not zero them.
///
/// Symptom 3 (vote-bounce freeze): a fresh vote stamp or an undelivered
/// outbound vote blocks the whole write — [`freeze_lapsed`] — and this returns
/// `false`. Returning false means "not written", NOT "fetch failed": the
/// caller's `record_failure` backoff never arms on it (benign — it just means
/// the row re-attempts eligibility next pass instead of re-fetching during the
/// freeze window).
async fn update_counts(
    pool: &sqlx::PgPool,
    uri: &str,
    like: i32,
    up: i32,
    down: i32,
    comment: i32,
) -> bool {
    let freeze = freeze_lapsed(6);
    sqlx::query(
        &format!(
            "UPDATE appview_posts SET \
               like_count = CASE WHEN $1 <> 0 THEN $1 ELSE like_count END, \
               upvote_count = CASE WHEN $2 <> 0 THEN $2 ELSE upvote_count END, \
               downvote_count = CASE WHEN $3 <> 0 THEN $3 ELSE downvote_count END, \
               comment_count = CASE WHEN $4 <> 0 THEN $4 ELSE comment_count END, \
               reply_count = GREATEST(COALESCE(reply_count, 0), $4), \
               counts_refreshed_at = now() \
             WHERE uri = $5 AND {freeze}",
        ),
    )
    .bind(like)
    .bind(up)
    .bind(down)
    .bind(comment)
    .bind(uri)
    .bind(VOTE_REFRESH_GRACE_SECS)
    .execute(pool)
    .await
    .map(|r| r.rows_affected() > 0)
    .unwrap_or(false)
}

/// Persist refreshed vote tallies for a comment row (`like_count` mirrors
/// upvotes, as on posts). A comment row has no meaningful `comment_count` /
/// `reply_count` — those columns describe the *post* the comment belongs to —
/// so they are never touched here. Same per-column non-zero guard as
/// [`update_counts`]: a fetch reporting 0 must not zero stored counts.
///
/// Symptom 3 (vote-bounce freeze): comment tally rows are stamped by the same
/// `/api/groups/vote` path, so the identical write-time guard applies — a fresh
/// vote stamp or an undelivered outbound vote blocks the whole write via
/// [`freeze_lapsed`], and this returns `false` ("not written", not "fetch
/// failed"; the caller's `record_failure` backoff never arms on it).
async fn update_comment_counts(pool: &sqlx::PgPool, uri: &str, like: i32, up: i32, down: i32) -> bool {
    let freeze = freeze_lapsed(5);
    sqlx::query(
        &format!(
            "UPDATE appview_posts SET \
               like_count = CASE WHEN $1 <> 0 THEN $1 ELSE like_count END, \
               upvote_count = CASE WHEN $2 <> 0 THEN $2 ELSE upvote_count END, \
               downvote_count = CASE WHEN $3 <> 0 THEN $3 ELSE downvote_count END, \
               counts_refreshed_at = now() \
             WHERE uri = $4 AND {freeze}",
        ),
    )
    .bind(like)
    .bind(up)
    .bind(down)
    .bind(uri)
    .bind(VOTE_REFRESH_GRACE_SECS)
    .execute(pool)
    .await
    .map(|r| r.rows_affected() > 0)
    .unwrap_or(false)
}

/// Zero stale AP-Like → `upvote_count` pollution left behind by the old
/// canonicality mapping on a NON-Lemmy row (DECISIONS.md 2026-12-03: the home
/// platform is canon for votes, so a Mastodon favourite is a ❤️ only). Lemmy/
/// PieFed-shaped rows keep their home-platform vote canon untouched — for them
/// this is a no-op.
///
/// Self-gating on `lemmish` (the caller parses the URI shape once and passes
/// it in), and the freeze rides inside the UPDATE ([`freeze_lapsed`]): a fresh
/// local vote stamp or an undelivered outbound vote keeps the row's optimistic
/// counts alive until the source has ingested the Like/Undo — zeroing a
/// polluting value under a fresh stamp would clobber the live optimistic delta.
/// Returns whether the row was actually cleared.
async fn clear_vote_pollution(
    pool: &sqlx::PgPool,
    uri: &str,
    lemmish: bool,
) -> bool {
    if lemmish {
        return false; // home-platform vote canon — never zeroed here
    }
    let freeze = freeze_lapsed(2);
    sqlx::query(&format!(
        "UPDATE appview_posts SET upvote_count = 0, downvote_count = 0 \
         WHERE uri = $1 AND {freeze}",
    ))
    .bind(uri)
    .bind(VOTE_REFRESH_GRACE_SECS)
    .execute(pool)
    .await
    .map(|r| r.rows_affected() > 0)
    .unwrap_or(false)
}

/// Record the comment count observed while fetching a remote thread, so the
/// card's comment count matches the thread the lightbox renders (owner:
/// "0 comments" shown directly above 11 rendered comments). GREATEST: a
/// bounded fetch that saw only part of a thread must never lower a count;
/// `reply_count` (read as the comment count by most card queries) mirrors the
/// reconciled comment count.
async fn write_thread_count(pool: &sqlx::PgPool, post_url: &str, comments: i32) {
    if comments <= 0 {
        return;
    }
    let _ = sqlx::query(
        "UPDATE appview_posts SET \
           comment_count = GREATEST(COALESCE(comment_count, 0), $1), \
           reply_count = GREATEST(COALESCE(reply_count, 0), $1, COALESCE(comment_count, 0)) \
         WHERE uri = $2",
    )
    .bind(comments)
    .bind(post_url)
    .execute(pool)
    .await;
}

/// Map one Lemmy/PieFed `comment_view` to a renderable comment item (no DB
/// work) — used by the render-before-ingest fast path.
fn comment_view_to_item(cv: &Value) -> Option<crate::api::feed::CommentItem> {
    let comment = cv.get("comment")?;
    let creator = cv.get("creator");
    let id = comment.get("ap_id").and_then(Value::as_str)?.to_string();
    let actor_id = creator
        .and_then(|c| c.get("actor_id"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let avatar = creator.and_then(|c| c.get("avatar")).and_then(Value::as_str);
    // Identical handle shape to the indexed-rows path (`@user@host` from the
    // actor URL) — a thread must not change author labels between the
    // render-before-ingest fetch and the durable-ingest re-read (owner:
    // "comments load and thread identically").
    let handle = ap_handle_local(actor_id);
    // Vote tallies live in `comment_view.counts` (Lemmy `comment/list` and
    // `comment?id=` both carry them; the `comment` row itself has no totals).
    // This path never reaches `hydrate_comment_reactions`, so fold the tallies
    // into `reaction_counts` here — same 👍/👎 rule: a positive count creates
    // the chip, an all-zero comment stays `None`.
    let counts = cv.get("counts");
    let count_of = |key: &str| -> Option<i32> {
        counts
            .and_then(|c| c.get(key))
            .and_then(Value::as_i64)
            .map(|n| n.clamp(0, i32::MAX as i64) as i32)
    };
    let upvotes = count_of("upvotes");
    let downvotes = count_of("downvotes");
    let mut reaction_counts: Option<std::collections::HashMap<String, u32>> = None;
    if upvotes.filter(|u| *u > 0).is_some() || downvotes.filter(|d| *d > 0).is_some() {
        let mut rc = std::collections::HashMap::new();
        if let Some(up) = upvotes.filter(|u| *u > 0) {
            rc.insert("👍".to_string(), up as u32);
        }
        if let Some(down) = downvotes.filter(|d| *d > 0) {
            rc.insert("👎".to_string(), down as u32);
        }
        reaction_counts = Some(rc);
    }
    Some(crate::api::feed::CommentItem {
        id,
        author_handle: handle,
        author_avatar: avatar.map(str::to_string),
        content: comment
            .get("content")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        created_at: comment
            .get("published")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        parent_id: None,
        likes_count: comment
            .get("likes")
            .or_else(|| comment.get("score"))
            .and_then(Value::as_i64)
            .or_else(|| upvotes.map(i64::from))
            .unwrap_or(0) as u32,
        media: vec![],
        embeds: vec![],
        author_url: (!actor_id.is_empty()).then(|| actor_id.to_string()),
        author_following: false,
        author_resolved: true,
        reaction_counts,
        user_reaction: None,
        upvotes,
        downvotes,
        my_vote: None,
        nsfw: false,
    })
}

/// `@user@host` from an AP actor URL (local mirror of the feed module's
/// helper, kept here so the fetch path need not reach across modules).
fn ap_handle_local(actor_id: &str) -> String {
    let host = actor_id
        .split("://")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or("");
    let name = actor_id.rsplit('/').next().unwrap_or("");
    if host.is_empty() || name.is_empty() {
        return actor_id.to_string();
    }
    format!("@{}@{}", name, host)
}

/// Fetch a post's comment thread and return renderable items IMMEDIATELY
/// (owner item 2: "render-before-ingest where safe… first screen fast, no long
/// spinner"). The durable DB ingest runs in the background from the same fetch.
pub async fn fetch_comment_items(
    pool: &sqlx::PgPool,
    post_url: &str,
) -> Result<Vec<crate::api::feed::CommentItem>, String> {
    let Some((host, post_id)) = post_url_to_host_and_id(post_url) else {
        return Err(format!("not a fetchable post URL: {post_url}"));
    };
    let mut items = Vec::new();
    let mut activities: Vec<Value> = Vec::new();
    for page in 1..=COMMENTS_MAX_PAGES {
        let v = match get_json(&format!(
            "https://{host}/api/v3/comment/list?post_id={post_id}&type_=All&sort=New&limit={COMMENTS_FETCH_LIMIT}&page={page}"
        ))
        .await
        {
            Ok(v) => Some(v),
            Err(_) => {
                get_json(&format!(
                    "https://{host}/api/alpha/comment/list?post_id={post_id}&type_=All&sort=New&limit={COMMENTS_FETCH_LIMIT}&page={page}"
                ))
                .await
                .ok()
            }
        };
        let Some(v) = v else { break };
        let Some(comments) = v.get("comments").and_then(Value::as_array) else {
            break;
        };
        if comments.is_empty() {
            break;
        }
        for cv in comments.iter().take(COMMENTS_FETCH_LIMIT) {
            if let Some(item) = comment_view_to_item(cv) {
                items.push(item);
            }
            if let Some(comment) = cv.get("comment") {
                if let Some(activity) = comment_view_to_activity(comment, cv, post_url) {
                    activities.push(activity);
                }
            }
        }
        if comments.len() < COMMENTS_FETCH_LIMIT {
            break; // last page
        }
    }
    // Reconcile the card's comment count with the thread just fetched — the
    // card must never say "0 comments" above the rendered thread (owner bug).
    write_thread_count(pool, post_url, items.len() as i32).await;
    // Background the durable ingest (writes appview_posts + tags) from the same
    // fetch — the first screen renders without waiting on DB writes.
    let db = pool.clone();
    tokio::spawn(async move {
        let Ok(mut conn) = db.acquire().await else { return };
        for activity in activities {
            let _ = super::ingest::ingest_activity(&mut conn, &activity, None).await;
        }
    });
    Ok(items)
}
