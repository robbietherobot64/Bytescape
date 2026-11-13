//! ActivityPub feed-ingestion mappers (Phase B).
//!
//! Maps remote AP objects into the derived indexes the feed already reads:
//! * `Note` → `appview_posts` — uri = the AP object URL, `author_did` = the AP
//!   actor URL, `author_handle` derived from the actor URL's host+path (the
//!   feed handle-resolver requires a non-NULL handle).
//! * Pixelfed `Story`/`Photo` → `appview_stories` — `media` = JSON array of
//!   media URLs, 24h lifetime from `published`.
//!
//! Every entry point is a no-op unless `AP_INGEST_ENABLED=true` (see
//! [`crate::ap::ap_ingest_enabled`]). Writes are additive and idempotent
//! (`ON CONFLICT (uri) DO UPDATE`): only `https://` AP rows are written; the
//! AT (Bluesky) rows and the AT read path are never touched.
//!
//! HTML stripping, timestamp parsing, attachment extraction, and Note → post
//! parsing are reused from [`crate::api::import_mastodon`] — not duplicated.

use chrono::{DateTime, Duration, Utc};
use serde_json::{json, Value};

use crate::api::import_mastodon::{
    attachment_urls, handle_from_url, html_to_text, post_from_note, ts_of,
};

// ─── Parsed objects ────────────────────────────────────────────────────────

/// A parsed ActivityPub `Note`, ready to be written to `appview_posts`.
#[derive(Debug, Clone)]
pub struct ApNote {
    /// Canonical object URL — becomes `appview_posts.uri`.
    pub object_url: String,
    /// `attributedTo` — the remote AP actor URL; becomes `author_did`.
    pub actor_url: String,
    /// Plain text (HTML stripped).
    pub content: String,
    /// `published` timestamp — becomes `created_at`.
    pub published: DateTime<Utc>,
    /// Attachment URLs.
    pub media_urls: Vec<String>,
    /// `tag` entries of type `Hashtag` (leading `#` stripped, deduped).
    /// Carried for interest/provenance consumers of [`parse_note`]; the
    /// `appview_posts` write path has no hashtags column, so nothing here
    /// reads it yet.
    #[allow(dead_code)]
    pub hashtags: Vec<String>,
}

/// A parsed Pixelfed `Story`/`Photo`, ready for `appview_stories`.
#[derive(Debug, Clone)]
pub struct ApStory {
    /// Canonical object URL — becomes `appview_stories.uri`.
    pub object_url: String,
    /// `attributedTo` — the remote AP actor URL; becomes `author_did`.
    pub actor_url: String,
    /// `published` timestamp — becomes `created_at`/`active_from`.
    pub published: DateTime<Utc>,
    /// Plain text caption, if any (HTML stripped).
    pub text: Option<String>,
    /// Media URLs — becomes the `media` JSON array.
    pub media_urls: Vec<String>,
}

// ─── Parsing ───────────────────────────────────────────────────────────────

/// Split `v` into `(object, wrapping Create activity)`. A bare object passes
/// through with `None`. Returns `None` for a `Create` whose `object` is a bare
/// reference (string URL) — resolving it would need a fetch this module never
/// does.
fn unwrap_create(v: &Value) -> Option<(&Value, Option<&Value>)> {
    if v.get("type").and_then(|t| t.as_str()) == Some("Create") {
        match v.get("object") {
            Some(obj @ Value::Object(_)) => Some((obj, Some(v))),
            _ => None,
        }
    } else {
        Some((v, None))
    }
}

/// An actor reference as a plain URL string — either a string or an embedded
/// actor object (`id`/`url`).
pub(crate) fn actor_url_str(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Object(o) => o
            .get("id")
            .or_else(|| o.get("url"))
            .and_then(|x| x.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        _ => None,
    }
}

/// The actor URL of an object (`attributedTo`), falling back to the wrapping
/// activity's `actor`/`attributedTo`.
pub(crate) fn actor_of(obj: &Value, wrapper: Option<&Value>) -> Option<String> {
    obj.get("attributedTo")
        .and_then(actor_url_str)
        .or_else(|| {
            wrapper.and_then(|w| {
                w.get("actor")
                    .or_else(|| w.get("attributedTo"))
                    .and_then(actor_url_str)
            })
        })
}

/// Hashtag names from a Note's `tag` array (leading `#` stripped, order
/// preserved, deduped). Non-Hashtag tags (Mention, Emoji) are skipped.
fn hashtag_names(note: &Value) -> Vec<String> {
    let Some(Value::Array(tags)) = note.get("tag") else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for t in tags {
        let Some(obj) = t.as_object() else { continue };
        let is_hashtag = obj
            .get("type")
            .and_then(|x| x.as_str())
            .is_some_and(|ty| ty.eq_ignore_ascii_case("Hashtag"));
        if !is_hashtag {
            continue;
        }
        let Some(name) = obj.get("name").and_then(|x| x.as_str()) else {
            continue;
        };
        let name = name.trim().trim_start_matches('#');
        if !name.is_empty() && seen.insert(name.to_string()) {
            out.push(name.to_string());
        }
    }
    out
}

/// The text-bearing AP object types that map to a feed post. `Note` is the
/// common case (Mastodon/Pixelfed posts, Lemmy comments); `Question` (Mastodon
/// polls), `Article` (Mastodon long-form / Lemmy articles), and
/// `Page`/`Audio`/`Video` (Lemmy link/media posts) carry the same post shape.
const NOTE_TYPES: [&str; 6] = ["Note", "Question", "Article", "Page", "Audio", "Video"];

/// Parse a text-bearing AP object — bare or wrapped in a `Create` — into an
/// [`ApNote`]. Reuses `post_from_note` from the Mastodon archive importer for
/// the HTML strip, timestamp, and attachment extraction. Title/link-bearing
/// objects (Lemmy `Page`, Mastodon `Article`) are normalized so their title or
/// link becomes the note content.
///
/// `None` = not a text-bearing object, missing `id`/`attributedTo`, missing
/// timestamp, or an entry with no text and no media (the validity gate).
pub fn parse_note(v: &Value) -> Option<ApNote> {
    let (obj, wrapper) = unwrap_create(v)?;
    let ty = obj.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if !NOTE_TYPES.contains(&ty) {
        return None;
    }
    let object_url = obj
        .get("id")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())?
        .to_string();
    let actor_url = actor_of(obj, wrapper)?;

    // Normalize title/link-bearing objects (Lemmy Page/Audio/Video, Mastodon
    // Article) onto the shape `post_from_note` reads: `content` carries the
    // title+body so a bare link post is not dropped as empty.
    let body_html = obj
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let title = obj
        .get("name")
        .or_else(|| obj.get("summary"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let link = obj
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let combined = if !title.is_empty() && !body_html.is_empty() {
        format!("{title}\n\n{body_html}")
    } else if !body_html.is_empty() {
        body_html
    } else if !title.is_empty() {
        title
    } else {
        link
    };
    let mut norm = obj.clone();
    if !combined.trim().is_empty() {
        norm["content"] = Value::String(combined);
    }

    // The Note's own `published` first; the wrapping Create's as fallback.
    let mut ts_sources: Vec<&Value> = vec![&norm];
    if let Some(w) = wrapper {
        ts_sources.push(w);
    }
    let parsed = post_from_note(&norm, &ts_sources, false).ok()?;
    Some(ApNote {
        object_url,
        actor_url,
        content: parsed.content_text,
        published: parsed.original_ts,
        media_urls: parsed.media_urls,
        hashtags: hashtag_names(obj),
    })
}

/// Media URLs of an object that *is* its own media (Pixelfed `Photo`): its
/// `url`/`href` — a plain string or a link array.
fn own_media_urls(obj: &Value) -> Vec<String> {
    for key in ["url", "href"] {
        let urls: Vec<String> = match obj.get(key) {
            Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
            Some(Value::Array(links)) => links
                .iter()
                .filter_map(|l| match l {
                    Value::String(s) => Some(s.clone()),
                    Value::Object(o) => o
                        .get("href")
                        .or_else(|| o.get("url"))
                        .and_then(|x| x.as_str())
                        .map(str::to_string),
                    _ => None,
                })
                .filter(|s| !s.is_empty())
                .collect(),
            _ => Vec::new(),
        };
        if !urls.is_empty() {
            return urls;
        }
    }
    Vec::new()
}

/// Parse a Pixelfed `Story` (or bare `Photo`) — bare or wrapped in a `Create`
/// — into an [`ApStory`]. Requires at least one media URL, mirroring the AT
/// story parser which rejects zero-media records.
///
/// `None` = not a Story/Photo, missing `id`/`attributedTo`/timestamp, or no
/// usable media.
pub fn parse_story(v: &Value) -> Option<ApStory> {
    let (obj, wrapper) = unwrap_create(v)?;
    let ty = obj.get("type").and_then(|t| t.as_str()).unwrap_or("");
    if ty != "Story" && ty != "Photo" {
        return None;
    }
    let object_url = obj
        .get("id")
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())?
        .to_string();
    let actor_url = actor_of(obj, wrapper)?;
    let published = ts_of(obj, &["published", "created_at"])
        .or_else(|| wrapper.and_then(|w| ts_of(w, &["published", "created_at"])))?;
    let mut media_urls = attachment_urls(obj);
    if media_urls.is_empty() {
        media_urls = own_media_urls(obj);
    }
    if media_urls.is_empty() {
        return None;
    }
    let text = obj
        .get("content")
        .and_then(|c| c.as_str())
        .map(html_to_text)
        .filter(|s| !s.trim().is_empty());
    Some(ApStory {
        object_url,
        actor_url,
        published,
        text,
        media_urls,
    })
}

// ─── Handle derivation ─────────────────────────────────────────────────────

/// `@user@instance` from an actor URL's host+path. The common `/users/name`
/// and `/@name` shapes go through the shared `handle_from_url`; other
/// single-segment actor paths (e.g. `/u/name`) fall back to the first path
/// segment. Returns `None` when no username can be extracted — callers must
/// then skip the write (`appview_posts.author_handle` must stay non-NULL).
fn derive_handle(actor_url: &str) -> Option<String> {
    if let Some((user, host)) = handle_from_url(actor_url) {
        return Some(format!("@{user}@{host}"));
    }
    let u = url::Url::parse(actor_url).ok()?;
    let host = u.host_str()?.to_lowercase();
    let seg = u
        .path()
        .trim_start_matches('/')
        .split('/')
        .next()
        .unwrap_or("")
        .trim_start_matches('@');
    if seg.is_empty() {
        None
    } else {
        Some(format!("@{}@{}", seg.to_lowercase(), host))
    }
}

// ─── Ingestion ─────────────────────────────────────────────────────────────

/// Upsert one [`ApNote`] into `appview_posts`. Idempotent
/// (`ON CONFLICT (uri) DO UPDATE`); interaction counts are preserved, like
/// every other upsert into the table.
///
/// No-op when `AP_INGEST_ENABLED` is off, or when no handle can be derived
/// from `actor_url` (a non-NULL `author_handle` is required by the feed's
/// handle-resolver).
pub async fn ingest_note(
    pool: impl sqlx::PgExecutor<'_>,
    note: &ApNote,
    handle_override: Option<&str>,
) -> Result<(), sqlx::Error> {
    if !crate::ap::ap_ingest_enabled() {
        return Ok(());
    }
    let Some(handle) = handle_override
        .map(|h| h.to_string())
        .or_else(|| derive_handle(&note.actor_url))
    else {
        return Ok(());
    };
    // AP objects have no CID: the object URL is the stable id (same value as
    // uri). `embeds` carries the media URLs in a self-describing array; the
    // current Bluesky-shaped embed parser ignores `url`-only image entries, so
    // `has_media` is the authoritative flag until a read-path url fallback
    // lands. Interaction counts (like_count etc.) are schema defaults.
    let embeds = (!note.media_urls.is_empty()).then(|| {
        json!(note
            .media_urls
            .iter()
            .map(|u| json!({ "type": "image", "url": u }))
            .collect::<Vec<_>>())
    });
    let has_media = !note.media_urls.is_empty();
    sqlx::query(
        r#"INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, reply_parent, reply_root, created_at, embeds, has_media)
           VALUES ($1, $2, $3, $4, $5, NULL, NULL, $6, $7, $8)
           ON CONFLICT (uri) DO UPDATE SET
             text = EXCLUDED.text,
             author_handle = COALESCE(EXCLUDED.author_handle, appview_posts.author_handle),
             embeds = COALESCE(EXCLUDED.embeds, appview_posts.embeds),
             has_media = appview_posts.has_media OR EXCLUDED.has_media,
             indexed_at = now()"#,
    )
    .bind(&note.object_url)
    .bind(&note.object_url)
    .bind(&note.actor_url)
    .bind(handle)
    .bind(note.content.replace('\u{0}', ""))
    .bind(note.published)
    .bind(embeds.as_ref())
    .bind(has_media)
    .execute(pool)
    .await
    .map(|_| ())
}

/// Upsert one [`ApStory`] into `appview_stories`. Live from `published`,
/// expiring 24h later (the Pixelfed/AT story lifetime). Idempotent; the
/// `ON CONFLICT` clause mirrors `consumer.rs::upsert_story_row` so interaction
/// counts survive re-ingests.
///
/// No-op when `AP_INGEST_ENABLED` is off.
pub async fn ingest_story(pool: impl sqlx::PgExecutor<'_>, story: &ApStory) -> Result<(), sqlx::Error> {
    if !crate::ap::ap_ingest_enabled() {
        return Ok(());
    }
    let media = json!(story.media_urls);
    let expires_at = story.published + Duration::hours(24);
    sqlx::query(
        r#"INSERT INTO appview_stories (uri, cid, author_did, created_at, active_from, expires_at, pinned, text, media, can_react, can_reply)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
           ON CONFLICT (uri) DO UPDATE SET
             cid = EXCLUDED.cid, text = EXCLUDED.text, media = EXCLUDED.media,
             active_from = EXCLUDED.active_from, expires_at = EXCLUDED.expires_at,
             pinned = EXCLUDED.pinned, can_react = EXCLUDED.can_react, can_reply = EXCLUDED.can_reply,
             updated_at = now()"#,
    )
    .bind(&story.object_url)
    .bind(&story.object_url)
    .bind(&story.actor_url)
    .bind(story.published)
    .bind(story.published)
    .bind(expires_at)
    .bind(false)
    .bind(story.text.as_deref().filter(|s| !s.trim().is_empty()))
    .bind(&media)
    .bind(true)
    .bind(true)
    .execute(pool)
    .await
    .map(|_| ())
}

/// Ingest one AP activity (or bare object) — the shared entry point for the
/// inbox receiver and the outbox poller.
///
/// Dispatch: `Create` → its object (`Note` → [`ingest_note`], `Story`/`Photo`
/// → [`ingest_story`]); a bare `Note`/`Story`/`Photo` → ingested directly.
///
/// Returns the number of rows ingested: `0` when `AP_INGEST_ENABLED` is off,
/// the activity type is unrecognized, or the object fails to parse; `Err` on a
/// DB failure (the message is the `sqlx::Error` display).
pub async fn ingest_activity(
    pool: impl sqlx::PgExecutor<'_>,
    activity: &Value,
    handle_override: Option<&str>,
) -> Result<usize, String> {
    if !crate::ap::ap_ingest_enabled() {
        return Ok(0);
    }
    match activity.get("type").and_then(|t| t.as_str()).unwrap_or("") {
        "Create" | "Note" | "Question" | "Article" | "Page" | "Audio" | "Video" => {
            if let Some(note) = parse_note(activity) {
                // Skip early when no handle is derivable: ingest_note would
                // no-op, and the count must reflect actual writes.
                if handle_override.is_none() && derive_handle(&note.actor_url).is_none() {
                    return Ok(0);
                }
                ingest_note(pool, &note, handle_override).await.map_err(|e| e.to_string())?;
                return Ok(1);
            }
            if let Some(story) = parse_story(activity) {
                ingest_story(pool, &story).await.map_err(|e| e.to_string())?;
                return Ok(1);
            }
            Ok(0)
        }
        "Story" | "Photo" => {
            if let Some(story) = parse_story(activity) {
                ingest_story(pool, &story).await.map_err(|e| e.to_string())?;
                return Ok(1);
            }
            Ok(0)
        }
        _ => Ok(0),
    }
}

// ─── Tests ─────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    async fn connect_pool() -> Option<sqlx::PgPool> {
        if std::env::var("DATABASE_URL").is_err() {
            let _ = dotenvy::dotenv();
            let _ = dotenvy::from_filename("bytescape-server/.env");
        }
        match std::env::var("DATABASE_URL") {
            Ok(url) => Some(sqlx::PgPool::connect(&url).await.expect("db connect")),
            Err(_) => {
                eprintln!("DATABASE_URL unset — skipping DB integration test");
                None
            }
        }
    }

    /// A realistic Mastodon `Create(Note)` with hashtag + image attachment.
    fn create_note_activity(suffix: &str) -> Value {
        serde_json::json!({
            "id": format!("https://mastodon.test/users/alice/statuses/{suffix}/activity"),
            "type": "Create",
            "actor": "https://mastodon.test/users/alice",
            "published": "2026-11-01T12:00:00Z",
            "to": ["https://www.w3.org/ns/activitystreams#Public"],
            "object": {
                "id": format!("https://mastodon.test/users/alice/statuses/{suffix}"),
                "type": "Note",
                "attributedTo": "https://mastodon.test/users/alice",
                "content": "<p>Hello <strong>fediverse</strong> &amp; friends!</p>",
                "published": "2026-11-01T12:00:00Z",
                "tag": [
                    {"type": "Hashtag", "href": "https://mastodon.test/tags/cats", "name": "cats"},
                    {"type": "Mention", "href": "https://mastodon.test/users/bob", "name": "@bob@mastodon.test"}
                ],
                "attachment": [
                    {"type": "Image", "mediaType": "image/jpeg", "url": "https://mastodon.test/media/abc123.jpeg"}
                ]
            }
        })
    }

    #[test]
    fn parse_note_accepts_lemmy_page_with_title_and_link() {
        // A Lemmy link post is a `Page` with a title + external URL and no body.
        let activity = serde_json::json!({
            "type": "Create",
            "actor": "https://lemmy.world/u/alice",
            "published": "2026-11-01T12:00:00Z",
            "object": {
                "id": "https://lemmy.world/post/123",
                "type": "Page",
                "attributedTo": "https://lemmy.world/u/alice",
                "name": "Cool link",
                "url": "https://example.com/article",
                "published": "2026-11-01T12:00:00Z"
            }
        });
        let note = parse_note(&activity).expect("Lemmy Page parses");
        assert_eq!(note.object_url, "https://lemmy.world/post/123");
        assert_eq!(note.actor_url, "https://lemmy.world/u/alice");
        assert!(
            note.content.contains("Cool link"),
            "title becomes content: {:?}",
            note.content
        );
    }

    #[test]
    fn parse_note_from_create_and_bare_note() {
        let activity = create_note_activity("1088");
        let note = parse_note(&activity).expect("Create+Note parses");
        assert_eq!(
            note.object_url,
            "https://mastodon.test/users/alice/statuses/1088"
        );
        assert_eq!(note.actor_url, "https://mastodon.test/users/alice");
        assert_eq!(note.content, "Hello fediverse & friends!");
        assert_eq!(note.published.to_rfc3339(), "2026-11-01T12:00:00+00:00");
        assert_eq!(
            note.media_urls,
            vec!["https://mastodon.test/media/abc123.jpeg"]
        );
        assert_eq!(note.hashtags, vec!["cats"]);

        // The bare Note parses to the same row.
        let bare = parse_note(&activity["object"]).expect("bare Note parses");
        assert_eq!(bare.object_url, note.object_url);
        assert_eq!(bare.content, note.content);
        assert_eq!(bare.published, note.published);
        assert_eq!(bare.media_urls, note.media_urls);
        assert_eq!(bare.hashtags, note.hashtags);

        // Non-Note objects are rejected.
        assert!(parse_note(&serde_json::json!({"type": "Like", "id": "https://mastodon.test/x"})).is_none());
    }

    #[test]
    fn parse_story_from_story_and_photo() {
        let story = serde_json::json!({
            "id": "https://pixelfed.test/users/alice/stories/9",
            "type": "Story",
            "attributedTo": "https://pixelfed.test/users/alice",
            "published": "2026-11-02T08:30:00Z",
            "content": "<p>beach day</p>",
            "attachment": [
                {"type": "Image", "mediaType": "image/jpeg", "url": "https://pixelfed.test/media/s9.jpeg"}
            ]
        });
        let parsed = parse_story(&story).expect("Story parses");
        assert_eq!(parsed.object_url, "https://pixelfed.test/users/alice/stories/9");
        assert_eq!(parsed.actor_url, "https://pixelfed.test/users/alice");
        assert_eq!(parsed.media_urls, vec!["https://pixelfed.test/media/s9.jpeg"]);
        assert_eq!(parsed.text.as_deref(), Some("beach day"));
        assert_eq!(parsed.published.to_rfc3339(), "2026-11-02T08:30:00+00:00");

        // Bare Photo: the object itself carries the media (no attachment).
        let photo = serde_json::json!({
            "id": "https://pixelfed.test/storage/1.jpg",
            "type": "Photo",
            "attributedTo": "https://pixelfed.test/users/alice",
            "published": "2026-11-02T09:00:00+00:00",
            "url": "https://pixelfed.test/media/1.jpg"
        });
        let parsed = parse_story(&photo).expect("Photo parses");
        assert_eq!(parsed.media_urls, vec!["https://pixelfed.test/media/1.jpg"]);
        assert_eq!(parsed.text, None);

        // A media-less object is rejected (mirrors the AT story parser).
        assert!(parse_story(&serde_json::json!({
            "id": "https://pixelfed.test/stories/empty",
            "type": "Story",
            "attributedTo": "https://pixelfed.test/users/alice",
            "published": "2026-11-02T08:30:00Z"
        }))
        .is_none());
    }

    /// End-to-end dispatch: `Create(Note)` and a bare `Note` both land one
    /// `appview_posts` row each with a non-NULL `author_handle`; re-ingesting
    /// is idempotent (one row per uri). Skips without `DATABASE_URL`.
    #[tokio::test]
    async fn ingest_activity_ingests_create_note_and_bare_note() {
        let Some(pool) = connect_pool().await else { return };
        // Edition 2024: `env::set_var` is unsafe. Tests only ever flip the
        // flag to "true" (the value every AP-ingest test needs).
        unsafe { std::env::set_var("AP_INGEST_ENABLED", "true") };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let create = create_note_activity(&suffix);
        let create_uri = format!("https://mastodon.test/users/alice/statuses/{suffix}");
        let bare_uri = format!("https://mastodon.test/users/bob/statuses/{suffix}");
        let bare = serde_json::json!({
            "id": bare_uri,
            "type": "Note",
            "attributedTo": "https://mastodon.test/users/bob",
            "content": "<p>bare note body</p>",
            "published": "2026-11-03T09:00:00Z"
        });

        let n1 = ingest_activity(&pool, &create, None).await.expect("ingest Create(Note)");
        let n2 = ingest_activity(&pool, &create, None)
            .await
            .expect("re-ingest Create(Note)");
        let n3 = ingest_activity(&pool, &bare, None).await.expect("ingest bare Note");

        let rows: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
            r#"SELECT uri, author_handle, text FROM appview_posts
               WHERE uri IN ($1, $2)"#,
        )
        .bind(&create_uri)
        .bind(&bare_uri)
        .fetch_all(&pool)
        .await
        .expect("select ingested rows");

        // Clean up before asserting so a failed assert leaves no fixture rows.
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri IN ($1, $2)")
            .bind(&create_uri)
            .bind(&bare_uri)
            .execute(&pool)
            .await;

        assert_eq!(n1, 1, "Create(Note) ingests");
        assert_eq!(n2, 1, "idempotent re-ingest upserts the same row");
        assert_eq!(n3, 1, "bare Note ingests");
        assert_eq!(rows.len(), 2, "one row per uri despite the re-ingest");

        let (_, handle, _) = rows
            .iter()
            .find(|r| r.0 == create_uri)
            .expect("Create(Note) row present");
        assert_eq!(
            handle.as_deref(),
            Some("@alice@mastodon.test"),
            "author_handle derived from the actor URL"
        );

        let (_, _, text) = rows
            .iter()
            .find(|r| r.0 == bare_uri)
            .expect("bare Note row present");
        assert_eq!(text.as_deref(), Some("bare note body"));
    }
}
