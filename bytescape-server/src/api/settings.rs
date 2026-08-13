//! Settings API — app-wide preferences (BYTES-54, FR-9 appearance surface).
//!
//! Every setting lives in the application database (AD-01b: identical for both
//! user classes — no PDS records, no extra OAuth scopes). This module covers
//! the Appearance category: preset theme (`users.theme`), the app-wide toggle
//! (`users.theme_app_wide`), and the sanitized custom CSS editor
//! (`users.custom_css`). Notification / privacy / accessibility categories are
//! separate stories (FR-25, FR-26) and add their own sections later.
//!
//! The authoritative custom-CSS sanitizer runs client-side at injection time
//! (`bytescape-frontend/src/lib/theme.ts`) — the injected stylesheet is always
//! rebuilt from an allowlist, so a hostile stored string is neutralized before
//! it reaches the DOM. This endpoint only applies write-boundary hygiene:
//! length cap + rejection of the most dangerous constructs (defense in depth).

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::api::profile::viewer_id_from_headers;
use crate::error::{AppError, AppResult};
use crate::AppState;

/// Hard cap for stored custom CSS (20k chars — generous for hand-written CSS).
pub const MAX_CUSTOM_CSS_CHARS: usize = 20_000;

/// The four preset theme ids (BYTES-54). `users.theme` stores a JSON object
/// shaped `{ name: <id>, ...cssVars }` (ProfileEditForm / settings save path).
pub const THEME_IDS: [&str; 4] = ["terminal", "1999", "xp", "modern"];

/// Substrings that are never allowed in stored custom CSS. The client-side
/// sanitizer is stricter (property/selector allowlist); this is the coarse
/// write-boundary check.
const BANNED_CSS_SUBSTRINGS: [&str; 5] = [
    "@import",
    "url(",
    "javascript:",
    "expression(",
    "<script",
];

/// Write-boundary hygiene for custom CSS (see module docs).
pub(crate) fn sanitize_custom_css(css: &str) -> AppResult<String> {
    if css.chars().count() > MAX_CUSTOM_CSS_CHARS {
        return Err(AppError::BadRequest(format!(
            "custom_css exceeds {MAX_CUSTOM_CSS_CHARS} characters"
        )));
    }
    let lower = css.to_lowercase();
    for bad in BANNED_CSS_SUBSTRINGS {
        if lower.contains(bad) {
            return Err(AppError::BadRequest(format!(
                "custom_css contains disallowed construct: {bad}"
            )));
        }
    }
    Ok(css.to_string())
}

/// Validate a `users.theme` JSON value against the preset ids.
/// Accepts `{ "name": "terminal", ...vars }` or a bare string id.
fn validate_theme(theme: &serde_json::Value) -> AppResult<()> {
    let id = match theme {
        serde_json::Value::String(s) => s.as_str(),
        serde_json::Value::Object(map) => map
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or_default(),
        _ => "",
    };
    if THEME_IDS.contains(&id) {
        Ok(())
    } else {
        Err(AppError::BadRequest(format!(
            "unknown theme '{id}' — expected one of: {}",
            THEME_IDS.join(", ")
        )))
    }
}

// ── Response shape ──────────────────────────────────────────────────

#[derive(Debug, Serialize)]
pub struct SettingsResponse {
    pub theme: Option<serde_json::Value>,
    pub theme_app_wide: bool,
    pub custom_css: Option<String>,
    pub widget_themes: Option<serde_json::Value>,
}

async fn load_settings(state: &AppState, viewer_id: uuid::Uuid) -> AppResult<SettingsResponse> {
    let row = sqlx::query_as::<_, (Option<serde_json::Value>, bool, Option<String>, Option<serde_json::Value>)>(
        "SELECT theme, theme_app_wide, custom_css, widget_themes
         FROM users WHERE id = $1",
    )
    .bind(viewer_id)
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(|| AppError::NotFound("User not found".into()))?;

    Ok(SettingsResponse {
        theme: row.0,
        theme_app_wide: row.1,
        custom_css: row.2,
        widget_themes: row.3,
    })
}

/// Serde deserializer for the tri-state `custom_css` field:
///   missing → `None`         (keep existing)
///   null    → `Some(None)`   (explicit clear)
///   "str"   → `Some(Some(s))`
/// `Option<Option<String>>` alone cannot distinguish JSON null from a missing
/// field with the current serde_json (both map to `None`), so the field uses
/// `#[serde(default, deserialize_with = ...)]` with this visitor.
pub(crate) fn deserialize_custom_css<'de, D>(
    deserializer: D,
) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct TriOptionVisitor;

    impl<'de> serde::de::Visitor<'de> for TriOptionVisitor {
        type Value = Option<Option<String>>;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a string or null")
        }

        fn visit_none<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(Some(None))
        }

        fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(Some(None))
        }

        fn visit_some<D: serde::Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> Result<Self::Value, D::Error> {
            Ok(Some(Some(String::deserialize(deserializer)?)))
        }

        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(Some(Some(v.to_string())))
        }

        fn visit_string<E: serde::de::Error>(self, v: String) -> Result<Self::Value, E> {
            Ok(Some(Some(v)))
        }
    }

    deserializer.deserialize_option(TriOptionVisitor)
}

// ── GET /api/settings ───────────────────────────────────────────────

pub async fn get_settings(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> AppResult<Json<SettingsResponse>> {
    let Some(viewer_id) = viewer_id_from_headers(&state, &headers) else {
        return Err(AppError::Auth("Not authenticated".into()));
    };
    Ok(Json(load_settings(&state, viewer_id).await?))
}

// ── PATCH /api/settings/appearance ──────────────────────────────────

#[derive(Debug, Deserialize, Default)]
pub struct AppearanceUpdate {
    pub theme: Option<serde_json::Value>,
    pub theme_app_wide: Option<bool>,
    /// `None` = field absent (keep existing); `Some(None)` = explicit null
    /// (clear); `Some(Some(s))` = new value.
    #[serde(default, deserialize_with = "deserialize_custom_css")]
    pub custom_css: Option<Option<String>>,
}

pub async fn update_appearance(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    Json(req): Json<AppearanceUpdate>,
) -> AppResult<Json<SettingsResponse>> {
    let Some(viewer_id) = viewer_id_from_headers(&state, &headers) else {
        return Err(AppError::Auth("Not authenticated".into()));
    };

    if let Some(theme) = &req.theme {
        validate_theme(theme)?;
    }

    // Resolve the triple-state custom_css: absent → keep; null/empty → clear;
    // string → sanitized value. `css_set` drives a CASE so an explicit clear
    // can write NULL (COALESCE alone cannot distinguish absent from clear).
    let (css_set, css_value) = match req.custom_css {
        None => (false, None),
        Some(None) => (true, None),
        Some(Some(raw)) => {
            let cleaned = sanitize_custom_css(&raw)?;
            let value = if cleaned.trim().is_empty() {
                None
            } else {
                Some(cleaned)
            };
            (true, value)
        }
    };

    sqlx::query(
        "UPDATE users SET
            theme = COALESCE($2, theme),
            theme_app_wide = COALESCE($3, theme_app_wide),
            custom_css = CASE WHEN $4 THEN $5 ELSE custom_css END,
            updated_at = NOW()
         WHERE id = $1",
    )
    .bind(viewer_id)
    .bind(&req.theme)
    .bind(req.theme_app_wide)
    .bind(css_set)
    .bind(&css_value)
    .execute(&state.db)
    .await?;

    Ok(Json(load_settings(&state, viewer_id).await?))
}
