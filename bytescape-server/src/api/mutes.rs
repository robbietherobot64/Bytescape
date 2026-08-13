//! Mutes API (FR-26 — BYTES-61).
//!
//! One-directional mute list management: add a mute, remove a mute, and view
//! the muted accounts. Mutes are app-DB records (`muted_accounts` table, AD-01b
//! — identical for both user classes, no PDS records). Enforcement lives at
//! the read/write points: `api::feed` filters muted authors out of the feed,
//! and `db::notifications::NotificationRow::insert` suppresses notifications
//! from muted actors.
//!
//! Endpoints:
//!   GET    /api/mutes        — list muted accounts (with profile info)
//!   POST   /api/mutes        — mute an account        body: `{ "did": ... }`
//!   DELETE /api/mutes/{did}  — unmute an account

use std::collections::HashMap;

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::db::notifications::MutedAccountRow;
use crate::error::{AppError, AppResult};
use crate::AppState;

// ── Response shape ─────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct MutedAccountEntry {
    pub did: String,
    pub handle: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct MuteListResponse {
    pub muted: Vec<MutedAccountEntry>,
}

// ── Auth helper ────────────────────────────────────────────────────

/// Resolve the authenticated viewer's AT DID from the Bearer token.
async fn viewer_did(state: &AppState, headers: &HeaderMap) -> AppResult<String> {
    let user_id = crate::api::profile::viewer_id_from_headers(state, headers)
        .ok_or_else(|| AppError::Auth("Not authenticated".into()))?;
    let did: Option<String> = sqlx::query_scalar("SELECT did FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&state.db)
        .await?;
    did.filter(|d| !d.is_empty())
        .ok_or_else(|| AppError::Auth("Account has no AT DID".into()))
}

// ── Profile resolution ─────────────────────────────────────────────
//
// One batched query per mute list: Bytescape users come from `users`;
// network DIDs fall back to the AppView profile index.

async fn profiles_for(
    state: &AppState,
    viewer: &str,
    rows: Vec<(String, chrono::DateTime<chrono::Utc>)>,
) -> Vec<MutedAccountEntry> {
    if rows.is_empty() {
        return Vec::new();
    }
    let dids: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
    let by_did: HashMap<String, (String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT m.muted_did,
                COALESCE(u.username, pr.handle, m.muted_did),
                COALESCE(u.display_name, pr.display_name),
                COALESCE(u.avatar_url, pr.avatar_url)
         FROM muted_accounts m
         LEFT JOIN users u ON u.did = m.muted_did
         LEFT JOIN appview_profiles pr ON pr.did = m.muted_did
         WHERE m.user_did = $1 AND m.muted_did = ANY($2)",
    )
    .bind(viewer)
    .bind(&dids)
    .fetch_all(&state.db)
    .await
    .unwrap_or_default()
    .into_iter()
    .map(|(did, handle, dn, av)| (did, (handle, dn, av)))
    .collect();

    rows.into_iter()
        .map(|(did, created_at)| {
            let (handle, display_name, avatar_url) = by_did
                .get(&did)
                .cloned()
                .unwrap_or_else(|| (did.clone(), None, None));
            MutedAccountEntry {
                did,
                handle,
                display_name,
                avatar_url,
                created_at: created_at.to_rfc3339(),
            }
        })
        .collect()
}

// ── GET /api/mutes ─────────────────────────────────────────────────
//
// List the viewer's muted accounts, newest first, with profile info
// (handle / display name / avatar) resolved from the app DB.

pub async fn list_mutes(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<MuteListResponse>> {
    let viewer = viewer_did(&state, &headers).await?;

    let rows: Vec<(String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "SELECT muted_did, created_at FROM muted_accounts
         WHERE user_did = $1 ORDER BY created_at DESC",
    )
    .bind(&viewer)
    .fetch_all(&state.db)
    .await?;

    let muted = profiles_for(&state, &viewer, rows).await;
    Ok(Json(MuteListResponse { muted }))
}

// ── POST /api/mutes ────────────────────────────────────────────────
//
// Mute an account. Idempotent: muting an already-muted account is a no-op
// (ON CONFLICT DO NOTHING) and still reports `muted: true`.

#[derive(Debug, Deserialize)]
pub struct MuteRequest {
    pub did: String,
}

#[derive(Debug, Serialize)]
pub struct MuteResponse {
    pub muted: bool,
    pub account: MutedAccountEntry,
}

pub async fn mute_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<MuteRequest>,
) -> AppResult<Json<MuteResponse>> {
    let viewer = viewer_did(&state, &headers).await?;
    let did = req.did.trim().to_string();
    if did.is_empty() {
        return Err(AppError::BadRequest("did is required".into()));
    }
    if did == viewer {
        return Err(AppError::BadRequest("You can't mute yourself".into()));
    }

    MutedAccountRow::mute(&state.db, &viewer, &did).await?;

    let created_at: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(
        "SELECT created_at FROM muted_accounts WHERE user_did = $1 AND muted_did = $2",
    )
    .bind(&viewer)
    .bind(&did)
    .fetch_one(&state.db)
    .await?;

    let account = profiles_for(&state, &viewer, vec![(did, created_at)])
        .await
        .pop()
        .expect("profile resolution returns the muted account");

    Ok(Json(MuteResponse {
        muted: true,
        account,
    }))
}

// ── DELETE /api/mutes/{did} ────────────────────────────────────────
//
// Unmute an account. Idempotent: unmuting an account that isn't muted is a
// no-op and still reports `muted: false`.

#[derive(Debug, Serialize)]
pub struct UnmuteResponse {
    pub muted: bool,
    pub did: String,
}

pub async fn unmute_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(did): Path<String>,
) -> AppResult<Json<UnmuteResponse>> {
    let viewer = viewer_did(&state, &headers).await?;
    let did = did.trim().to_string();
    if did.is_empty() {
        return Err(AppError::BadRequest("did is required".into()));
    }

    MutedAccountRow::unmute(&state.db, &viewer, &did).await?;

    Ok(Json(UnmuteResponse { muted: false, did }))
}
