//! Accounts API (FR-27 / FR-14 / FR-30 support).
//!
//! `GET /api/accounts/me` — the authenticated user's identity plus their
//! linked accounts (Bluesky OAuth, the cross-post write path). The composer
//! uses `linked_accounts` to enable/disable the cross-post toggle (FR-14);
//! the Accounts screen spec (§4.1) defines this as the unified shape.
//!
//! The dual-PDS split (AD-01b) is reflected in the identity card: the API
//! returns a unified `AccountInfo` with optional Bytescape-hosted-only fields
//! (`invite_code`, `signing_key_fingerprint`) and a `pds_endpoint` for
//! Bluesky-hosted users. Security + data actions (`PATCH /password`,
//! `DELETE /link/bluesky`, `GET /export`) complete the management surface.

use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::auth::password::{hash_password, verify_password};
use crate::db::appview::AppviewDidHandleRow;
use crate::db::linked_accounts::LinkedAccountRow;
use crate::db::pds::PdsAccountRow;
use crate::db::users::{InviteCodeRow, UserRow};
use crate::error::{AppError, AppResult};
use crate::AppState;

#[derive(Debug, Serialize)]
pub struct LinkedAccountView {
    pub provider: String,
    pub external_id: String,
    pub external_username: Option<String>,
    /// Whether this account holds a usable OAuth token (cross-post ready).
    pub can_crosspost: bool,
}

#[derive(Debug, Serialize)]
pub struct InviteCodeView {
    pub code: String,
    pub max_uses: i32,
    pub use_count: i32,
    pub remaining: i32,
    pub is_active: bool,
}

#[derive(Debug, Serialize)]
pub struct AccountInfo {
    pub id: String,
    pub handle: String,
    pub did: Option<String>,
    pub user_type: String,
    pub email: Option<String>,
    pub email_verified: bool,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub linked_accounts: Vec<LinkedAccountView>,
    pub created_at: String,
    /// PDS endpoint — `bsky.social` for Bluesky-hosted users; `None` for
    /// Bytescape-hosted (`did:web` resolves from the handle itself).
    pub pds_endpoint: Option<String>,
    /// Bytescape-hosted only (AD-13): the user's invite code + remaining uses.
    pub invite_code: Option<InviteCodeView>,
    /// Bytescape-hosted only: the public signing key (truncated in the UI).
    pub signing_key_fingerprint: Option<String>,
}

/// Frontend-facing linked-account entry returned by `GET /api/accounts`.
///
/// Differs from [`LinkedAccountView`] (used inside `AccountInfo` and the
/// GDPR export) by including the id, creation timestamp, and per-account
/// social stats that the Accounts screen needs.
#[derive(Debug, Serialize)]
pub struct LinkedAccountListItem {
    pub id: String,
    pub provider: String,
    pub external_username: String,
    pub created_at: String,
    pub following: i64,
    pub followers: i64,
    pub posts: i64,
}

/// GET /api/accounts
///
/// Returns the authenticated user's linked external accounts with social
/// stats (following / followers / posts). Used by the Accounts screen and
/// `FeedLayout` to detect whether the user has any linked accounts.
pub async fn list_accounts(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<Vec<LinkedAccountListItem>>> {
    let user_id = crate::api::profile::viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| AppError::Auth("Login required".into()))?;

    let linked = LinkedAccountRow::find_by_user_id(&state.db, user_id)
        .await
        .map_err(AppError::Database)?;

    let mut items = Vec::with_capacity(linked.len());
    for a in linked {
        // Resolve social stats when the external_id is a valid DID
        // (i.e. for Bluesky-linked accounts).
        let (following, followers, posts) = if a.external_id.starts_with("did:") {
            let following: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM appview_follows WHERE actor_did = $1",
            )
            .bind(&a.external_id)
            .fetch_one(&state.db)
            .await
            .map_err(AppError::Database)?;

            let followers: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM appview_follows WHERE subject_did = $1",
            )
            .bind(&a.external_id)
            .fetch_one(&state.db)
            .await
            .map_err(AppError::Database)?;

            let posts: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM appview_posts WHERE author_did = $1",
            )
            .bind(&a.external_id)
            .fetch_one(&state.db)
            .await
            .map_err(AppError::Database)?;

            (following, followers, posts)
        } else {
            (0, 0, 0)
        };

        items.push(LinkedAccountListItem {
            id: a.id.to_string(),
            provider: a.provider,
            external_username: a.external_username.unwrap_or_default(),
            created_at: a.created_at.to_rfc3339(),
            following,
            followers,
            posts,
        });
    }

    Ok(Json(items))
}

/// GET /api/accounts/me
///
/// Returns the authenticated user's account info and linked accounts.
pub async fn get_my_account(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<AccountInfo>> {
    let user_id = crate::api::profile::viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| AppError::Auth("Login required".into()))?;

    let user = UserRow::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("user not found".into()))?;

    let linked = LinkedAccountRow::find_by_user_id(&state.db, user_id)
        .await
        .unwrap_or_default();

    let linked_accounts: Vec<LinkedAccountView> = linked
        .into_iter()
        .map(|a: LinkedAccountRow| LinkedAccountView {
            provider: a.provider,
            external_id: a.external_id,
            external_username: a.external_username,
            can_crosspost: a.access_token.is_some(),
        })
        .collect();

    let is_bytescape = user.user_type == "bytescape";

    let pds_endpoint = match user.did.as_deref() {
        Some(did) if !is_bytescape => AppviewDidHandleRow::find_by_did(&state.db, did)
            .await
            .ok()
            .flatten()
            .and_then(|r| r.pds_endpoint)
            .or_else(|| Some("bsky.social".to_string())),
        _ => None,
    };

    let invite_code = if is_bytescape {
        sqlx::query_as::<_, InviteCodeRow>(
            "SELECT * FROM invite_codes WHERE created_by = $1 ORDER BY created_at DESC LIMIT 1",
        )
        .bind(user_id)
        .fetch_optional(&state.db)
        .await?
        .map(|c| InviteCodeView {
            code: c.code,
            max_uses: c.max_uses,
            use_count: c.use_count,
            remaining: (c.max_uses - c.use_count).max(0),
            is_active: c.is_active,
        })
    } else {
        None
    };

    let signing_key_fingerprint = if is_bytescape {
        PdsAccountRow::find_by_user_id(&state.db, user_id)
            .await?
            .map(|p| p.signing_key_public)
    } else {
        None
    };

    Ok(Json(AccountInfo {
        id: user.id.to_string(),
        handle: user.username,
        did: user.did,
        user_type: user.user_type,
        email: user.email,
        email_verified: user.status == "active",
        display_name: user.display_name,
        avatar_url: user.avatar_url,
        linked_accounts,
        created_at: user.created_at.to_rfc3339(),
        pds_endpoint,
        invite_code,
        signing_key_fingerprint,
    }))
}

// ── Password change (Bytescape-hosted only) ─────────────────────────

#[derive(Debug, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Serialize)]
pub struct ChangePasswordResponse {
    pub message: String,
}

/// PATCH /api/accounts/password
///
/// Verifies the current password (Argon2) and stores a fresh hash for the
/// new password. Only Bytescape-hosted accounts have a password (AD-01b).
pub async fn change_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ChangePasswordRequest>,
) -> AppResult<Json<ChangePasswordResponse>> {
    let user_id = crate::api::profile::viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| AppError::Auth("Login required".into()))?;

    let user = UserRow::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("user not found".into()))?;

    if user.user_type != "bytescape" {
        return Err(AppError::BadRequest(
            "This account uses Bluesky sign-in and has no Bytescape password".into(),
        ));
    }

    let current_hash = user
        .password_hash
        .as_deref()
        .ok_or_else(|| AppError::BadRequest("no password set for this account".into()))?;

    if !verify_password(&req.current_password, current_hash) {
        return Err(AppError::Auth("current password is incorrect".into()));
    }

    if req.new_password.chars().count() < 8 {
        return Err(AppError::BadRequest(
            "password must be at least 8 characters".into(),
        ));
    }

    let new_hash = hash_password(&req.new_password)
        .map_err(|e| AppError::Internal(format!("failed to hash password: {e}")))?;

    UserRow::set_password_hash(&state.db, user_id, &new_hash).await?;

    Ok(Json(ChangePasswordResponse {
        message: "Password updated".into(),
    }))
}

// ── Bluesky unlink (cross-post disable, FR-14) ───────────────────────

/// DELETE /api/accounts/link/bluesky
///
/// Removes the linked Bluesky OAuth account for a Bytescape-hosted user,
/// disabling cross-posting. Past cross-posted content is left intact (OQ-3).
pub async fn unlink_bluesky(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<serde_json::Value>> {
    let user_id = crate::api::profile::viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| AppError::Auth("Login required".into()))?;

    let result = sqlx::query("DELETE FROM linked_accounts WHERE user_id = $1 AND provider = 'bluesky'")
        .bind(user_id)
        .execute(&state.db)
        .await?;

    Ok(Json(serde_json::json!({
        "unlinked": result.rows_affected() > 0,
    })))
}

// ── Data export (GDPR, FR-30) ────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct ExportProfile {
    pub handle: String,
    pub display_name: Option<String>,
    pub email: Option<String>,
    pub did: Option<String>,
    pub user_type: String,
    pub bio: Option<String>,
    pub avatar_url: Option<String>,
    pub header_url: Option<String>,
    pub location: Option<String>,
    pub website: Option<String>,
    pub pronouns: Option<String>,
    pub birthday: Option<String>,
    pub interests: Option<Vec<String>>,
    pub widget_layout: Option<serde_json::Value>,
    pub widget_themes: Option<serde_json::Value>,
    pub custom_profile_fields: Option<serde_json::Value>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ExportPost {
    uri: String,
    text: String,
    created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ExportArchivePost {
    uri: String,
    source_platform: String,
    content_text: Option<String>,
    media_urls: Option<Vec<String>>,
    original_ts: Option<chrono::DateTime<chrono::Utc>>,
    original_url: Option<String>,
    created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ExportFollow {
    subject_did: String,
    created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ExportLike {
    subject_uri: String,
    created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ExportImportSession {
    source: String,
    status: String,
    total_posts: i32,
    imported_posts: i32,
    skipped_posts: i32,
    media_count: i32,
    error_count: i32,
    contacts_count: i32,
    started_at: chrono::DateTime<chrono::Utc>,
    completed_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Serialize)]
pub struct ExportCounts {
    pub events: i64,
    pub event_rsvps: i64,
}

#[derive(Debug, Serialize)]
pub struct AccountExport {
    pub exported_at: String,
    pub profile: ExportProfile,
    pub linked_accounts: Vec<LinkedAccountView>,
    pub posts: Vec<ExportPost>,
    pub archive_posts: Vec<ExportArchivePost>,
    pub follows: Vec<ExportFollow>,
    pub likes: Vec<ExportLike>,
    pub import_sessions: Vec<ExportImportSession>,
    pub counts: ExportCounts,
}

/// GET /api/accounts/export
///
/// Returns a machine-readable JSON snapshot of the authenticated user's data
/// (GDPR export): profile, linked accounts, posts, imported archives, follows,
/// likes, and import history. The frontend turns this into a downloadable
/// file. Passwords, tokens, and signing keys are never included.
pub async fn export_data(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> AppResult<Json<AccountExport>> {
    let user_id = crate::api::profile::viewer_id_from_headers(&state, &headers)
        .ok_or_else(|| AppError::Auth("Login required".into()))?;

    let user = UserRow::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("user not found".into()))?;

    let did = user.did.clone().unwrap_or_default();

    // Linked accounts (tokens excluded — only provider identity is exported).
    let linked = LinkedAccountRow::find_by_user_id(&state.db, user_id)
        .await
        .unwrap_or_default();
    let linked_accounts: Vec<LinkedAccountView> = linked
        .into_iter()
        .map(|a: LinkedAccountRow| LinkedAccountView {
            provider: a.provider,
            external_id: a.external_id,
            external_username: a.external_username,
            can_crosspost: a.access_token.is_some(),
        })
        .collect();

    let profile = ExportProfile {
        handle: user.username.clone(),
        display_name: user.display_name.clone(),
        email: user.email.clone(),
        did: user.did.clone(),
        user_type: user.user_type.clone(),
        bio: user.bio.clone(),
        avatar_url: user.avatar_url.clone(),
        header_url: user.header_url.clone(),
        location: user.location.clone(),
        website: user.website.clone(),
        pronouns: user.pronouns.clone(),
        birthday: user.birthday.clone(),
        interests: user.interests.clone(),
        widget_layout: user.widget_layout.clone(),
        widget_themes: user.widget_themes.clone(),
        custom_profile_fields: user.custom_profile_fields.clone(),
        created_at: user.created_at,
    };

    let posts: Vec<ExportPost> = if did.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT uri, text, created_at FROM appview_posts WHERE author_did = $1 ORDER BY created_at DESC LIMIT 1000",
        )
        .bind(&did)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default()
    };

    let archive_posts: Vec<ExportArchivePost> = if did.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT uri, source_platform, content_text, media_urls, original_ts, original_url, created_at \
             FROM archive_posts WHERE author_did = $1 ORDER BY created_at DESC LIMIT 1000",
        )
        .bind(&did)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default()
    };

    let follows: Vec<ExportFollow> = if did.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT subject_did, created_at FROM appview_follows WHERE actor_did = $1 ORDER BY created_at DESC LIMIT 1000",
        )
        .bind(&did)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default()
    };

    let likes: Vec<ExportLike> = if did.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT subject_uri, created_at FROM appview_likes WHERE actor_did = $1 ORDER BY created_at DESC LIMIT 1000",
        )
        .bind(&did)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default()
    };

    let import_sessions: Vec<ExportImportSession> = if did.is_empty() {
        Vec::new()
    } else {
        sqlx::query_as(
            "SELECT source, status, total_posts, imported_posts, skipped_posts, media_count, error_count, contacts_count, started_at, completed_at \
             FROM import_sessions WHERE user_did = $1 ORDER BY started_at DESC",
        )
        .bind(&did)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default()
    };

    let (events, event_rsvps) = if did.is_empty() {
        (0i64, 0i64)
    } else {
        let events: i64 = sqlx::query_scalar("SELECT count(*) FROM events WHERE author_did = $1")
            .bind(&did)
            .fetch_one(&state.db)
            .await
            .unwrap_or(0);
        let rsvps: i64 = sqlx::query_scalar("SELECT count(*) FROM event_rsvps WHERE actor_did = $1")
            .bind(&did)
            .fetch_one(&state.db)
            .await
            .unwrap_or(0);
        (events, rsvps)
    };

    Ok(Json(AccountExport {
        exported_at: chrono::Utc::now().to_rfc3339(),
        profile,
        linked_accounts,
        posts,
        archive_posts,
        follows,
        likes,
        import_sessions,
        counts: ExportCounts { events, event_rsvps },
    }))
}
