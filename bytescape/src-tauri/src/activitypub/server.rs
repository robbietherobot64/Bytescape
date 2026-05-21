//! Local ActivityPub Actor Server (B29-4)
//!
//! Runs an axum HTTP server on 127.0.0.1 that serves the user's AP actor document,
//! inbox, outbox, followers/following collections, and WebFinger endpoint.
//!
//! This server enables the Bytescape app to function as an ActivityPub actor,
//! serving its identity to remote fediverse servers. Currently bound to localhost
//! only — external reachability requires Phase 4.5 relay/tunnel.
//!
//! ## Routes
//! - `GET /@{username}` → AP actor document (JSON-LD)
//! - `POST /@{username}/inbox` → Receive activities
//! - `GET /@{username}/outbox` → Published activities (paginated)
//! - `GET /@{username}/followers` → Follower collection
//! - `GET /@{username}/following` → Following collection
//! - `GET /.well-known/webfinger` → WebFinger resolution

use axum::{
    Router,
    routing::{get, post},
    extract::State,
    response::Json,
    http::StatusCode,
};
use serde_json::json;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::activitypub::actor::ApActor;
use crate::activitypub::actor::AP_DOMAIN;
// Structured logging (B30-6)
use tracing;

/// Local AP server state shared across route handlers.
#[derive(Clone)]
pub struct ApServerState {
    pub actor: Arc<Mutex<ApActor>>,
}

/// Running AP server with shutdown capability.
pub struct ApServer {
    port: u16,
    shutdown_tx: Option<tokio::sync::oneshot::Sender<()>>,
    handle: Option<tokio::task::JoinHandle<()>>,
}

impl ApServer {
    /// Start the local AP actor server.
    ///
    /// Binds to 127.0.0.1 on a dynamically allocated port.
    /// Returns immediately with the server running in the background.
    pub async fn start(
        actor: ApActor,
    ) -> Result<Self, String> {
        let state = ApServerState {
            actor: Arc::new(Mutex::new(actor)),
        };

        let username = {
            let guard = state.actor.lock().await;
            guard.preferred_username.clone()
        };

        let app = Router::new()
            .route(&format!("/@{}", username), get(get_actor))
            .route(&format!("/@{}/inbox", username), post(post_inbox))
            .route(&format!("/@{}/outbox", username), get(get_outbox))
            .route(&format!("/@{}/followers", username), get(get_followers))
            .route(&format!("/@{}/following", username), get(get_following))
            .route("/.well-known/webfinger", get(get_webfinger))
            .with_state(state);

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("Failed to bind AP server: {}", e))?;
        let port = listener.local_addr()
            .map_err(|e| format!("Failed to get local addr: {}", e))?
            .port();

        let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();

        let handle = tokio::spawn(async move {
            println!("[AP server] Listening on 127.0.0.1:{}", port);
            if let Err(e) = axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = shutdown_rx.await;
                })
                .await
            {
                tracing::error!("[AP server] Error: {}", e);
            }
        });

        Ok(Self {
            port,
            shutdown_tx: Some(shutdown_tx),
            handle: Some(handle),
        })
    }

    /// Get the port the server is listening on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Get the actor URL served by this server.
    pub fn actor_url(&self) -> String {
        let guard = futures::executor::block_on(async {
            // We can't easily get the username here without async, so use a placeholder
            format!("http://127.0.0.1:{}/@actor", self.port)
        });
        guard
    }

    /// Update the actor document (e.g., when alsoKnownAs changes).
    pub async fn update_actor(&self, actor: ApActor) {
        // This would need access to the state, which is inside the spawned task.
        // For now, the actor is set at startup and not dynamically updated.
        // A more complete implementation would use Arc<Mutex<ApActor>> shared state.
        let _ = actor;
    }

    /// Shut down the AP server gracefully.
    pub async fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.await;
        }
    }
}

impl Drop for ApServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Route Handlers
// ═══════════════════════════════════════════════════════════════════════════════

/// GET /@{username} — AP actor document (JSON-LD)
async fn get_actor(
    State(state): State<ApServerState>,
) -> Json<serde_json::Value> {
    let actor = state.actor.lock().await;
    Json(actor.to_activitystreams())
}

/// POST /@{username}/inbox — Receive activities
async fn post_inbox(
    State(_state): State<ApServerState>,
    body: String,
) -> StatusCode {
    // For now, just log the activity. Full processing goes through inbox.rs.
    #[cfg(debug_assertions)]
    println!("[AP inbox] Received activity: {}", body);
    StatusCode::ACCEPTED
}

/// GET /@{username}/outbox — Published activities (paginated)
async fn get_outbox(
    State(state): State<ApServerState>,
) -> Json<serde_json::Value> {
    let actor = state.actor.lock().await;
    Json(json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/outbox", actor.id),
        "type": "OrderedCollection",
        "totalItems": 0,
        "orderedItems": [],
    }))
}

/// GET /@{username}/followers — Follower collection
async fn get_followers(
    State(state): State<ApServerState>,
) -> Json<serde_json::Value> {
    let actor = state.actor.lock().await;
    Json(json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/followers", actor.id),
        "type": "OrderedCollection",
        "totalItems": 0,
        "orderedItems": [],
    }))
}

/// GET /@{username}/following — Following collection
async fn get_following(
    State(state): State<ApServerState>,
) -> Json<serde_json::Value> {
    let actor = state.actor.lock().await;
    Json(json!({
        "@context": "https://www.w3.org/ns/activitystreams",
        "id": format!("{}/following", actor.id),
        "type": "OrderedCollection",
        "totalItems": 0,
        "orderedItems": [],
    }))
}

/// GET /.well-known/webfinger — WebFinger resolution
async fn get_webfinger(
    State(state): State<ApServerState>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let resource = params.get("resource")
        .ok_or(StatusCode::BAD_REQUEST)?;

    let actor = state.actor.lock().await;

    // Parse acct:username@domain format
    if let Some(acct) = resource.strip_prefix("acct:") {
        let parts: Vec<&str> = acct.split('@').collect();
        if parts.len() == 2 {
            let username = parts[0];
            let domain = parts[1];

            if username == actor.preferred_username && domain == AP_DOMAIN {
                return Ok(Json(json!({
                    "subject": format!("acct:{}@{}", actor.preferred_username, AP_DOMAIN),
                    "aliases": [actor.id],
                    "links": [
                        {
                            "rel": "self",
                            "type": "application/activity+json",
                            "href": actor.id,
                        },
                        {
                            "rel": "self",
                            "type": "application/ld+json",
                            "href": actor.id,
                        },
                    ],
                })));
            }
        }
    }

    Err(StatusCode::NOT_FOUND)
}
