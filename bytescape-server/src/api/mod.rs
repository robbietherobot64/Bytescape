pub mod did_doc;

use axum::Router;
use crate::AppState;

/// Mount API routes onto the given router.
pub fn routes(router: Router<AppState>) -> Router<AppState> {
    router
        // AT Protocol DID document resolution
        .route("/{handle}/.well-known/did.json", axum::routing::get(did_doc::get_did_document))
        // Account creation for native Bytescape users
        .route("/api/accounts", axum::routing::post(did_doc::create_account))
        // AppView record query endpoints
        .route(
            "/xrpc/com.bytescape.appview.listRecords",
            axum::routing::get(crate::appview::record_query::list_records),
        )
        .route(
            "/xrpc/com.bytescape.appview.countRecords",
            axum::routing::get(crate::appview::record_query::count_records),
        )
}
