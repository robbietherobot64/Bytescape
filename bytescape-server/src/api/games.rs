//! Games directory API (FR-18, BYTES-64).
//!
//! Bytescape is a discovery portal, not a game platform: the directory lists
//! AT Protocol games users can log into with their Bluesky identity, and each
//! entry links out to the game's own site. No game code is hosted here.
//!
//! Endpoints:
//!   GET /api/games          — directory listing (featured first)
//!   GET /api/games/categories — distinct directory categories

use axum::extract::{Query, State};
use axum::Json;
use serde::Deserialize;

use crate::db::games::GameRow;
use crate::error::AppResult;
use crate::AppState;

#[derive(Debug, Deserialize)]
pub struct ListGamesParams {
    /// Optional category filter (e.g. "card", "rpg", "arcade").
    pub category: Option<String>,
}

/// GET /api/games — the games directory.
pub async fn list_games(
    State(state): State<AppState>,
    Query(params): Query<ListGamesParams>,
) -> AppResult<Json<serde_json::Value>> {
    let category = params
        .category
        .as_deref()
        .map(|c| c.trim())
        .filter(|c| !c.is_empty());
    let games = GameRow::list(&state.db, category).await?;
    let entries: Vec<serde_json::Value> = games
        .into_iter()
        .map(|g| {
            serde_json::json!({
                "id": g.id,
                "name": g.name,
                "description": g.description,
                "url": g.url,
                "logo_url": g.logo_url,
                "category": g.category,
                "featured": g.featured,
            })
        })
        .collect();

    Ok(Json(serde_json::json!({
        "games": entries,
        "count": entries.len(),
    })))
}

/// GET /api/games/categories — distinct categories in the directory.
pub async fn list_game_categories(State(state): State<AppState>) -> AppResult<Json<serde_json::Value>> {
    let categories = GameRow::categories(&state.db).await?;
    Ok(Json(serde_json::json!({ "categories": categories })))
}
