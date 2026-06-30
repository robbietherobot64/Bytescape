//! NodeInfo — FEP-f1d5 discovery endpoint.
//!
//! Two endpoints:
//! - `GET /.well-known/nodeinfo` — returns link to the NodeInfo document
//! - `GET /nodeinfo/2.0` — returns software info, user counts, post counts

use axum::extract::State;
use axum::Json;
use serde_json::json;
use crate::error::AppError;
use crate::AppState;
use crate::db;

/// GET /.well-known/nodeinfo
pub async fn well_known_nodeinfo(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, AppError> {
    let domain = &state.config.domain;
    Ok(Json(json!({
        "links": [{
            "rel": "http://nodeinfo.diaspora.software/ns/schema/2.0",
            "href": format!("https://{}/nodeinfo/2.0", domain),
        }]
    })))
}

/// GET /nodeinfo/2.0
pub async fn nodeinfo(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_count = db::users::UserRow::count(&state.db).await.unwrap_or(0);

    let post_count: i64 = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM posts")
        .fetch_one(&state.db)
        .await
        .unwrap_or(0);

    Ok(Json(json!({
        "version": "2.0",
        "software": {
            "name": "bytescape",
            "version": "0.1.0",
            "repository": "https://gitlab.com/patchworkers/bytescape",
        },
        "protocols": ["activitypub"],
        "services": {
            "inbound": [],
            "outbound": [],
        },
        "openRegistrations": true,
        "usage": {
            "users": {
                "total": user_count,
            },
            "localPosts": post_count,
        },
        "metadata": {
            "nodeName": "Bytescape",
            "nodeDescription": "A federated social network for the fediverse",
        },
    })))
}
