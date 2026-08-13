//! Accounts API (FR-27 / FR-14 support).
//!
//! `GET /api/accounts/me` — the authenticated user's identity plus their
//! linked accounts (Bluesky OAuth, the cross-post write path). The composer
//! uses `linked_accounts` to enable/disable the cross-post toggle (FR-14);
//! the Accounts screen spec (§4.1) defines this as the unified shape.

use axum::extract::State;
use axum::http::HeaderMap;
use axum::Json;
use serde::Serialize;

use crate::db::linked_accounts::LinkedAccountRow;
use crate::db::users::UserRow;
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
    }))
}
