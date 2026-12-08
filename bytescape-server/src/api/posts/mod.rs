//! API — Post composer routes.
//!
//! POST /api/posts/create    — Create a new post with optional cross-posting
//! POST /api/media/upload    — Upload media file (image or video)

mod create;
pub(crate) mod delete;
mod media;
mod repost;

use axum::{
    extract::DefaultBodyLimit,
    http::HeaderMap,
    routing::{delete, post},
    Router,
};
use serde::Serialize;
use uuid::Uuid;

use crate::error::AppError;
use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/posts/create", post(create::create_post_handler))
        .route("/api/posts/repost", post(repost::repost_handler))
        .route("/api/media/upload", post(media::media_upload_handler))
        // Catch-all `{*post_id}`: the delete id is a post's canonical id in
        // either form — the posts-table UUID or the post's record URI. URIs
        // arrive percent-encoded (single segment) from the web app and as a
        // raw multi-segment `at://…` path (owner's curl form); the handler
        // resolves both to the same local post (see delete.rs).
        .route("/api/posts/{*post_id}", delete(delete::delete_post_handler))
        .layer(DefaultBodyLimit::max(100 * 1024 * 1024)) // Allow up to 100MB uploads
}

pub(crate) fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, AppError> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;

    let claims = crate::auth::validate_token(auth, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

/// The home instance recorded at Mastodon link time (`metadata.instance`).
/// M-linked users post AND delete through their home instance (design.md
/// Decision 1). Local to the posts module so the cross-post paths need not
/// reach across into `feed`.
pub(super) fn mastodon_home_instance(
    acct: &crate::db::accounts::LinkedAccountRow,
) -> Result<String, AppError> {
    acct.metadata
        .get("instance")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| AppError::BadRequest("the Mastodon link has no home instance recorded".into()))
}

#[derive(Serialize)]
pub(super) struct CrossPostResult {
    pub platform: String,
    pub ok: bool,
    pub url: Option<String>,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use axum::{body::Body, extract::Path, http::Request, http::StatusCode, routing::delete, Router};
    use tower::ServiceExt;

    /// The delete id is a post's canonical id in either form and arrives in
    /// three wire shapes: a bare posts-table UUID, a percent-encoded record
    /// URI (what the web app sends via `encodeURIComponent`), and a raw
    /// multi-segment `at://…` path (the owner's curl form). All three must
    /// reach `delete_post_handler`'s `Path` extractor with the id intact —
    /// the pre-fix `{id}` route 404'd at the router on the raw form.
    #[tokio::test]
    async fn post_delete_route_captures_every_id_shape() {
        let app: Router = Router::new().route(
            "/api/posts/{*post_id}",
            delete(|Path(id): Path<String>| async move { id }),
        );
        let uuid = "550e8400-e29b-41d4-a716-446655440000";
        let raw = "at://did:plc:a/app.bsky.feed.post/3n2kk77limp6u";
        let cases = [
            (format!("/api/posts/{uuid}"), uuid.to_string()),
            (
                format!("/api/posts/{}", urlencoding::encode(raw)),
                raw.to_string(),
            ),
            (format!("/api/posts/{raw}"), raw.to_string()),
        ];
        for (target, want) in cases {
            let resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("DELETE")
                        .uri(&target)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::OK, "{target} must reach the handler");
            let body = axum::body::to_bytes(resp.into_body(), usize::MAX).await.unwrap();
            assert_eq!(String::from_utf8_lossy(&body), want, "{target} decoded id");
        }
    }
}
