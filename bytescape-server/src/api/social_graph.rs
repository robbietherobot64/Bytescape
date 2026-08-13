//! Social graph reconstruction (FR-4).
//!
//! Endpoints:
//!   GET  /api/social-graph/matches   — matched contacts with confidence scores
//!   POST /api/social-graph/follow    — follow one matched contact
//!   POST /api/social-graph/follow-all — follow all matched contacts
//!
//! Matching model (PRD FR-4):
//!   1. Primary: mutual archive import — the candidate has imported an
//!      archive containing the viewer's username.
//!   2. Fallback: handle/name matching — the contact username equals the
//!      candidate's handle or display name.
//!
//! Confidence is scored and surfaced to the UI (high/medium/low):
//!   - mutual import + exact handle match → 1.0  (high)
//!   - mutual import only                  → 0.9  (high)
//!   - exact handle match only             → 0.85 (high)
//!   - display-name match only             → 0.6  (medium)
//!   - display-name match + mutual import  → 0.75 (medium-high)
//!
//! Follows create `app.bsky.graph.follow` records in `appview_follows`
//! (the same write path as the profile follow endpoint, AD-01b).

use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::db::archive::{match_contacts, ArchiveContactRow};
use crate::db::users::UserRow;
use crate::error::{AppError, AppResult};
use crate::AppState;

/// Confidence bucket surfaced to the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    High,
    Medium,
    Low,
}

/// One matched contact with its confidence score.
#[derive(Debug, Serialize)]
pub struct MatchEntry {
    pub did: String,
    pub handle: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub user_type: Option<String>,
    /// True when the candidate has imported an archive containing the
    /// viewer's username (mutual archive import — primary signal).
    pub mutual_import: bool,
    /// 0.0 – 1.0 numeric score.
    pub confidence: f64,
    /// 'high' | 'medium' | 'low' bucket.
    pub confidence_label: Confidence,
    /// True when the viewer already follows this candidate.
    pub already_following: bool,
}

#[derive(Debug, Serialize)]
pub struct MatchesResponse {
    pub matches: Vec<MatchEntry>,
    /// Total distinct contacts extracted from the viewer's archives.
    pub total_contacts: usize,
    /// Number of contacts that matched an existing account.
    pub matched_count: usize,
}

/// Resolve the authenticated user from the bearer access token.
async fn authenticated_user(state: &AppState, headers: &HeaderMap) -> AppResult<UserRow> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("missing bearer token".into()))?;

    let claims = crate::auth::jwt::validate_access_token(&state.config.jwt_secret, token)
        .map_err(|_| AppError::Auth("invalid or expired token".into()))?;

    let user_id = uuid::Uuid::parse_str(&claims.sub)
        .map_err(|_| AppError::Auth("invalid token subject".into()))?;

    UserRow::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("user not found".into()))
}

fn score(mutual_import: bool, handle_match: bool, name_match: bool) -> (f64, Confidence) {
    let score = match (mutual_import, handle_match, name_match) {
        (true, true, _) => 1.0,
        (true, false, true) => 0.75,
        (true, false, false) => 0.9,
        (false, true, _) => 0.85,
        (false, false, true) => 0.6,
        (false, false, false) => 0.0,
    };
    let label = if score >= 0.8 {
        Confidence::High
    } else if score >= 0.5 {
        Confidence::Medium
    } else {
        Confidence::Low
    };
    (score, label)
}

/// GET /api/social-graph/matches
///
/// Returns the viewer's imported contacts matched against existing Bytescape
/// and Bluesky accounts, scored by confidence (FR-4).
pub async fn get_matches(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<MatchesResponse>> {
    let user = authenticated_user(&state, &headers).await?;
    let Some(did) = user.did else {
        return Ok(Json(MatchesResponse {
            matches: Vec::new(),
            total_contacts: 0,
            matched_count: 0,
        }));
    };

    let usernames = ArchiveContactRow::usernames_for_author(&state.db, &did).await?;
    let total_contacts = usernames.len();
    if total_contacts == 0 {
        return Ok(Json(MatchesResponse {
            matches: Vec::new(),
            total_contacts: 0,
            matched_count: 0,
        }));
    }

    let viewer_username = user.username.clone();
    let rows = match_contacts(&state.db, &usernames, &did, &viewer_username).await?;

    // Determine which candidates the viewer already follows.
    let mut following: std::collections::HashSet<String> = std::collections::HashSet::new();
    for row in &rows {
        if crate::db::appview::AppviewFollowRow::is_following(&state.db, &did, &row.did).await? {
            following.insert(row.did.clone());
        }
    }

    let mut matches: Vec<MatchEntry> = Vec::with_capacity(rows.len());
    for row in rows {
        let handle_match = usernames
            .iter()
            .any(|u| u.to_lowercase() == row.handle.to_lowercase());
        let name_match = row
            .display_name
            .as_deref()
            .map(|n| usernames.iter().any(|u| u.to_lowercase() == n.to_lowercase()))
            .unwrap_or(false);
        let (confidence, confidence_label) = score(row.mutual_import, handle_match, name_match);
        let already_following = following.contains(&row.did);
        matches.push(MatchEntry {
            did: row.did,
            handle: row.handle,
            display_name: row.display_name,
            avatar_url: row.avatar_url,
            user_type: row.user_type,
            mutual_import: row.mutual_import,
            confidence,
            confidence_label,
            already_following,
        });
    }

    // Highest confidence first; already-following sinks to the bottom.
    matches.sort_by(|a, b| {
        b.confidence
            .partial_cmp(&a.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.already_following.cmp(&b.already_following))
    });

    Ok(Json(MatchesResponse {
        matched_count: matches.len(),
        matches,
        total_contacts,
    }))
}

#[derive(Debug, Deserialize)]
pub struct FollowRequest {
    pub did: String,
}

/// POST /api/social-graph/follow
///
/// Follow a single matched contact. Creates an `app.bsky.graph.follow`
/// record in `appview_follows` (idempotent).
pub async fn follow_one(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<FollowRequest>,
) -> AppResult<Json<serde_json::Value>> {
    let user = authenticated_user(&state, &headers).await?;
    let Some(did) = user.did else {
        return Err(AppError::Auth("Login required to follow".into()));
    };
    if did == req.did {
        return Err(AppError::BadRequest("You cannot follow yourself".into()));
    }

    let uri = format!("at://{}/app.bsky.graph.follow/{}", did, uuid::Uuid::new_v4());
    sqlx::query(
        "INSERT INTO appview_follows (uri, cid, actor_did, subject_did, created_at, indexed_at)
         VALUES ($1, $2, $3, $4, NOW(), NOW())
         ON CONFLICT (actor_did, subject_did) DO NOTHING",
    )
    .bind(&uri)
    .bind(&format!("bafy{}", uuid::Uuid::new_v4().simple()))
    .bind(&did)
    .bind(&req.did)
    .execute(&state.db)
    .await?;

    crate::api::notifications::create_and_publish(
        &state,
        &req.did,
        crate::api::notifications::NT_FOLLOW,
        &did,
        None,
        None,
    )
    .await;

    Ok(Json(serde_json::json!({ "following": true, "did": req.did })))
}

/// POST /api/social-graph/follow-all
///
/// Follow every matched contact (one-click follow all, FR-4). Returns the
/// number of follow records created.
pub async fn follow_all(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let user = authenticated_user(&state, &headers).await?;
    let Some(did) = user.did else {
        return Err(AppError::Auth("Login required to follow".into()));
    };

    let usernames = ArchiveContactRow::usernames_for_author(&state.db, &did).await?;
    if usernames.is_empty() {
        return Ok(Json(serde_json::json!({ "followed": 0 })));
    }

    let rows = match_contacts(&state.db, &usernames, &did, &user.username).await?;

    let mut followed = 0;
    for row in rows {
        if row.did == did {
            continue;
        }
        let already = crate::db::appview::AppviewFollowRow::is_following(&state.db, &did, &row.did).await?;
        if already {
            continue;
        }
        let uri = format!("at://{}/app.bsky.graph.follow/{}", did, uuid::Uuid::new_v4());
        sqlx::query(
            "INSERT INTO appview_follows (uri, cid, actor_did, subject_did, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, NOW(), NOW())
             ON CONFLICT (actor_did, subject_did) DO NOTHING",
        )
        .bind(&uri)
        .bind(&format!("bafy{}", uuid::Uuid::new_v4().simple()))
        .bind(&did)
        .bind(&row.did)
        .execute(&state.db)
        .await?;
        followed += 1;
    }

    Ok(Json(serde_json::json!({ "followed": followed })))
}
