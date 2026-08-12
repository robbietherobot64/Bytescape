pub mod auth;
pub mod did_doc;
pub mod feed;

use axum::Router;
use crate::AppState;

/// Mount API routes onto the given router.
pub fn routes(router: Router<AppState>) -> Router<AppState> {
    router
        // AT Protocol DID document resolution
        .route("/{handle}/.well-known/did.json", axum::routing::get(did_doc::get_did_document))
        // Account creation for native Bytescape users
        .route("/api/accounts", axum::routing::post(did_doc::create_account))
        // Bluesky OAuth sign-in (DPoP + PKCE)
        .route("/api/auth/bluesky/authorize", axum::routing::get(auth::bluesky_authorize))
        .route("/api/auth/bluesky/callback", axum::routing::get(auth::bluesky_callback))
        // Session management
        .route("/api/auth/refresh", axum::routing::post(auth::refresh_session))
        .route("/api/auth/me", axum::routing::get(auth::get_current_user))
        // OAuth client metadata (required for AT Protocol OAuth)
        .route("/oauth/client-metadata.json", axum::routing::get(auth::client_metadata))
        // AppView record query endpoints
        .route(
            "/xrpc/com.bytescape.appview.listRecords",
            axum::routing::get(crate::appview::record_query::list_records),
        )
        .route(
            "/xrpc/com.bytescape.appview.countRecords",
            axum::routing::get(crate::appview::record_query::count_records),
        )
        // Feed API endpoints (v2 frontend)
        .route("/api/feed", axum::routing::get(feed::get_feed))
        .route("/api/feed/friends", axum::routing::get(feed::get_friends))
        .route("/api/feed/search", axum::routing::get(feed::search_sources))
        .route("/api/feed/like", axum::routing::post(feed::like_post))
        .route("/api/feed/like/delete", axum::routing::delete(feed::unlike_post))
        .route("/api/feed/post", axum::routing::post(feed::create_post))
        .route("/api/feed/post", axum::routing::delete(feed::delete_post))
        .route("/api/feed/sources", axum::routing::post(feed::add_source))
        .route("/api/feed/sources", axum::routing::delete(feed::remove_source))
}
