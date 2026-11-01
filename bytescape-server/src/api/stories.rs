//! API — Stories: scoped rail, explorer, own stories, seen state.
//!
//! All reads are flat-column queries over `appview_stories` / `appview_status`
//! with the social window enforced at query level: scheduled stories
//! (`active_from` in the future) and expired stories never leave here.

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

use crate::api::feed::sources::{get_followed_handles, resolve_followed_dids};
use crate::api::follow::extract_user_id;
use crate::{error::AppError, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/stories/rail", get(rail_handler))
        .route("/api/stories/explorer", get(explorer_handler))
        .route("/api/stories/mine", get(mine_handler))
        .route("/api/stories/seen", post(seen_handler))
}

// === Response shapes (flat sortable fields per spec) ===

#[derive(Debug, Serialize, Clone, Default)]
pub struct AuthorInfo {
    pub did: String,
    pub handle: String,
    pub display_name: Option<String>,
    pub avatar: Option<String>,
}

#[derive(Debug, Serialize, Clone)]
pub struct StoryItem {
    pub kind: String, // "story" | "status"
    pub uri: String,
    pub author_did: String,
    pub created_at: String,
    pub expires_at: Option<String>,
    pub active_from: Option<String>,
    pub pinned: bool,
    pub text: Option<String>,
    pub media: Option<serde_json::Value>,
    pub music_url: Option<String>,
    pub style: Option<serde_json::Value>,
    pub can_react: bool,
    pub can_reply: bool,
    pub like_count: i64,
    pub repost_count: i64,
    pub reply_count: i64,
    /// Only on /api/stories/mine: active | scheduled | never | archived.
    pub state: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct StoryGroup {
    pub author: AuthorInfo,
    pub seen: bool,
    pub items: Vec<StoryItem>,
}

#[derive(Debug, Serialize)]
pub struct RailResponse {
    pub groups: Vec<StoryGroup>,
}

#[derive(Debug, Serialize)]
pub struct ExplorerResponse {
    pub groups: Vec<StoryGroup>,
    pub total: usize,
}

#[derive(Debug, Serialize)]
pub struct MineResponse {
    pub items: Vec<StoryItem>,
}

// === Circle and author resolution ===

/// The viewer's circle: followed + matched users' DIDs.
async fn circle_dids(db: &PgPool, user_id: Uuid) -> Vec<String> {
    let handles = get_followed_handles(db, user_id).await;
    let (mut dids, _map) = resolve_followed_dids(db, &handles).await;

    // Matched friends (imported-contact matches) contribute their linked or
    // native DIDs.
    let matched: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT CASE WHEN user_a_id = $1 THEN user_b_id ELSE user_a_id END
         FROM social_graph_matches WHERE user_a_id = $1 OR user_b_id = $1",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
    .unwrap_or_default();

    if !matched.is_empty() {
        let linked: Vec<Option<String>> = sqlx::query_scalar(
            "SELECT external_id FROM linked_accounts WHERE user_id = ANY($1) AND external_id IS NOT NULL",
        )
        .bind(&matched)
        .fetch_all(db)
        .await
        .unwrap_or_default();
        let native: Vec<Option<String>> = sqlx::query_scalar(
            "SELECT did FROM pds_accounts WHERE user_id = ANY($1)",
        )
        .bind(&matched)
        .fetch_all(db)
        .await
        .unwrap_or_default();
        dids.extend(linked.into_iter().flatten());
        dids.extend(native.into_iter().flatten());
    }

    dids.sort();
    dids.dedup();
    dids
}

/// The viewer's own DIDs (linked Bluesky and/or native PDS).
async fn own_dids(db: &PgPool, user_id: Uuid) -> Vec<String> {
    let mut dids: Vec<String> = sqlx::query_scalar(
        "SELECT external_id FROM linked_accounts WHERE user_id = $1 AND external_id IS NOT NULL",
    )
    .bind(user_id)
    .fetch_all(db)
    .await
    .unwrap_or_default();
    let native: Vec<String> = sqlx::query_scalar("SELECT did FROM pds_accounts WHERE user_id = $1")
        .bind(user_id)
        .fetch_all(db)
        .await
        .unwrap_or_default();
    dids.extend(native);
    dids.sort();
    dids.dedup();
    dids
}

/// Best-effort display info per author: the did→handle map plus the
/// denormalized profile columns off the author's posts. Handles fall back to
/// the DID (the display convention).
async fn author_info(db: &PgPool, dids: &[String]) -> HashMap<String, AuthorInfo> {
    let mut out: HashMap<String, AuthorInfo> = HashMap::new();
    for d in dids {
        out.insert(
            d.clone(),
            AuthorInfo { did: d.clone(), handle: d.clone(), display_name: None, avatar: None },
        );
    }
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT did, handle FROM appview_did_handle WHERE did = ANY($1)",
    )
    .bind(dids)
    .fetch_all(db)
    .await
    .unwrap_or_default();
    for (did, handle) in rows {
        if let Some(a) = out.get_mut(&did) {
            a.handle = handle;
        }
    }
    let rows: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT DISTINCT ON (author_did) author_did, author_display_name, author_avatar
         FROM appview_posts WHERE author_did = ANY($1)",
    )
    .bind(dids)
    .fetch_all(db)
    .await
    .unwrap_or_default();
    for (did, display_name, avatar) in rows {
        if let Some(a) = out.get_mut(&did) {
            if a.display_name.is_none() {
                a.display_name = display_name;
            }
            if a.avatar.is_none() {
                a.avatar = avatar;
            }
        }
    }
    out
}

/// Bytescape-side status-card backgrounds keyed by author DID.
async fn status_styles(db: &PgPool, dids: &[String]) -> HashMap<String, serde_json::Value> {
    let rows: Vec<(String, serde_json::Value)> = sqlx::query_as(
        "SELECT la.external_id, u.status_style FROM users u
         JOIN linked_accounts la ON la.user_id = u.id
         WHERE la.external_id = ANY($1) AND u.status_style IS NOT NULL
         UNION ALL
         SELECT p.did, u.status_style FROM users u
         JOIN pds_accounts p ON p.user_id = u.id
         WHERE p.did = ANY($1) AND u.status_style IS NOT NULL",
    )
    .bind(dids)
    .bind(dids)
    .fetch_all(db)
    .await
    .unwrap_or_default();
    rows.into_iter().collect()
}

// === Assembly (pure) ===

fn rfc3339(ts: chrono::DateTime<chrono::Utc>) -> String {
    ts.to_rfc3339()
}

/// Order items within a group: pinned first (newest first among pinned), then
/// unpinned by recency. Status cards sort by their updated moment.
fn order_items(items: &mut Vec<StoryItem>) {
    items.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.created_at.cmp(&a.created_at))
    });
}

/// Suppress mirror-duplicate status cards: a status whose text is identical
/// to an active story by the same author is that story's caption mirror.
fn dedupe_mirror(items: &mut Vec<StoryItem>) {
    let story_texts: Vec<String> = items
        .iter()
        .filter(|i| i.kind == "story")
        .filter_map(|i| i.text.clone())
        .collect();
    items.retain(|i| {
        i.kind != "status"
            || i.text
                .as_ref()
                .map(|t| !story_texts.contains(t))
                .unwrap_or(true)
    });
}

fn story_state(item: &StoryItem) -> &'static str {
    if item.state.as_deref() == Some("archived") {
        return "archived";
    }
    if let Some(af) = &item.active_from {
        if af > &chrono::Utc::now().to_rfc3339() {
            return "scheduled";
        }
    }
    if item.expires_at.is_none() {
        "never"
    } else {
        "active"
    }
}

/// Group flat items by author. Groups order by most recent item; items are
/// ordered and mirror-deduped per spec. `seen_uris` marks fully-seen groups.
fn assemble_groups(
    items: Vec<StoryItem>,
    authors: &HashMap<String, AuthorInfo>,
    seen_uris: &std::collections::HashSet<String>,
) -> Vec<StoryGroup> {
    let mut by_author: HashMap<String, Vec<StoryItem>> = HashMap::new();
    for item in items {
        by_author.entry(item.author_did.clone()).or_default().push(item);
    }
    let mut groups: Vec<StoryGroup> = by_author
        .into_iter()
        .map(|(did, mut items)| {
            dedupe_mirror(&mut items);
            order_items(&mut items);
            let seen = !items.is_empty() && items.iter().all(|i| seen_uris.contains(&i.uri));
            StoryGroup {
                author: authors.get(&did).cloned().unwrap_or(AuthorInfo {
                    did: did.clone(),
                    handle: did,
                    display_name: None,
                    avatar: None,
                }),
                seen,
                items,
            }
        })
        .filter(|g| !g.items.is_empty())
        .collect();
    groups.sort_by(|a, b| {
        let ka = a.items.first().map(|i| i.created_at.clone()).unwrap_or_default();
        let kb = b.items.first().map(|i| i.created_at.clone()).unwrap_or_default();
        kb.cmp(&ka)
    });
    groups
}

// === Row fetching ===

#[derive(Debug, sqlx::FromRow)]
struct StoryRow {
    uri: String,
    author_did: String,
    created_at: chrono::DateTime<chrono::Utc>,
    active_from: Option<chrono::DateTime<chrono::Utc>>,
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
    pinned: bool,
    text: Option<String>,
    media: Option<serde_json::Value>,
    can_react: bool,
    can_reply: bool,
    like_count: i64,
    repost_count: i64,
    reply_count: i64,
    archived: bool,
    archive_media: Option<serde_json::Value>,
}

fn story_row_to_item(row: StoryRow) -> StoryItem {
    let mut item = StoryItem {
        kind: "story".into(),
        uri: row.uri,
        author_did: row.author_did,
        created_at: rfc3339(row.created_at),
        expires_at: row.expires_at.map(rfc3339),
        active_from: row.active_from.map(rfc3339),
        pinned: row.pinned,
        text: row.text,
        media: if row.archived { row.archive_media.or(row.media) } else { row.media },
        music_url: None,
        style: None,
        can_react: row.can_react,
        can_reply: row.can_reply,
        like_count: row.like_count,
        repost_count: row.repost_count,
        reply_count: row.reply_count,
        state: Some(if row.archived { "archived" } else { "active" }.into()),
    };
    if !row.archived {
        item.state = Some(story_state(&item).into());
    }
    item
}

const STORY_COLUMNS: &str = "uri, author_did, created_at, active_from, expires_at, pinned, text, media, can_react, can_reply, like_count, repost_count, reply_count, archived, archive_media";

/// Active stories (social window enforced at query level) for authors.
async fn fetch_active_stories(db: &PgPool, dids: &[String]) -> Result<Vec<StoryItem>, AppError> {
    let rows: Vec<StoryRow> = sqlx::query_as::<_, StoryRow>(&format!(
        "SELECT {STORY_COLUMNS} FROM appview_stories
         WHERE author_did = ANY($1)
           AND NOT archived
           AND (active_from IS NULL OR active_from <= now())
           AND (expires_at IS NULL OR expires_at > now())
         ORDER BY author_did, pinned DESC, created_at DESC"
    ))
    .bind(dids)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(story_row_to_item).collect())
}

/// All stories for authors regardless of window (own-stories view).
async fn fetch_all_stories(db: &PgPool, dids: &[String]) -> Result<Vec<StoryItem>, AppError> {
    let rows: Vec<StoryRow> = sqlx::query_as::<_, StoryRow>(&format!(
        "SELECT {STORY_COLUMNS} FROM appview_stories
         WHERE author_did = ANY($1)
         ORDER BY created_at DESC"
    ))
    .bind(dids)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(story_row_to_item).collect())
}

/// Active status cards (one per author, self-keyed) as story items.
async fn fetch_active_statuses(
    db: &PgPool,
    dids: &[String],
    styles: &HashMap<String, serde_json::Value>,
) -> Result<Vec<StoryItem>, AppError> {
    let rows: Vec<(String, Option<String>, Option<String>, chrono::DateTime<chrono::Utc>, i64, i64, i64, chrono::DateTime<chrono::Utc>)> =
        sqlx::query_as(
            "SELECT author_did, status, music_url, expires_at, like_count, repost_count, reply_count, updated_at
             FROM appview_status
             WHERE author_did = ANY($1) AND expires_at > now()
             ORDER BY updated_at DESC",
        )
        .bind(dids)
        .fetch_all(db)
        .await?;
    Ok(rows
        .into_iter()
        .map(|(did, status, music_url, expires_at, like, repost, reply, updated)| StoryItem {
            kind: "status".into(),
            uri: format!("at://{}/app.bsky.actor.status/self", did),
            author_did: did.clone(),
            created_at: rfc3339(updated),
            expires_at: Some(rfc3339(expires_at)),
            active_from: None,
            pinned: false,
            text: status,
            media: None,
            music_url,
            style: styles.get(&did).cloned(),
            can_react: true,
            can_reply: true,
            like_count: like,
            repost_count: repost,
            reply_count: reply,
            state: Some("active".into()),
        })
        .collect())
}

async fn fetch_seen(db: &PgPool, viewer: &str, uris: &[String]) -> std::collections::HashSet<String> {
    sqlx::query_scalar::<_, String>(
        "SELECT uri FROM appview_story_seen WHERE viewer_did = $1 AND uri = ANY($2)",
    )
    .bind(viewer)
    .bind(uris)
    .fetch_all(db)
    .await
    .unwrap_or_default()
    .into_iter()
    .collect()
}

// === Handlers ===

async fn rail_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<RailResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let dids = circle_dids(&state.db, user_id).await;
    if dids.is_empty() {
        return Ok(Json(RailResponse { groups: vec![] }));
    }
    let mut items = fetch_active_stories(&state.db, &dids).await?;
    let styles = status_styles(&state.db, &dids).await;
    items.extend(fetch_active_statuses(&state.db, &dids, &styles).await?);

    let authors = author_info(&state.db, &dids).await;
    let uris: Vec<String> = items.iter().map(|i| i.uri.clone()).collect();
    let seen_uris = fetch_seen(&state.db, &user_id.to_string(), &uris).await;

    Ok(Json(RailResponse {
        groups: assemble_groups(items, &authors, &seen_uris),
    }))
}

#[derive(Debug, Deserialize)]
pub struct ExplorerQuery {
    pub sort: Option<String>,   // "recent" (default) | "author"
    pub person: Option<String>, // handle/did/name substring
    pub kind: Option<String>,   // "both" (default) | "media" | "status"
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

async fn explorer_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ExplorerQuery>,
) -> Result<Json<ExplorerResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let dids = circle_dids(&state.db, user_id).await;
    if dids.is_empty() {
        return Ok(Json(ExplorerResponse { groups: vec![], total: 0 }));
    }
    let mut items = fetch_active_stories(&state.db, &dids).await?;
    let styles = status_styles(&state.db, &dids).await;
    items.extend(fetch_active_statuses(&state.db, &dids, &styles).await?);
    let authors = author_info(&state.db, &dids).await;
    let uris: Vec<String> = items.iter().map(|i| i.uri.clone()).collect();
    let seen_uris = fetch_seen(&state.db, &user_id.to_string(), &uris).await;

    let mut groups = assemble_groups(items, &authors, &seen_uris);

    // Kind filter drops non-matching items after assembly so mirror-deduped
    // status cards cannot resurrect through the filter.
    match query.kind.as_deref() {
        Some("media") => {
            for g in &mut groups {
                g.items.retain(|i| i.kind == "story");
            }
        }
        Some("status") => {
            for g in &mut groups {
                g.items.retain(|i| i.kind == "status");
            }
        }
        _ => {}
    }
    groups.retain(|g| !g.items.is_empty());

    // Person filter over handle / display name / did.
    if let Some(p) = query.person.as_deref().filter(|p| !p.trim().is_empty()) {
        let p = p.trim().to_lowercase();
        groups.retain(|g| {
            g.author.handle.to_lowercase().contains(&p)
                || g.author.did.to_lowercase().contains(&p)
                || g.author
                    .display_name
                    .as_deref()
                    .map(|n| n.to_lowercase().contains(&p))
                    .unwrap_or(false)
        });
    }

    // Author sort: display name (fallback handle) ascending.
    if query.sort.as_deref() == Some("author") {
        groups.sort_by(|a, b| {
            let ka = a.author.display_name.as_deref().unwrap_or(&a.author.handle);
            let kb = b.author.display_name.as_deref().unwrap_or(&b.author.handle);
            ka.to_lowercase().cmp(&kb.to_lowercase())
        });
    }

    let total = groups.len();
    let offset = query.offset.unwrap_or(0).max(0) as usize;
    let limit = query.limit.unwrap_or(30).clamp(1, 100) as usize;
    let groups: Vec<StoryGroup> = groups.into_iter().skip(offset).take(limit).collect();
    Ok(Json(ExplorerResponse { groups, total }))
}

async fn mine_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<MineResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let dids = own_dids(&state.db, user_id).await;
    if dids.is_empty() {
        return Ok(Json(MineResponse { items: vec![] }));
    }
    let mut items = fetch_all_stories(&state.db, &dids).await?;
    for item in &mut items {
        item.state = Some(story_state(item).into());
    }
    let styles = status_styles(&state.db, &dids).await;
    items.extend(fetch_active_statuses(&state.db, &dids, &styles).await?);
    order_items(&mut items);
    Ok(Json(MineResponse { items }))
}

#[derive(Debug, Deserialize)]
pub struct SeenRequest {
    pub uri: String,
}

async fn seen_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SeenRequest>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    if body.uri.is_empty() {
        return Err(AppError::BadRequest("uri required".into()));
    }
    sqlx::query(
        "INSERT INTO appview_story_seen (viewer_did, uri) VALUES ($1, $2)
         ON CONFLICT (viewer_did, uri) DO NOTHING",
    )
    .bind(user_id.to_string())
    .bind(&body.uri)
    .execute(&state.db)
    .await?;
    Ok(Json(serde_json::json!({"ok": true})))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: &str, did: &str, uri: &str, created: &str, text: Option<&str>) -> StoryItem {
        StoryItem {
            kind: kind.into(),
            uri: uri.into(),
            author_did: did.into(),
            created_at: created.into(),
            expires_at: Some("2099-01-01T00:00:00+00:00".into()),
            active_from: None,
            pinned: false,
            text: text.map(|t| t.into()),
            media: None,
            music_url: None,
            style: None,
            can_react: true,
            can_reply: true,
            like_count: 0,
            repost_count: 0,
            reply_count: 0,
            state: Some("active".into()),
        }
    }

    #[test]
    fn groups_order_and_dedupe() {
        let items = vec![
            item("story", "did:plc:a", "at://did:plc:a/com.bytescape.story/1", "2026-11-01T10:00:00+00:00", Some("flyer")),
            item("story", "did:plc:a", "at://did:plc:a/com.bytescape.story/2", "2026-11-02T10:00:00+00:00", None),
            // Caption mirror of story 1 — must be suppressed.
            item("status", "did:plc:a", "at://did:plc:a/app.bsky.actor.status/self", "2026-11-01T10:05:00+00:00", Some("flyer")),
            item("story", "did:plc:b", "at://did:plc:b/com.bytescape.story/9", "2026-11-03T10:00:00+00:00", None),
        ];
        let authors = HashMap::new();
        let seen = std::collections::HashSet::new();
        let groups = assemble_groups(items, &authors, &seen);
        assert_eq!(groups.len(), 2);
        // did:plc:b has the most recent item overall.
        assert_eq!(groups[0].author.did, "did:plc:b");
        let a = &groups[1];
        assert_eq!(a.items.len(), 2, "mirror status suppressed");
        assert_eq!(a.items[0].uri, "at://did:plc:a/com.bytescape.story/2");
    }

    #[test]
    fn pinned_items_lead_the_group() {
        let mut p = item("story", "did:plc:a", "at://did:plc:a/com.bytescape.story/p", "2026-11-01T00:00:00+00:00", None);
        p.pinned = true;
        let items = vec![
            item("story", "did:plc:a", "at://did:plc:a/com.bytescape.story/n", "2026-11-02T00:00:00+00:00", None),
            p,
        ];
        let groups = assemble_groups(items, &HashMap::new(), &std::collections::HashSet::new());
        assert_eq!(groups[0].items[0].uri, "at://did:plc:a/com.bytescape.story/p");
    }

    #[test]
    fn state_classification() {
        let mut i = item("story", "d", "u", "2026-11-01T00:00:00+00:00", None);
        assert_eq!(story_state(&i), "active");
        i.expires_at = None;
        assert_eq!(story_state(&i), "never");
        i.active_from = Some("2099-01-01T00:00:00+00:00".into());
        assert_eq!(story_state(&i), "scheduled");
    }
}
