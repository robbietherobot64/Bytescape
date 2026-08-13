//! Bytescape server library — re-exports public modules for integration tests
//! and the binary.

pub mod api;
pub mod appview;
pub mod auth;
pub mod bluesky;
pub mod config;
pub mod db;
pub mod error;
pub mod pds;

/// Shared application state passed to all handlers.
#[derive(Clone)]
pub struct AppState {
    pub config: std::sync::Arc<config::AppConfig>,
    pub db: db::DbPool,
    /// In-memory DID ↔ handle cache for fast resolution.
    pub handle_cache: Option<std::sync::Arc<appview::handle_resolver::HandleCache>>,
    /// In-memory SSE progress hub for archive imports (FR-1).
    pub import_hub: std::sync::Arc<api::import::ImportProgressHub>,
}
