//! API — Fediverse groups (Lemmy/PieFed communities over ActivityPub).
//!
//! GET    /api/groups                 — directory + search (`q`, `instance`, `kind`)
//! GET    /api/groups/{actor_id}      — one group (URL-encoded actor id)
//! GET    /api/groups/{actor_id}/posts — posts of one group (feed shape)
//! POST   /api/groups/{actor_id}/follow — follow a group (local + federated AP Follow)
//! DELETE /api/groups/{actor_id}/follow — unfollow (local + federated Undo Follow)
//! GET    /api/groups/subscriptions   — the caller's followed groups
//! GET    /api/groups/suggested       — interest-based community suggestions (cached)
//! POST   /api/groups/vote            — up/down vote on a group post (federated AP Like/Dislike)
//!
//! Group identity is the canonical AP actor id (`https://instance/c/name`) so
//! a later AT "spaces" layer can coexist (design D1 in
//! openspec/changes/groups-activitypub/design.md). All vote/follow writes are
//! real federated ActivityPub activities via `ap::bridge` — never local-only
//! state presented as federated (design D2).

use axum::{
    extract::{Query, State},
    http::HeaderMap,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::api::feed::optional_viewer;
use crate::error::AppError;
use crate::{auth, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/groups", get(list_groups))
        .route("/api/groups/subscriptions", get(my_group_subscriptions))
        .route("/api/groups/suggested", get(suggested_groups))
        .route("/api/groups/vote", post(vote_post))
        // The group actor id is a full URL (`https://instance/c/name`), so it
        // travels as an `actor_id` query param rather than a path wildcard —
        // a `{*actor_id}` catch-all would swallow the `/posts` and `/follow`
        // sub-routes (axum route-conflict).
        .route("/api/groups/detail", get(get_group))
        .route("/api/groups/posts", get(group_posts))
        .route("/api/groups/follow", post(follow_group).delete(unfollow_group))
}

fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, AppError> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;
    let claims = auth::validate_token(auth, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

/// The group actor id (a full `https://instance/c/name` URL) travels as a
/// query param on the detail/posts/follow endpoints — a path wildcard would
/// collide with the sub-routes (see [`routes`]).
#[derive(Deserialize)]
struct ActorIdQuery {
    actor_id: String,
}

// ─── Views ─────────────────────────────────────────────────────────────────

#[derive(Serialize, sqlx::FromRow)]
pub struct GroupView {
    pub actor_id: String,
    pub name: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub instance: String,
    pub kind: String,
    pub nsfw: bool,
    /// Posts indexed under this group (cheap correlated count, capped).
    pub post_count: i64,
    /// Whether the caller follows this group (subscriptions row) — `false`
    /// for anonymous callers.
    pub following: bool,
}

#[derive(Serialize, Clone)]
struct GroupPostCounts {
    upvotes: i32,
    downvotes: i32,
    comments: i32,
    /// `upvotes / max(1, upvotes + downvotes)`, rounded to 2 decimals.
    /// `None` when no votes exist at all — the UI renders `—`, never `0.00`
    /// (which would imply data) (design D3).
    ratio: Option<f64>,
    /// The caller's own standing vote on this post (`"up"`, `"down"`, `None`)
    /// — read back from `ap_activities`, never faked (design D2).
    my_vote: Option<String>,
}

// ─── Group directory + search ──────────────────────────────────────────────

#[derive(Deserialize)]
struct ListGroupsQuery {
    q: Option<String>,
    instance: Option<String>,
    kind: Option<String>,
    limit: Option<i64>,
}

async fn list_groups(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<ListGroupsQuery>,
) -> Result<Json<Vec<GroupView>>, AppError> {
    let viewer = optional_viewer(&headers, &state.config.jwt_secret)?;
    let limit = query.limit.unwrap_or(30).clamp(1, 100);
    let rows = search_groups(
        &state.db,
        query.q.as_deref().unwrap_or(""),
        query.instance.as_deref(),
        query.kind.as_deref(),
        limit,
    )
    .await?;
    Ok(Json(with_following(&state.db, rows, viewer).await))
}

/// Search `ap_groups` by name/title (`ILIKE '%q%'`), optionally scoped by
/// instance and kind. Pure function of its arguments — deterministic and
/// unit-testable via the SQL shaping tests below.
async fn search_groups(
    db: &PgPool,
    q: &str,
    instance: Option<&str>,
    kind: Option<&str>,
    limit: i64,
) -> Result<Vec<GroupView>, AppError> {
    let pattern = format!("%{}%", q.replace('%', "\\%").replace('_', "\\_"));
    let rows: Vec<GroupView> = sqlx::query_as(
        r#"SELECT g.actor_id, g.name, g.title, g.description, g.instance, g.kind, g.nsfw,
                  (SELECT COUNT(*) FROM appview_posts p WHERE p.group_actor_id = g.actor_id) AS post_count,
                  FALSE AS following
           FROM ap_groups g
           WHERE ($1 = '' OR g.name ILIKE $2 OR g.title ILIKE $2)
             AND ($3::text IS NULL OR g.instance = $3)
             AND ($4::text IS NULL OR g.kind = $4)
           ORDER BY post_count DESC, g.name
           LIMIT $5"#,
    )
    .bind(q)
    .bind(&pattern)
    .bind(instance)
    .bind(kind)
    .bind(limit)
    .fetch_all(db)
    .await
    .map_err(AppError::Database)?;
    Ok(rows)
}

/// Stamp `following` on a batch of groups for the viewer (one query).
async fn with_following(db: &PgPool, mut rows: Vec<GroupView>, viewer: Option<Uuid>) -> Vec<GroupView> {
    let Some(user_id) = viewer else { return rows };
    let ids: Vec<String> = rows.iter().map(|g| g.actor_id.clone()).collect();
    if ids.is_empty() {
        return rows;
    }
    let following: std::collections::HashSet<String> = sqlx::query_as::<_, (String,)>(
        "SELECT source_id FROM subscriptions \
         WHERE user_id = $1 AND source = 'ap_group' AND category = 'groups' AND enabled = true \
           AND source_id = ANY($2::text[])",
    )
    .bind(user_id)
    .bind(&ids)
    .fetch_all(db)
    .await
    .unwrap_or_default()
    .into_iter()
    .map(|(id,)| id)
    .collect();
    for row in &mut rows {
        row.following = following.contains(&row.actor_id);
    }
    rows
}

/// One group by its URL-encoded actor id.
async fn get_group(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ActorIdQuery>,
) -> Result<Json<GroupView>, AppError> {
    let viewer = optional_viewer(&headers, &state.config.jwt_secret)?;
    let actor_id = q.actor_id;
    let rows = sqlx::query_as::<_, GroupView>(
        r#"SELECT g.actor_id, g.name, g.title, g.description, g.instance, g.kind, g.nsfw,
                  (SELECT COUNT(*) FROM appview_posts p WHERE p.group_actor_id = g.actor_id) AS post_count,
                  FALSE AS following
           FROM ap_groups g WHERE g.actor_id = $1"#,
    )
    .bind(&actor_id)
    .fetch_optional(&state.db)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| AppError::NotFound("Group not found".into()))?;
    let mut rows = with_following(&state.db, vec![rows], viewer).await;
    Ok(Json(rows.remove(0)))
}

// ─── Group feed ────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct GroupPostView {
    #[serde(flatten)]
    post: crate::api::feed::FeedPost,
    group: GroupHeader,
    counts: GroupPostCounts,
}

#[derive(Serialize, Clone)]
struct GroupHeader {
    actor_id: String,
    name: String,
    title: Option<String>,
    instance: String,
    kind: String,
    nsfw: bool,
    following: bool,
}

#[derive(Deserialize)]
struct GroupPostsQuery {
    actor_id: String,
    limit: Option<i64>,
}

async fn group_posts(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<GroupPostsQuery>,
) -> Result<Json<crate::api::feed::FeedResponse>, AppError> {
    let viewer = optional_viewer(&headers, &state.config.jwt_secret)?;
    let actor_id = query.actor_id;
    let limit = query.limit.unwrap_or(30).clamp(1, 100);
    // Full FeedPost rows (body, media, embeds, group header, vote counts) via
    // the same normalization path as the groups feed source — the community
    // page renders real GroupPostCards, not a minimal stub projection.
    let mut posts = crate::api::feed::sources::fetch_appview_group(
        &state.db,
        &actor_id,
        limit,
        crate::api::feed::sort::SortMode::New,
    )
    .await;
    // NSFW policy: the community page serves full labeled appview rows, so
    // honor the viewer's three-state pref exactly like the combined feed
    // (exclude drops / blur marks for the blur layer / show unmarks).
    let nsfw_pref = crate::api::feed::fetch_nsfw_pref(&state.db, &headers, &state.config.jwt_secret).await;
    crate::api::feed::filter::apply_nsfw_policy_indexed(&state.db, &mut posts, nsfw_pref).await;
    // Reaction enrichment folds reaction counts + upvotes/downvotes into
    // 👍/👎 chips for EVERY viewer — without it the community-page badges
    // rendered no numbers. It runs unconditionally (not only for `Some(uid)`):
    // logged-out visitors get the same default 👍/👎 ratio and explicit-picks-
    // only ❤️ as logged-in ones (owner rules 1-2); `stamp_my_votes` /
    // `user_reaction` remain viewer-only inside.
    // Issue #25: reconcile source counts and patch them in FIRST — the fold
    // below must see source-true numbers on this response, not the ones the
    // old fire-and-forget refresh (which landed after the render) would have
    // corrected on the NEXT load, mid-view.
    crate::api::feed::refresh_counts_for_render(&state.db, &mut posts).await;
    crate::api::feed::enrich_with_reactions(&state.db, &mut posts, viewer).await;
    Ok(Json(crate::api::feed::FeedResponse {
        cursor: None,
        has_more: posts.len() as i64 >= limit,
        items: posts,
        phase: None,
        platform_counts: None,
    }))
}

/// Standing federated vote (Like → "up", Dislike → "down") per object URI
/// for one actor — the viewer's un-undone Like/Dislike activities. Shared by
/// `stamp_my_votes` (group cards) and comment hydration (`my_vote`).
pub(crate) async fn standing_votes_by_uri(
    db: &PgPool,
    user_id: Uuid,
    uris: &[String],
) -> std::collections::HashMap<String, String> {
    let actor_id: String = match sqlx::query_as::<_, (Option<String>,)>(
        "SELECT ap_actor_id FROM users WHERE id = $1",
    )
    .bind(user_id)
    .fetch_optional(db)
    .await
    {
        Ok(Some((Some(a),))) => a,
        _ => return Default::default(),
    };
    if uris.is_empty() {
        return Default::default();
    }
    let Ok(votes) = sqlx::query_as::<_, (String, String)>(
        "SELECT DISTINCT ON (object_id) object_id, activity_type FROM ap_activities \
         WHERE actor_id = $1 AND activity_type IN ('Like','Dislike') AND undone_at IS NULL \
           AND object_id = ANY($2::text[]) \
         ORDER BY object_id, created_at DESC, id DESC",
    )
    .bind(&actor_id)
    .bind(uris)
    .fetch_all(db)
    .await
    else {
        return Default::default();
    };
    votes.into_iter().collect()
}

/// Stamp the viewer's standing federated vote (Like → "up", Dislike → "down")
/// on each post, so the group card lights the right vote button (D2).
pub(crate) async fn stamp_my_votes(
    db: &PgPool,
    user_id: Uuid,
    posts: &mut [crate::api::feed::FeedPost],
) {
    let uris: Vec<String> = posts.iter().map(|p| p.id.clone()).collect();
    if uris.is_empty() {
        return;
    }
    let map = standing_votes_by_uri(db, user_id, &uris).await;
    for p in posts.iter_mut() {
        if let Some(t) = map.get(&p.id) {
            p.my_vote = Some(if t == "Like" { "up" } else { "down" }.to_string());
        }
    }
}

/// Raw `(uri, upvotes, downvotes, comment_count)` rows for one group, newest
/// first. Split out so the shaping logic (`build_group_posts`) is unit-
/// testable without a DB.
async fn fetch_group_posts(
    db: &PgPool,
    actor_id: &str,
    limit: i64,
) -> Result<Vec<(String, i32, i32, i32)>, AppError> {
    let rows = sqlx::query_as::<_, (String, i32, i32, i32)>(
        "SELECT uri, upvote_count, downvote_count, comment_count \
         FROM appview_posts \
         WHERE group_actor_id = $1 AND reply_parent IS NULL \
         ORDER BY created_at DESC NULLS LAST LIMIT $2",
    )
    .bind(actor_id)
    .bind(limit)
    .fetch_all(db)
    .await
    .map_err(AppError::Database)?;
    Ok(rows)
}

async fn group_header(db: &PgPool, actor_id: &str) -> Result<GroupHeader, AppError> {
    let row = sqlx::query_as::<_, (String, String, Option<String>, String, String, bool)>(
        "SELECT actor_id, name, title, instance, kind, nsfw FROM ap_groups WHERE actor_id = $1",
    )
    .bind(actor_id)
    .fetch_optional(db)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| AppError::NotFound("Group not found".into()))?;
    let (actor_id, name, title, instance, kind, nsfw) = row;
    Ok(GroupHeader {
        actor_id,
        name,
        title,
        instance,
        kind,
        nsfw,
        following: false,
    })
}

/// `(upvotes, downvotes, comments, my_vote)` per post uri for one group.
/// `my_vote` is read back from `ap_activities` — the standing Like/Dislike by
/// the viewer's actor (design D2: never fake a vote).
async fn vote_counts_for(
    db: &PgPool,
    actor_id: &str,
    viewer: Option<Uuid>,
    limit: i64,
) -> Result<std::collections::HashMap<String, GroupPostCounts>, AppError> {
    // Bounded to the same recency window as `fetch_group_posts` so a huge
    // community never scans its entire history here (the counts map only needs
    // to cover the posts actually returned).
    let rows = sqlx::query_as::<_, (String, i32, i32, i32)>(
        "SELECT uri, upvote_count, downvote_count, comment_count \
         FROM appview_posts WHERE group_actor_id = $1 AND reply_parent IS NULL \
         ORDER BY created_at DESC NULLS LAST LIMIT $2",
    )
    .bind(actor_id)
    .bind(limit)
    .fetch_all(db)
    .await
    .map_err(AppError::Database)?;
    let mut map = std::collections::HashMap::new();
    for (uri, up, down, comments) in rows {
        map.insert(
            uri,
            GroupPostCounts {
                upvotes: up,
                downvotes: down,
                comments,
                ratio: ratio(up, down),
                my_vote: None,
            },
        );
    }
    if let Some(user_id) = viewer {
        // One query for the viewer's standing votes across the group's posts.
        let actor: Option<(Option<String>,)> =
            sqlx::query_as("SELECT ap_actor_id FROM users WHERE id = $1")
                .bind(user_id)
                .fetch_optional(db)
                .await
                .map_err(AppError::Database)?;
        if let Some((Some(actor_id),)) = actor {
            let votes = sqlx::query_as::<_, (String, String)>(
                "SELECT DISTINCT ON (object_id) object_id, activity_type \
                 FROM ap_activities \
                 WHERE actor_id = $1 AND activity_type IN ('Like', 'Dislike') \
                   AND undone_at IS NULL AND object_id = ANY($2::text[]) \
                 ORDER BY object_id, created_at DESC, id DESC",
            )
            .bind(&actor_id)
            .bind(map.keys().cloned().collect::<Vec<_>>())
            .fetch_all(db)
            .await
            .map_err(AppError::Database)?;
            for (uri, activity_type) in votes {
                if let Some(entry) = map.get_mut(&uri) {
                    entry.my_vote = Some(match activity_type.as_str() {
                        "Like" => "up".to_string(),
                        "Dislike" => "down".to_string(),
                        _ => continue,
                    });
                }
            }
        }
    }
    Ok(map)
}

/// Shape group posts: attach the group header and the per-post vote counts.
/// Pure — the only inputs are the fetched rows, the header, and the counts
/// map, so it is directly unit-testable.
fn build_group_posts(
    rows: Vec<(String, i32, i32, i32)>,
    group: GroupHeader,
    counts: std::collections::HashMap<String, GroupPostCounts>,
) -> Vec<GroupPostView> {
    rows.into_iter()
        .filter_map(|(uri, up, down, comments)| {
            let counts = counts.get(&uri).cloned().unwrap_or(GroupPostCounts {
                upvotes: up,
                downvotes: down,
                comments,
                ratio: ratio(up, down),
                my_vote: None,
            });
            // The post body itself is rendered by the shared PostCard path on
            // the client; here we only need the identity + counts. A minimal
            // FeedPost-shaped stub keeps the response type stable for the
            // frontend (`GroupPostView.post` carries id/url/counts).
            let post = crate::api::feed::FeedPost {
                id: uri.clone(),
                source: "group".to_string(),
                author: crate::api::feed::AuthorInfo {
                    handle: String::new(),
                    display_name: None,
                    avatar: None,
                },
                content: String::new(),
                content_type: "short".to_string(),
                media: vec![],
                embeds: vec![],
                likes_count: up.max(0) as u32,
                shares_count: 0,
                replies_count: comments.max(0) as u32,
                created_at: String::new(),
                url: Some(uri),
                thread_id: None,
                start_time: None,
                end_time: None,
                location: None,
                display_name: None,
                action_text: None,
                group_name: Some(group.name.clone()),
                group: None,
                upvotes: None,
                downvotes: None,
                my_vote: None,
                reaction_counts: None,
                user_reaction: None,
                cid: None,
                author_url: None,
                reposted_by: None,
                boosted_by: None,
                quoted_post_uri: None,
                is_reshare: Some(false),
                original_post: None,
                is_own: None,
                is_following: None,
                follow_pending: None,
                cross_posts: vec![],
                matched_sources: vec![],
                labels: vec![],
                nsfw: false,
                author_external_id: None,
            };
            Some(GroupPostView {
                post,
                group: group.clone(),
                counts,
            })
        })
        .collect()
}

/// Upvote ratio: `upvotes / max(1, upvotes + downvotes)`, rounded to 2
/// decimals. `None` when there are no votes at all (design D3 — `0.00` would
/// imply data where there is none).
pub fn ratio(upvotes: i32, downvotes: i32) -> Option<f64> {
    let total = (upvotes.max(0) + downvotes.max(0)) as f64;
    if total == 0.0 {
        return None;
    }
    let r = upvotes.max(0) as f64 / total;
    Some((r * 100.0).round() / 100.0)
}

// ─── Subscriptions (follow/unfollow) ───────────────────────────────────────

#[derive(Deserialize)]
struct FollowReq {
    /// The group's canonical AP actor id.
    actor_id: String,
    /// Group name/title hint for the subscription label (optional; falls back
    /// to the registry name).
    label: Option<String>,
}

#[derive(Serialize)]
struct FollowResp {
    following: bool,
    /// `true` when a federated AP `Follow` was queued to the community inbox;
    /// `false` when the follow is local-only (no AP actor on the account yet)
    /// — the UI shows an honest tooltip for this case (design D2).
    federated: bool,
    actor_id: String,
}

async fn follow_group(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<FollowReq>,
) -> Result<Json<FollowResp>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let actor_id = body.actor_id;
    let group = group_header(&state.db, &actor_id).await?;
    let label = body
        .label
        .or_else(|| group.title.clone())
        .unwrap_or_else(|| group.name.clone());
    // Local subscription row first: the Subscriptions feed works immediately,
    // even before a remote Accept lands (design D4).
    crate::db::subscriptions::SubscriptionRow::create(
        &state.db,
        user_id,
        "ap_group",
        &actor_id,
        &label,
        "👥",
        "groups",
    )
    .await
    .map_err(AppError::Database)?;
    // Federated Follow to the community inbox — queued via the existing
    // signed-POST pipeline (design D2). Best-effort: a failure here never
    // blocks the local subscription.
    let federated = match crate::ap::bridge::ui_follow(
        &state.db,
        &state.config.jwt_secret,
        user_id,
        &actor_id,
    )
    .await
    {
        Ok(_) => true,
        Err(e) => {
            tracing::warn!("[groups] federated follow of {actor_id} failed (local sub kept): {e}");
            false
        }
    };
    Ok(Json(FollowResp {
        following: true,
        federated,
        actor_id,
    }))
}

async fn unfollow_group(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ActorIdQuery>,
) -> Result<Json<FollowResp>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let actor_id = q.actor_id;
    let row = crate::db::subscriptions::SubscriptionRow::find_by_user(&state.db, user_id)
        .await
        .map_err(AppError::Database)?
        .into_iter()
        .find(|r| r.source == "ap_group" && r.source_id == actor_id);
    if let Some(row) = row {
        crate::db::subscriptions::SubscriptionRow::delete(&state.db, row.id, user_id)
            .await
            .map_err(AppError::Database)?;
    }
    // Federated Undo Follow (best-effort — a local-only follow has nothing
    // to undo and `ui_unfollow` no-ops).
    let federated = crate::ap::bridge::ui_unfollow(&state.db, user_id, &actor_id)
        .await
        .unwrap_or(false);
    Ok(Json(FollowResp {
        following: false,
        federated,
        actor_id,
    }))
}

#[derive(Serialize)]
struct SubscriptionGroupView {
    actor_id: String,
    name: String,
    title: Option<String>,
    instance: String,
    kind: String,
    label: String,
}

async fn my_group_subscriptions(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<SubscriptionGroupView>>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let subs = crate::db::subscriptions::SubscriptionRow::find_by_user_and_category(
        &state.db,
        user_id,
        "groups",
    )
    .await
    .map_err(AppError::Database)?;
    let actor_ids: Vec<String> = subs
        .iter()
        .filter(|s| s.source == "ap_group" && s.enabled)
        .map(|s| s.source_id.clone())
        .collect();
    if actor_ids.is_empty() {
        return Ok(Json(vec![]));
    }
    let groups = sqlx::query_as::<_, (String, String, Option<String>, String, String)>(
        "SELECT actor_id, name, title, instance, kind FROM ap_groups WHERE actor_id = ANY($1::text[])",
    )
    .bind(&actor_ids)
    .fetch_all(&state.db)
    .await
    .map_err(AppError::Database)?;
    let label_for = |actor_id: &str| -> String {
        subs.iter()
            .find(|s| s.source_id == actor_id)
            .map(|s| s.label.clone())
            .unwrap_or_default()
    };
    Ok(Json(
        groups
            .into_iter()
            .map(|(actor_id, name, title, instance, kind)| SubscriptionGroupView {
                label: label_for(&actor_id),
                actor_id,
                name,
                title,
                instance,
                kind,
            })
            .collect(),
    ))
}

// ─── Interest-based community suggestions ─────────────────────────────────
//
// GET /api/groups/suggested — communities from the known Lemmy/PieFed hosts
// of the `ap_sources` registry matching the viewer's interest terms. The
// panel AUTO-POPULATES RECOMMENDATIONS ONLY: subscription is always an
// explicit one-click follow, never a silent auto-follow. Remote hits are
// cached per term (`group_suggestion_cache`, 6h TTL); per-user filtering
// (already-followed exclusion, response cap) happens at request time.

/// Community search terms derived from the viewer's interests (stored order,
/// most relevant first).
const SUGGESTION_TERMS_MAX: usize = 8;
/// Registry hosts queried per request (deterministic, healthy first).
const SUGGESTION_HOSTS_MAX: i64 = 8;
/// How many hosts are queried at once; one host's own requests stay
/// sequential (per-host politeness).
const SUGGESTION_FANOUT: usize = 4;
/// Communities resolved per search call on one host.
const SUGGESTION_PER_HOST_LIMIT: usize = 20;
/// A term's remote hits are served from cache for this long.
const SUGGESTION_CACHE_TTL_HOURS: i64 = 6;
/// Response cap for one suggestion list.
const SUGGESTION_CAP: usize = 24;

/// One suggested community — the fields the "Suggested for you" panel needs
/// for a one-click follow + ranking display. Persisted verbatim (JSON) as
/// one term's remote hit list in `group_suggestion_cache.payload`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SuggestedGroupView {
    pub actor_id: String,
    pub name: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub instance: String,
    /// The community software that answered the search: `'lemmy'` | `'piefed'`.
    pub kind: String,
    pub nsfw: bool,
    pub subscribers: i64,
    /// Monthly active users on the community's home instance.
    pub active_month: i64,
    /// The interest term this hit matched (its cache row's key). Travels as
    /// `match` on the wire — the panel labels the matched term with it.
    #[serde(rename = "match")]
    pub matched_term: String,
}

/// Interest strings → community search terms: strip a leading `#`, lowercase,
/// skip empties, dedupe (first occurrence wins), cap at
/// [`SUGGESTION_TERMS_MAX`] preserving the stored order. Pure — unit-tested.
fn derive_search_terms(interests: &[String]) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    for raw in interests {
        let term = raw.trim().trim_start_matches('#').trim().to_lowercase();
        if term.is_empty() || terms.contains(&term) {
            continue;
        }
        terms.push(term);
        if terms.len() >= SUGGESTION_TERMS_MAX {
            break;
        }
    }
    terms
}

/// Relevance tier of one hit against the term it matched (lower is better):
/// name-equals-term > name-starts-with/contains > title-contains >
/// description-contains > no textual match (only reachable for a hit whose
/// term normalization drifted — a stable worst tier, never an error). Pure —
/// unit-tested with [`cmp_suggestions`].
fn rank_tier(g: &SuggestedGroupView) -> u8 {
    let term = g.matched_term.to_lowercase();
    let name = g.name.to_lowercase();
    if name == term {
        return 0;
    }
    if name.starts_with(&term) || name.contains(&term) {
        return 1;
    }
    if g
        .title
        .as_deref()
        .is_some_and(|t| t.to_lowercase().contains(&term))
    {
        return 2;
    }
    if g
        .description
        .as_deref()
        .is_some_and(|t| t.to_lowercase().contains(&term))
    {
        return 3;
    }
    4
}

/// Total order over suggestions: relevance tier, then subscribers desc, then
/// monthly actives desc, then actor id (deterministic ties). Pure —
/// unit-tested.
fn cmp_suggestions(a: &SuggestedGroupView, b: &SuggestedGroupView) -> std::cmp::Ordering {
    rank_tier(a)
        .cmp(&rank_tier(b))
        .then_with(|| b.subscribers.cmp(&a.subscribers))
        .then_with(|| b.active_month.cmp(&a.active_month))
        .then_with(|| a.actor_id.cmp(&b.actor_id))
}

/// Merge hits across instances/terms by `actor_id`, keeping the
/// highest-ranked occurrence (first seen on exact ties), returned in rank
/// order. The same remote community surfaces from several instance searches
/// and several interest terms — one entry survives. Pure — unit-tested.
fn dedupe_by_actor(hits: Vec<SuggestedGroupView>) -> Vec<SuggestedGroupView> {
    let mut best: std::collections::HashMap<String, SuggestedGroupView> =
        std::collections::HashMap::new();
    for hit in hits {
        match best.get(&hit.actor_id) {
            Some(kept) if cmp_suggestions(&hit, kept) != std::cmp::Ordering::Less => {}
            _ => {
                best.insert(hit.actor_id.clone(), hit);
            }
        }
    }
    let mut out: Vec<SuggestedGroupView> = best.into_values().collect();
    out.sort_by(cmp_suggestions);
    out
}

/// One `community_view` entry (`{community, counts, subscribed}` — the same
/// shape on Lemmy `/api/v3/search` and PieFed `/api/alpha/search`) → a
/// normalized hit. Returns `None` for entries without identity fields. Pure —
/// unit-tested.
fn community_view_to_suggestion(
    view: &serde_json::Value,
    term: &str,
    kind: &str,
) -> Option<SuggestedGroupView> {
    let community = view.get("community")?;
    let actor_id = community.get("actor_id").and_then(|v| v.as_str())?;
    let name = community.get("name").and_then(|v| v.as_str())?;
    if actor_id.is_empty() || name.is_empty() {
        return None;
    }
    // Instance is the host of the community actor id.
    let instance = actor_id.split("://").nth(1)?.split('/').next()?.to_ascii_lowercase();
    let counts = view.get("counts");
    let num = |key: &str| -> i64 {
        counts
            .and_then(|c| c.get(key))
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0)
    };
    Some(SuggestedGroupView {
        actor_id: actor_id.to_string(),
        name: name.to_string(),
        title: community
            .get("title")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
        description: community
            .get("description")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
        instance,
        kind: kind.to_string(),
        nsfw: community
            .get("nsfw")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        subscribers: num("subscribers"),
        active_month: num("users_active_month"),
        matched_term: term.to_string(),
    })
}

/// The `communities: [community_view, …]` list of one search response.
fn parse_community_hits(
    v: &serde_json::Value,
    term: &str,
    kind: &str,
) -> Vec<SuggestedGroupView> {
    v.get("communities")
        .and_then(serde_json::Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|e| community_view_to_suggestion(e, term, kind))
                .collect()
        })
        .unwrap_or_default()
}

/// Search one registry host's community API for one term. Lemmy serves
/// `/api/v3/search`, PieFed `/api/alpha/search` (same `community_view`
/// shape). SSRF-guarded like every outbound fetch
/// (`ap::remote::{guard_url, guarded_client_with}`) with a short timeout so
/// one slow host cannot stall the panel.
async fn search_host_communities(
    host: &str,
    kind: &str,
    term: &str,
) -> Result<Vec<SuggestedGroupView>, String> {
    let (base, sort) = if kind == "piefed" {
        (format!("https://{host}/api/alpha/search"), "TopSubscribers")
    } else {
        (format!("https://{host}/api/v3/search"), "TopAll")
    };
    crate::ap::remote::guard_url(&base)?;
    let client = crate::ap::remote::guarded_client_with(
        std::time::Duration::from_secs(8),
        "bytescape-ap/0.1",
        false,
        3,
    )?;
    let limit = SUGGESTION_PER_HOST_LIMIT.to_string();
    let resp = client
        .get(&base)
        .header(reqwest::header::ACCEPT, "application/json")
        .query(&[
            ("q", term),
            ("type_", "Communities"),
            ("limit", limit.as_str()),
            ("sort", sort),
        ])
        .send()
        .await
        .map_err(|e| format!("search {base}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("search {base}: HTTP {}", resp.status()));
    }
    let v: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("search {base}: {e}"))?;
    Ok(parse_community_hits(&v, term, kind))
}

/// The bounded instance set for one request: the first
/// [`SUGGESTION_HOSTS_MAX`] healthy Lemmy/PieFed hosts of the `ap_sources`
/// registry — proven hosts first, then curated priority, then host name
/// (deterministic).
async fn suggestion_hosts(db: &PgPool) -> Vec<(String, String)> {
    sqlx::query_as::<_, (String, String)>(
        "SELECT host, kind FROM ap_sources \
         WHERE kind IN ('lemmy','piefed') AND enabled = TRUE \
         ORDER BY (last_ok_at IS NOT NULL) DESC, priority DESC, host ASC \
         LIMIT $1",
    )
    .bind(SUGGESTION_HOSTS_MAX)
    .fetch_all(db)
    .await
    .unwrap_or_default()
}

/// Remote fan-out for the missing terms: hosts run [`SUGGESTION_FANOUT`]
/// wide, and one host answers the terms SEQUENTIALLY (a single in-flight
/// request per host — per-host politeness). A failing host is skipped
/// silently (debug log): its hits are simply absent from the term's list.
async fn fetch_remote_hits(
    hosts: &[(String, String)],
    terms: &[String],
) -> std::collections::HashMap<String, Vec<SuggestedGroupView>> {
    let mut out: std::collections::HashMap<String, Vec<SuggestedGroupView>> =
        std::collections::HashMap::new();
    for chunk in hosts.chunks(SUGGESTION_FANOUT) {
        let mut set = tokio::task::JoinSet::new();
        for (host, kind) in chunk {
            let (host, kind, terms) = (host.clone(), kind.clone(), terms.to_vec());
            set.spawn(async move {
                let mut hits: Vec<(String, Vec<SuggestedGroupView>)> = Vec::new();
                for term in &terms {
                    match search_host_communities(&host, &kind, term).await {
                        Ok(mut h) => {
                            h.truncate(SUGGESTION_PER_HOST_LIMIT);
                            hits.push((term.clone(), h));
                        }
                        Err(e) => {
                            tracing::debug!(
                                "[groups] suggestion search skipped {host}/{kind} term {term}: {e}"
                            );
                        }
                    }
                }
                hits
            });
        }
        while let Some(res) = set.join_next().await {
            for (term, h) in res.unwrap_or_default() {
                out.entry(term).or_default().extend(h);
            }
        }
    }
    out
}

/// Fresh cached hits for one term ([`SUGGESTION_CACHE_TTL_HOURS`] TTL). The
/// request path skips the remote fan-out entirely when this returns `Some` —
/// a stored-now row is used without refetch.
async fn cache_get(db: &PgPool, term: &str) -> Option<Vec<SuggestedGroupView>> {
    let (payload,) = sqlx::query_as::<_, (serde_json::Value,)>(
        "SELECT payload FROM group_suggestion_cache \
         WHERE term = $1 AND computed_at > now() - make_interval(hours => $2::int)",
    )
    .bind(term)
    .bind(SUGGESTION_CACHE_TTL_HOURS as i32)
    .fetch_optional(db)
    .await
    .ok()??;
    serde_json::from_value(payload).ok()
}

/// Store one term's normalized remote hit list (upsert refreshes the TTL).
/// Remote hits only — per-user filtering is request-time, so one cached term
/// serves every viewer.
async fn cache_put(db: &PgPool, term: &str, hits: &[SuggestedGroupView]) -> Result<(), AppError> {
    let payload = serde_json::to_value(hits)
        .map_err(|e| AppError::Internal(format!("suggestion cache encode: {e}")))?;
    sqlx::query(
        "INSERT INTO group_suggestion_cache (term, payload, computed_at) \
         VALUES ($1, $2, now()) \
         ON CONFLICT (term) DO UPDATE SET payload = EXCLUDED.payload, computed_at = now()",
    )
    .bind(term)
    .bind(payload)
    .execute(db)
    .await?;
    Ok(())
}

/// Actor ids the viewer already follows — the same `ap_group` subscription
/// rows `with_following` / `my_group_subscriptions` read.
async fn followed_group_ids(
    db: &PgPool,
    user_id: Uuid,
) -> Result<std::collections::HashSet<String>, AppError> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT source_id FROM subscriptions \
         WHERE user_id = $1 AND source = 'ap_group' AND category = 'groups' AND enabled = true",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|(id,)| id).collect())
}

/// Register suggested communities in `ap_groups` (add-only — `DO NOTHING` on
/// conflict, an ingested row keeps its richer data) so the one-click follow
/// endpoint's group header resolves for a community the panel just
/// discovered. Best-effort: a registry write never breaks the response.
async fn register_suggested(db: &PgPool, hits: &[SuggestedGroupView]) {
    for g in hits {
        let res = sqlx::query(
            "INSERT INTO ap_groups (actor_id, name, title, description, instance, kind, nsfw) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (actor_id) DO NOTHING",
        )
        .bind(&g.actor_id)
        .bind(&g.name)
        .bind(&g.title)
        .bind(&g.description)
        .bind(&g.instance)
        .bind(&g.kind)
        .bind(g.nsfw)
        .execute(db)
        .await;
        if let Err(e) = res {
            tracing::warn!("[groups] suggestion registry write failed for {}: {e}", g.actor_id);
        }
    }
}

/// GET /api/groups/suggested — interest-based community recommendations.
///
/// The viewer's `users.interests` become search terms
/// ([`derive_search_terms`]); each term's remote hits come from the per-term
/// cache (fresh rows only — cached terms never touch the network), missing or
/// expired terms are fetched from the bounded registry set. The response is
/// deduped by `actor_id`, ranked, stripped of already-followed groups, and
/// capped at [`SUGGESTION_CAP`]. No interests → `[]` (the panel keeps its
/// default behavior). RECOMMENDATIONS ONLY — following stays an explicit
/// user action on the follow endpoint.
async fn suggested_groups(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<SuggestedGroupView>>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let interests: Vec<String> =
        match crate::db::users::UserRow::find_by_id(&state.db, user_id).await {
            Ok(Some(user)) => user.interests,
            _ => Vec::new(),
        };
    let terms = derive_search_terms(&interests);
    if terms.is_empty() {
        return Ok(Json(vec![]));
    }
    // Cache-first per term; only missing/expired terms go to the fan-out.
    let mut missing: Vec<String> = Vec::new();
    let mut per_term: std::collections::HashMap<String, Vec<SuggestedGroupView>> =
        std::collections::HashMap::new();
    for term in &terms {
        match cache_get(&state.db, term).await {
            Some(hits) => {
                per_term.insert(term.clone(), hits);
            }
            None => missing.push(term.clone()),
        }
    }
    if !missing.is_empty() {
        let hosts = suggestion_hosts(&state.db).await;
        let fetched = fetch_remote_hits(&hosts, &missing).await;
        for term in &missing {
            let hits = fetched.get(term).cloned().unwrap_or_default();
            if let Err(e) = cache_put(&state.db, term, &hits).await {
                tracing::warn!("[groups] suggestion cache write failed for {term}: {e}");
            }
            per_term.insert(term.clone(), hits);
        }
    }
    let all: Vec<SuggestedGroupView> = per_term.into_values().flatten().collect();
    let mut suggestions = dedupe_by_actor(all);
    let followed = followed_group_ids(&state.db, user_id).await?;
    suggestions.retain(|g| !followed.contains(&g.actor_id));
    suggestions.truncate(SUGGESTION_CAP);
    // Register the recommended communities so the follow endpoint resolves a
    // group header for a fresh discovery (one-click follow must just work).
    register_suggested(&state.db, &suggestions).await;
    Ok(Json(suggestions))
}

// ─── Votes ─────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct VoteReq {
    post_uri: String,
    /// `"up"` or `"down"`; any other value clears the caller's vote (undo).
    vote: String,
}

#[derive(Serialize)]
struct VoteResp {
    upvotes: i32,
    downvotes: i32,
    ratio: Option<f64>,
    my_vote: Option<String>,
    /// Whether a federated activity was dispatched (`Like`/`Dislike`/`Undo`).
    federated: bool,
}

/// Re-arm the local-vote display-stability window (migration 121): while
/// `counts_vote_at` is within `VOTE_REFRESH_GRACE_SECS`, `eligible_refresh_uris`
/// skips source reconciliation for this post so a poll cannot clobber the
/// local +/-1 delta before the Like/Undo federates (the N+1 → N bounce).
/// Guarded to fire at most once per grace window: a stamp while a window is
/// live would only extend it, letting rapid no-op clicks stretch the freeze
/// — genuine re-arms happen once the window naturally expires. Called from
/// the no-op and retraction-window vote branches; the delta branch stamps
/// inline in its UPDATE (a real transition always re-arms).
async fn stamp_vote_window(db: &PgPool, uri: &str) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE appview_posts SET counts_vote_at = now() \
         WHERE uri = $1 \
           AND (counts_vote_at IS NULL \
                OR counts_vote_at < now() - make_interval(secs => $2))",
    )
    .bind(uri)
    .bind(crate::ap::public_feed::VOTE_REFRESH_GRACE_SECS)
    .execute(db)
    .await
    .map_err(AppError::Database)?;
    Ok(())
}

async fn vote_post(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<VoteReq>,
) -> Result<Json<VoteResp>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    // Real federated votes (design D2). An account with no AP actor yet gets
    // one minted on demand (same policy as the existing reaction surface).
    crate::api::feed::provision_ap_actor(&state, user_id).await?;
    // Retraction window (migration 092): a vote landing within 30s of a
    // retraction of the same object can only be the trailing half of a
    // double-click race — never a fresh vote. Skip re-federation and report
    // the standing state honestly (same contract as the emoji reaction path).
    if req.vote != "clear"
        && crate::api::feed::recently_retracted(&state.db, user_id, &req.post_uri).await?
    {
        let my_vote = crate::ap::bridge::ui_vote_state(&state.db, user_id, &req.post_uri)
            .await
            .map_err(|e| AppError::Internal(format!("AP vote state: {e}")))?
            .map(|v| v.to_string());
        let (up, down) = sqlx::query_as::<_, (i32, i32)>(
            "SELECT upvote_count, downvote_count FROM appview_posts WHERE uri = $1",
        )
        .bind(&req.post_uri)
        .fetch_optional(&state.db)
        .await
        .map_err(AppError::Database)?
        .unwrap_or((0, 0));
        // Any vote request re-arms the display-stability window (migration
        // 121) — this one federated nothing, but re-asserting the standing
        // state must not let a poll clobber it either.
        stamp_vote_window(&state.db, &req.post_uri).await?;
        return Ok(Json(VoteResp {
            upvotes: up,
            downvotes: down,
            ratio: ratio(up, down),
            my_vote,
            federated: false,
        }));
    }
    // Standing vote BEFORE this request: the baseline for the local count
    // transition below (a fresh up must raise upvote_count; a switch moves
    // both columns). Erroring here matches the retraction branch's contract.
    let before = crate::ap::bridge::ui_vote_state(&state.db, user_id, &req.post_uri)
        .await
        .map_err(|e| AppError::Internal(format!("AP vote state: {e}")))?;
    // Idempotent no-ops: re-sending the standing vote, or a redundant clear,
    // must not re-dispatch AP activities or re-touch the stored counts — the
    // response reports the standing state honestly with federated=false
    // (mirrors the retraction-window contract above).
    if (req.vote == "up" && before == Some("up"))
        || (req.vote == "down" && before == Some("down"))
        || (req.vote != "up" && req.vote != "down" && before.is_none())
    {
        let (up, down) = sqlx::query_as::<_, (i32, i32)>(
            "SELECT upvote_count, downvote_count FROM appview_posts WHERE uri = $1",
        )
        .bind(&req.post_uri)
        .fetch_optional(&state.db)
        .await
        .map_err(AppError::Database)?
        .unwrap_or((0, 0));
        // The no-op skips federation but still re-arms the window: a
        // previous window may have expired, and the user re-asserting the
        // standing vote is a vote interaction (migration 121).
        stamp_vote_window(&state.db, &req.post_uri).await?;
        return Ok(Json(VoteResp {
            upvotes: up,
            downvotes: down,
            ratio: ratio(up, down),
            my_vote: before.map(str::to_string),
            federated: false,
        }));
    }
    let (federated, my_vote) = match req.vote.as_str() {
        "up" => {
            crate::ap::bridge::ui_unlike(&state.db, user_id, &req.post_uri)
                .await
                .map_err(|e| AppError::Internal(format!("AP undislike: {e}")))?;
            crate::ap::bridge::ui_undislike(&state.db, user_id, &req.post_uri)
                .await
                .map_err(|e| AppError::Internal(format!("AP undislike: {e}")))?;
            crate::ap::bridge::ui_like(&state.db, user_id, &req.post_uri)
                .await
                .map_err(|e| AppError::Internal(format!("AP like: {e}")))?;
            (true, Some("up".to_string()))
        }
        "down" => {
            crate::ap::bridge::ui_unlike(&state.db, user_id, &req.post_uri)
                .await
                .map_err(|e| AppError::Internal(format!("AP unlike: {e}")))?;
            crate::ap::bridge::ui_dislike(&state.db, user_id, &req.post_uri)
                .await
                .map_err(|e| AppError::Internal(format!("AP dislike: {e}")))?;
            (true, Some("down".to_string()))
        }
        _ => {
            let a = crate::ap::bridge::ui_unlike(&state.db, user_id, &req.post_uri)
                .await
                .map_err(|e| AppError::Internal(format!("AP unlike: {e}")))?;
            let b = crate::ap::bridge::ui_undislike(&state.db, user_id, &req.post_uri)
                .await
                .map_err(|e| AppError::Internal(format!("AP undislike: {e}")))?;
            (a || b, None)
        }
    };
    // Local count transition: the stored 👍/👎 totals move with the vote
    // itself (before → after `my_vote`), so the chip row lands correctly in
    // THIS response. Refresh-from-source later reconciles to the source's
    // authoritative totals — this only reflects the transition, never a
    // fabricated inflation (repeat clicks of the standing vote are no-ops).
    // The stamp rides the same statement (unconditional — a real transition
    // always re-arms, extending any live window to cover THIS delta too) so
    // the post's counts stay frozen (`eligible_refresh_uris` gate) until the
    // source ingests the Like/Undo (migration 121).
    let after = my_vote.as_deref();
    let up_delta = i32::from(after == Some("up")) - i32::from(before == Some("up"));
    let down_delta = i32::from(after == Some("down")) - i32::from(before == Some("down"));
    if up_delta != 0 || down_delta != 0 {
        sqlx::query(
            "UPDATE appview_posts SET \
               upvote_count = GREATEST(upvote_count + $2, 0), \
               downvote_count = GREATEST(downvote_count + $3, 0), \
               counts_vote_at = now() \
             WHERE uri = $1",
        )
        .bind(&req.post_uri)
        .bind(up_delta)
        .bind(down_delta)
        .execute(&state.db)
        .await
        .map_err(AppError::Database)?;
    }
    // Read the post's stored counts back — source-fetched totals plus the
    // transition applied above — so the response carries the honest ratio.
    let (up, down) = sqlx::query_as::<_, (i32, i32)>(
        "SELECT upvote_count, downvote_count FROM appview_posts WHERE uri = $1",
    )
    .bind(&req.post_uri)
    .fetch_optional(&state.db)
    .await
    .map_err(AppError::Database)?
    .unwrap_or((0, 0));
    Ok(Json(VoteResp {
        upvotes: up,
        downvotes: down,
        ratio: ratio(up, down),
        my_vote,
        federated,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratio_math() {
        assert_eq!(ratio(7, 3), Some(0.7));
        assert_eq!(ratio(1, 1), Some(0.5));
        assert_eq!(ratio(0, 0), None, "no votes → no ratio (never 0.00)");
        assert_eq!(ratio(0, 5), Some(0.0), "all downvotes is a real 0.0");
        assert_eq!(ratio(-2, -3), None, "negatives clamp to zero total");
        assert_eq!(ratio(2, 1), Some(0.67), "rounded to 2 decimals");
    }

    #[test]
    fn parse_group_ref_requires_actor_id_and_name() {
        let good = serde_json::json!({
            "actor_id": "https://lemmy.world/c/technology",
            "name": "technology",
            "title": "Technology",
            "instance": "lemmy.world",
            "kind": "lemmy",
            "nsfw": false
        });
        let parsed = crate::ap::ingest::parse_group_ref(&good).expect("parses");
        assert_eq!(parsed.actor_id, "https://lemmy.world/c/technology");
        assert_eq!(parsed.name, "technology");
        assert_eq!(parsed.instance, "lemmy.world");
        assert!(!parsed.nsfw);

        assert!(crate::ap::ingest::parse_group_ref(&serde_json::json!({"name": "x"})).is_none());
        assert!(
            crate::ap::ingest::parse_group_ref(&serde_json::json!({"actor_id": "", "name": "x"}))
                .is_none()
        );
    }

    // ── Interest-based suggestions: pure shaping logic ─────────────────────

    fn sug(
        name: &str,
        title: Option<&str>,
        description: Option<&str>,
        term: &str,
        subscribers: i64,
        active_month: i64,
    ) -> SuggestedGroupView {
        SuggestedGroupView {
            actor_id: format!("https://inst.test/c/{name}"),
            name: name.into(),
            title: title.map(String::from),
            description: description.map(String::from),
            instance: "inst.test".into(),
            kind: "lemmy".into(),
            nsfw: false,
            subscribers,
            active_month,
            matched_term: term.into(),
        }
    }

    /// Interests → search terms: `#` stripped, lowercased, empties skipped,
    /// duplicates collapsed, capped at 8 in the STORED order (the order is
    /// the relevance order the owner stores).
    #[test]
    fn derive_search_terms_normalizes_and_caps() {
        let interests: Vec<String> = [
            "#Science",
            "science", // duplicate after normalization → one term
            " cats ",
            "#",   // empty after stripping → skipped
            "",    // skipped
            "video games",
            "programming",
            "art",
            "music",
            "space",
            "cooking",
            "gardening", // past the cap → dropped
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert_eq!(
            derive_search_terms(&interests),
            vec![
                "science",
                "cats",
                "video games",
                "programming",
                "art",
                "music",
                "space",
                "cooking"
            ],
            "stored order preserved, capped at 8 terms"
        );
        assert!(derive_search_terms(&[]).is_empty(), "no interests → no terms");
        assert!(
            derive_search_terms(&[String::from("#"), String::from("  ")]).is_empty(),
            "only-empty interests behave like no interests"
        );
    }

    /// Ranking: name-equals-term > name-starts-with/contains > title-contains >
    /// description-contains; within a tier subscribers desc, then monthly
    /// actives desc.
    #[test]
    fn suggestion_ranking_orders_tier_then_size() {
        let term = "science";
        let exact = sug("science", Some("Sci"), None, term, 10, 5);
        let prefixed = sug("sciencefan", None, None, term, 100, 5);
        let contains_name = sug("madscience", None, None, term, 1000, 5);
        let titled = sug("lab", Some("Science Weekly"), None, term, 5000, 5);
        let described = sug("lab2", None, Some("all about SCIENCE"), term, 99_999, 5);
        assert_eq!(rank_tier(&exact), 0);
        assert_eq!(rank_tier(&prefixed), 1);
        assert_eq!(rank_tier(&contains_name), 1);
        assert_eq!(rank_tier(&titled), 2);
        assert_eq!(rank_tier(&described), 3);

        // A better tier beats any size advantage.
        assert_eq!(
            cmp_suggestions(&exact, &described),
            std::cmp::Ordering::Less
        );
        // Within a tier the bigger community wins.
        assert_eq!(
            cmp_suggestions(&contains_name, &prefixed),
            std::cmp::Ordering::Less
        );
        // Equal tier + equal subscribers → more monthly actives first.
        let active = sug("sciencefan", None, None, term, 50, 9);
        let stale = sug("sciencelab", None, None, term, 50, 3);
        assert_eq!(
            cmp_suggestions(&active, &stale),
            std::cmp::Ordering::Less
        );
    }

    /// Cross-instance / cross-term dedupe by `actor_id`: the highest-ranked
    /// occurrence survives (its term labels the entry), output in rank order.
    #[test]
    fn dedupe_by_actor_keeps_the_highest_ranked_occurrence() {
        let term_hit = sug("science", Some("found via #science"), None, "science", 10, 5);
        let weak_hit = sug("science", Some("found via #physics"), None, "physics", 500, 50);
        let other = sug("physics", Some("Physics"), None, "physics", 3, 1);
        // `weak_hit` is the SAME actor id surfaced by another term (as
        // happens when several instance searches return one community): the
        // name-equals hit wins over the title-only hit despite its counts.
        let out = dedupe_by_actor(vec![weak_hit, other, term_hit.clone()]);
        assert_eq!(out.len(), 2, "one entry per actor_id");
        assert_eq!(out[0], term_hit, "the highest-ranked occurrence survives, first");
        assert_eq!(out[0].matched_term, "science");
        assert_eq!(out[1].name, "physics");
    }

    /// The Lemmy/PieFed `community_view` entry maps to the DTO, and the DTO's
    /// wire name for the matched term is `match`.
    #[test]
    fn community_view_parses_to_normalized_hit() {
        let view = serde_json::json!({
            "community": {
                "name": "science",
                "title": "Science",
                "actor_id": "https://lemmy.world/c/science",
                "description": "All things science",
                "nsfw": false
            },
            "counts": {"subscribers": 4200, "users_active_month": 310},
            "subscribed": "NotSubscribed"
        });
        let hit = community_view_to_suggestion(&view, "science", "lemmy").expect("parses");
        assert_eq!(hit.actor_id, "https://lemmy.world/c/science");
        assert_eq!(hit.name, "science");
        assert_eq!(hit.instance, "lemmy.world");
        assert_eq!(hit.kind, "lemmy");
        assert_eq!(hit.subscribers, 4200);
        assert_eq!(hit.active_month, 310);
        let v = serde_json::to_value(&hit).expect("serializes");
        assert_eq!(v["match"], "science", "the panel labels the matched term as `match`");
        // Entries without identity fields are dropped, never faked.
        assert!(community_view_to_suggestion(
            &serde_json::json!({"community": {"name": "x"}, "counts": {"subscribers": 5}}),
            "x",
            "lemmy"
        )
        .is_none());
    }

    /// S2: the vote state machine across a full click sequence. Idempotent
    /// no-op arms (re-sending the standing vote, redundant clear) must report
    /// the standing state with `federated=false` and leave counts untouched;
    /// only real transitions move the stored tallies.
    #[tokio::test]
    async fn vote_post_state_machine_is_idempotent_and_stamps_counts() {
        unsafe {
            // Test env only; AP helpers are DB-only here (store + enqueue row).
            std::env::set_var("AP_ACTORS_ENABLED", "true");
        }
        let Some(pool) = connect_pool().await else { return };
        let Ok(config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping vote state machine DB test");
            return;
        };
        let state = AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        let u = crate::ap::testutil::unique();
        let post_uri = format!("https://r.test/sm/{u}/post");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at, reply_parent, upvote_count, downvote_count)
             VALUES ($1, $2, $3, 'voted post', now(), NULL, 0, 0)",
        )
        .bind(&post_uri)
        .bind(format!("cid_sm_{u}"))
        .bind(format!("did:plc:sm{u}"))
        .execute(&pool)
        .await
        .expect("post row insert");

        let username = format!("vsm_{u}");
        let viewer = crate::db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("viewer");
        let token = auth::create_token(viewer.id, &username, &state.config.jwt_secret)
            .expect("viewer token");
        let app = Router::new().merge(routes()).with_state(state.clone());

        let vote = |v: &'static str, token: String| {
            let uri = post_uri.clone();
            let app = app.clone();
            async move {
                let request = axum::http::Request::builder()
                    .method(axum::http::Method::POST)
                    .uri("/api/groups/vote")
                    .header("Authorization", format!("Bearer {token}"))
                    .header("Content-Type", "application/json")
                    .body(axum::body::Body::from(
                        serde_json::json!({"post_uri": uri, "vote": v}).to_string(),
                    ))
                    .expect("vote request");
                let response = tower::ServiceExt::oneshot(app, request)
                    .await
                    .expect("vote response");
                assert_eq!(response.status(), axum::http::StatusCode::OK);
                let bytes =
                    axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
                serde_json::from_slice::<serde_json::Value>(&bytes).expect("json")
            }
        };
        let counts = |state: &AppState| {
            let uri = post_uri.clone();
            let db = state.db.clone();
            async move {
                sqlx::query_as::<_, (i32, i32)>(
                    "SELECT upvote_count, downvote_count FROM appview_posts WHERE uri = $1",
                )
                .bind(&uri)
                .fetch_one(&db)
                .await
                .expect("counts")
            }
        };
        // Migration 121: does the row currently carry a fresh vote stamp?
        let stamped_recent = |state: &AppState| {
            let uri = post_uri.clone();
            let db = state.db.clone();
            async move {
                sqlx::query_scalar::<_, bool>(
                    "SELECT counts_vote_at IS NOT NULL \
                         AND counts_vote_at > now() - interval '10 seconds' \
                     FROM appview_posts WHERE uri = $1",
                )
                .bind(&uri)
                .fetch_one(&db)
                .await
                .expect("stamp read")
            }
        };

        // 1. Fresh like: stands up, count moves to 1/0, response echoes my_vote.
        let r = vote("up", token.clone()).await;
        assert_eq!(r["my_vote"].as_str(), Some("up"), "fresh up echoes my_vote");
        assert_eq!(r["federated"].as_bool(), Some(true), "a real transition federates");
        assert_eq!(r["upvotes"].as_i64(), Some(1), "up count moves in this response");
        assert_eq!(counts(&state).await, (1, 0));
        let likes = sqlx::query_as::<_, (String,)>(
            "SELECT id FROM ap_activities WHERE user_id = $1 AND activity_type = 'Like' AND object_id = $2 AND local_uri IS NULL",
        )
        .bind(viewer.id)
        .bind(&post_uri)
        .fetch_all(&pool)
        .await
        .expect("like activities");
        assert_eq!(likes.len(), 1, "exactly one standing Like");
        assert!(
            stamped_recent(&state).await,
            "a fresh vote stamps the display-stability window"
        );

        // 2. Repeat up: no-op — counts untouched, no second Like dispatched.
        // The stamp is cleared first so the no-op branch's own re-arm (its
        // window may have expired for a returning voter) is observable.
        sqlx::query("UPDATE appview_posts SET counts_vote_at = NULL WHERE uri = $1")
            .bind(&post_uri)
            .execute(&pool)
            .await
            .expect("pre-no-op stamp clear");
        let r = vote("up", token.clone()).await;
        assert_eq!(r["my_vote"].as_str(), Some("up"), "idempotent up reports standing state");
        assert_eq!(r["federated"].as_bool(), Some(false), "no-op does not re-federate");
        assert_eq!(counts(&state).await, (1, 0), "no-op leaves counts untouched");
        assert!(
            stamped_recent(&state).await,
            "a no-op re-assert re-arms the window"
        );
        let likes = sqlx::query_as::<_, (String,)>(
            "SELECT id FROM ap_activities WHERE user_id = $1 AND activity_type = 'Like' AND object_id = $2 AND local_uri IS NULL",
        )
        .bind(viewer.id)
        .bind(&post_uri)
        .fetch_all(&pool)
        .await
        .expect("like activities");
        assert_eq!(likes.len(), 1, "repeat up dispatches nothing new");

        // 3. Switch to down: replaces — 0/1, both tallies move.
        let r = vote("down", token.clone()).await;
        assert_eq!(r["my_vote"].as_str(), Some("down"), "replace echoes down");
        assert_eq!(r["federated"].as_bool(), Some(true), "the switch federates");
        assert_eq!(r["upvotes"].as_i64(), Some(0), "up tallies down too");
        assert_eq!(r["downvotes"].as_i64(), Some(1), "down tallies up");
        assert_eq!(counts(&state).await, (0, 1));

        // 4. Repeat down: no-op.
        let r = vote("down", token.clone()).await;
        assert_eq!(r["my_vote"].as_str(), Some("down"), "idempotent down reports standing state");
        assert_eq!(r["federated"].as_bool(), Some(false), "no-op does not re-federate");
        assert_eq!(counts(&state).await, (0, 1));

        // 5. Clear: the downvote stands down (no detour through up).
        sqlx::query("UPDATE appview_posts SET counts_vote_at = NULL WHERE uri = $1")
            .bind(&post_uri)
            .execute(&pool)
            .await
            .expect("pre-clear stamp clear");
        let r = vote("clear", token.clone()).await;
        assert_eq!(r["my_vote"], serde_json::Value::Null, "clear leaves no standing vote");
        assert_eq!(counts(&state).await, (0, 0), "counts return to zero");
        assert!(
            stamped_recent(&state).await,
            "a clear transition re-arms the window too (Undo must federate first)"
        );

        // 6. Repeat clear: no-op.
        let r = vote("clear", token.clone()).await;
        assert_eq!(r["my_vote"], serde_json::Value::Null, "redundant clear reports honestly");
        assert_eq!(r["federated"].as_bool(), Some(false), "redundant clear does not re-federate");
        assert_eq!(counts(&state).await, (0, 0));

        // Cleanup before asserts leave fixtures behind on failure.
        let _ = sqlx::query(
            "DELETE FROM ap_delivery_queue WHERE activity_id IN \
             (SELECT id FROM ap_activities WHERE user_id = $1)",
        )
        .bind(viewer.id)
        .execute(&pool)
        .await;
        let _ = sqlx::query("DELETE FROM ap_activities WHERE user_id = $1")
            .bind(viewer.id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(viewer.id)
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
            .bind(&post_uri)
            .execute(&pool)
            .await;
    }

    async fn connect_pool() -> Option<sqlx::PgPool> {
        if std::env::var("DATABASE_URL").is_err() {
            let _ = dotenvy::dotenv();
        }
        let url = std::env::var("DATABASE_URL").ok()?;
        // The cache table is migration 114 — sync the schema so a solo run of
        // this module works on a fresh test database. Through the shared
        // MIGRATED gate: calling run_migrations directly re-executed migration
        // 051's backfill while concurrent tests were deleting users, tripping
        // its user FK at random.
        crate::ap::testutil::connect_pool().await?;
        let pool = sqlx::PgPool::connect(&url).await.expect("db connect");
        Some(pool)
    }

    /// Cache round-trip through the same read/write path the endpoint uses:
    /// a stored-now row is returned verbatim (the request path then skips the
    /// remote fetch entirely), while a TTL-expired row is NOT used (its term
    /// goes back to the fan-out).
    #[tokio::test]
    async fn suggestion_cache_round_trip_respects_ttl() {
        let Some(pool) = connect_pool().await else { return };
        let term = format!("cachetest{}", crate::ap::testutil::unique());
        let hits = vec![sug("science", Some("Science"), None, &term, 42, 7)];
        cache_put(&pool, &term, &hits).await.expect("cache stores the payload");
        assert_eq!(
            cache_get(&pool, &term).await,
            Some(hits.clone()),
            "a stored-now row is served without refetch"
        );
        // Expire the row past the TTL: the same read yields None, so the
        // request path refetches instead of serving stale remote hits.
        sqlx::query(
            "UPDATE group_suggestion_cache \
             SET computed_at = now() - make_interval(hours => $2::int) \
             WHERE term = $1",
        )
        .bind(&term)
        .bind((SUGGESTION_CACHE_TTL_HOURS + 1) as i32)
        .execute(&pool)
        .await
        .expect("expiry backdate");
        assert_eq!(
            cache_get(&pool, &term).await,
            None,
            "a TTL-expired row is ignored"
        );
        let _ = sqlx::query("DELETE FROM group_suggestion_cache WHERE term = $1")
            .bind(&term)
            .execute(&pool)
            .await;
    }
}
