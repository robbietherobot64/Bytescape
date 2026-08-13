//! DID ↔ handle resolution (BYTES-49).
//!
//! Per AD-02 the AppView keeps a `appview_did_handle` cache covering ALL
//! DIDs in the network. This module owns that cache:
//!
//! - The firehose consumer seeds it from `com.atproto.identity` and
//!   `app.bsky.actor.profile` records (handles), and from the DID document
//!   service endpoint (`pds_endpoint`) when present.
//! - Native signup seeds it for Bytescape-hosted identities.
//! - On cache miss the resolver falls back to the AT Protocol directory
//!   (`https://plc.directory` for `did:plc`, the did:web location for
//!   `did:web`), caching the result so repeated lookups are local.
//!
//! Handles are stored lowercased; lookups normalize case-insensitively.
//!
//! XRPC surface (BYTES-49 acceptance):
//! - `GET /xrpc/com.bytescape.appview.resolveDid?handle=…` → `{"did": …}`
//! - `GET /xrpc/com.bytescape.appview.resolveHandle?did=…` → `{"handle": …}`

use std::time::Duration;

use axum::extract::{Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use crate::db::appview::AppviewDidHandleRow;
use crate::error::{AppError, AppResult};
use crate::AppState;

/// Timeout for directory fallback lookups.
const DIRECTORY_TIMEOUT: Duration = Duration::from_secs(5);

/// In-memory DID ↔ handle cache. Backs the `AppState.handle_cache` fast path
/// for hot lookups; the source of truth remains `appview_did_handle`.
pub struct HandleCache {
    inner: std::sync::Mutex<std::collections::HashMap<String, String>>,
}

impl HandleCache {
    pub fn new() -> Self {
        Self {
            inner: std::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    pub fn get(&self, key: &str) -> Option<String> {
        self.inner
            .lock()
            .expect("handle cache poisoned")
            .get(key)
            .cloned()
    }

    pub fn insert(&self, key: String, value: String) {
        self.inner
            .lock()
            .expect("handle cache poisoned")
            .insert(key, value);
    }
}

/// Build the shared handle cache used by `AppState`.
pub fn new_cache() -> std::sync::Arc<HandleCache> {
    std::sync::Arc::new(HandleCache::new())
}

/// Upsert a (did, handle) mapping into the cache. `pds_endpoint` may be
/// absent; existing cache rows keep their endpoint then (COALESCE in SQL).
pub async fn upsert<'e, E>(
    executor: E,
    did: &str,
    handle: &str,
    pds_endpoint: Option<&str>,
) -> AppResult<()>
where
    E: sqlx::PgExecutor<'e>,
{
    AppviewDidHandleRow::upsert(executor, did, &handle.to_lowercase(), pds_endpoint)
        .await
        .map_err(AppError::Database)
}

/// Resolve a DID to its handle.
///
/// 1. Local cache (`appview_did_handle`).
/// 2. Fallback: fetch the DID document from the directory/well-known URL and
///    cache the discovered handle.
pub async fn resolve_handle(pool: &PgPool, did: &str) -> AppResult<String> {
    if let Some(row) = AppviewDidHandleRow::find_by_did(pool, did)
        .await
        .map_err(AppError::Database)?
    {
        return Ok(row.handle);
    }

    match fetch_did_document(did).await {
        Ok(Some((handle, pds_endpoint))) => {
            // Cache miss filled: index for future lookups. Failure to cache
            // is not fatal — the lookup itself succeeded.
            if let Err(e) = upsert(pool, did, &handle, pds_endpoint.as_deref()).await {
                tracing::warn!(error = %e, did = %did, "failed to cache DID → handle");
            }
            Ok(handle)
        }
        Ok(None) => Err(AppError::NotFound(format!("could not resolve handle for {did}"))),
        Err(e) => Err(e),
    }
}

/// Resolve a handle to its DID.
///
/// 1. Local cache (`appview_did_handle`).
/// 2. Fallback: AT Protocol handle resolution (`https://api.bsky.app`).
pub async fn resolve_did(pool: &PgPool, handle: &str) -> AppResult<String> {
    let handle = handle.trim_start_matches('@').to_lowercase();

    if let Some(row) = AppviewDidHandleRow::find_by_handle(pool, &handle)
        .await
        .map_err(AppError::Database)?
    {
        return Ok(row.did);
    }

    match fetch_directory_did(&handle).await {
        Ok(Some(did)) => {
            if let Err(e) = upsert(pool, &did, &handle, None).await {
                tracing::warn!(error = %e, handle = %handle, "failed to cache handle → DID");
            }
            Ok(did)
        }
        Ok(None) => Err(AppError::NotFound(format!("could not resolve DID for {handle}"))),
        Err(e) => Err(e),
    }
}

// ── XRPC endpoints ─────────────────────────────────────────────────────────

/// Query parameters for resolveDid.
#[derive(Debug, Deserialize)]
pub struct ResolveDidParams {
    pub handle: String,
}

/// Response for resolveDid.
#[derive(Debug, Serialize)]
pub struct ResolveDidResponse {
    pub did: String,
}

/// Query parameters for resolveHandle.
#[derive(Debug, Deserialize)]
pub struct ResolveHandleParams {
    pub did: String,
}

/// Response for resolveHandle.
#[derive(Debug, Serialize)]
pub struct ResolveHandleResponse {
    pub handle: String,
}

/// GET /xrpc/com.bytescape.appview.resolveDid
///
/// Resolves a handle to its DID (BYTES-49 acceptance). Uses the local
/// `appview_did_handle` cache first, then falls back to the AT Protocol
/// directory. Returns 404 for unresolvable handles.
pub async fn resolve_did_xrpc(
    State(state): State<AppState>,
    Query(params): Query<ResolveDidParams>,
) -> AppResult<Json<ResolveDidResponse>> {
    let did = resolve_did(&state.db, &params.handle).await?;
    Ok(Json(ResolveDidResponse { did }))
}

/// GET /xrpc/com.bytescape.appview.resolveHandle
///
/// Resolves a DID to its handle (BYTES-49 acceptance). Uses the local
/// `appview_did_handle` cache first, then falls back to the DID document
/// location (PLC directory for `did:plc`, well-known URL for `did:web`).
/// Returns 404 for unresolvable DIDs.
pub async fn resolve_handle_xrpc(
    State(state): State<AppState>,
    Query(params): Query<ResolveHandleParams>,
) -> AppResult<Json<ResolveHandleResponse>> {
    let handle = resolve_handle(&state.db, &params.did).await?;
    Ok(Json(ResolveHandleResponse { handle }))
}

/// Query parameters for resolveHandles (batch DID → handle).
#[derive(Debug, Deserialize)]
pub struct ResolveHandlesParams {
    /// Comma-separated DIDs.
    pub dids: String,
}

/// One entry in a batch resolution response.
#[derive(Debug, Serialize)]
pub struct HandleEntry {
    pub did: String,
    pub handle: Option<String>,
}

/// Response for resolveHandles.
#[derive(Debug, Serialize)]
pub struct ResolveHandlesResponse {
    pub handles: Vec<HandleEntry>,
}

/// GET /xrpc/com.bytescape.appview.resolveHandles
///
/// Batch-resolves a comma-separated list of DIDs to handles. Unresolvable DIDs
/// yield a null handle rather than failing the whole batch.
pub async fn resolve_handles(
    State(state): State<AppState>,
    Query(params): Query<ResolveHandlesParams>,
) -> AppResult<Json<ResolveHandlesResponse>> {
    let dids: Vec<String> = params
        .dids
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();

    let mut handles = Vec::with_capacity(dids.len());
    for did in dids {
        let handle = resolve_handle(&state.db, &did).await.ok();
        handles.push(HandleEntry { did, handle });
    }
    Ok(Json(ResolveHandlesResponse { handles }))
}

// ── Directory fallbacks ────────────────────────────────────────────────────

/// Fetch the DID document for a DID and extract (handle, pds_endpoint).
async fn fetch_did_document(did: &str) -> AppResult<Option<(String, Option<String>)>> {
    let url = match did_document_url(did) {
        Some(url) => url,
        None => return Ok(None),
    };

    let response = reqwest::Client::builder()
        .timeout(DIRECTORY_TIMEOUT)
        .build()
        .map_err(|e| AppError::Internal(format!("failed to build HTTP client: {e}")))?
        .get(&url)
        .send()
        .await;

    let body = match response {
        Ok(resp) if resp.status().is_success() => resp.text().await.ok(),
        _ => None,
    };
    let Some(body) = body else {
        return Ok(None);
    };
    let doc: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };

    let handle = did_document_handle(&doc).unwrap_or_else(|| did.to_string());
    let pds_endpoint = did_document_pds_endpoint(&doc);
    Ok(Some((handle, pds_endpoint)))
}

/// URL of the DID document for `did`:
/// - `did:plc` → PLC directory
/// - `did:web` → https://<host>/.well-known/did.json
fn did_document_url(did: &str) -> Option<String> {
    if let Some(plc) = did.strip_prefix("did:plc:") {
        return Some(format!("https://plc.directory/{plc}"));
    }
    if let Some(web) = did.strip_prefix("did:web:") {
        // did:web may carry an optional path; only the host part is used for
        // the well-known location (per the did:web spec).
        let host = web.split('/').next().unwrap_or(web);
        return Some(format!("https://{host}/.well-known/did.json"));
    }
    None
}

/// Extract the handle from a DID document. Standard DID documents carry no
/// handle — the AT Protocol convention puts it on the `atproto` service or
/// in the `alsoKnownAs` array (e.g. `at://handle`).
fn did_document_handle(doc: &serde_json::Value) -> Option<String> {
    // alsoKnownAs: ["at://alice.bsky.social", ...]
    if let Some(aka) = doc.get("alsoKnownAs").and_then(serde_json::Value::as_array) {
        for entry in aka {
            if let Some(handle) = entry
                .as_str()
                .and_then(|s| s.strip_prefix("at://"))
                .filter(|h| !h.is_empty() && !h.contains('/'))
            {
                return Some(handle.to_lowercase());
            }
        }
    }
    // Service with id ending in #atproto — its serviceEndpoint is the PDS
    // URL, not the handle; nothing else to extract, so fall through.
    let _ = doc;
    None
}

/// Extract the PDS endpoint from a DID document (the `#atproto` service).
fn did_document_pds_endpoint(doc: &serde_json::Value) -> Option<String> {
    let services = doc.get("service").and_then(serde_json::Value::as_array)?;
    for svc in services {
        let id = svc.get("id").and_then(serde_json::Value::as_str).unwrap_or("");
        let is_pds = id.ends_with("#atproto") || svc.get("type").and_then(serde_json::Value::as_str) == Some("AtprotoPersonalDataServer");
        if is_pds {
            return svc
                .get("serviceEndpoint")
                .and_then(serde_json::Value::as_str)
                .map(|s| s.trim_end_matches('/').to_string());
        }
    }
    None
}

/// Resolve a handle through the AT Protocol directory (`api.bsky.app`).
async fn fetch_directory_did(handle: &str) -> AppResult<Option<String>> {
    let url = format!(
        "https://api.bsky.app/xrpc/com.atproto.identity.resolveHandle?handle={}",
        urlencoding::encode(handle)
    );
    let response = reqwest::Client::builder()
        .timeout(DIRECTORY_TIMEOUT)
        .build()
        .map_err(|e| AppError::Internal(format!("failed to build HTTP client: {e}")))?
        .get(&url)
        .send()
        .await;

    let body = match response {
        Ok(resp) if resp.status().is_success() => resp.text().await.ok(),
        _ => None,
    };
    let Some(body) = body else {
        return Ok(None);
    };
    let parsed: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(_) => return Ok(None),
    };
    Ok(parsed
        .get("did")
        .and_then(serde_json::Value::as_str)
        .map(|s| s.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_did_document_url() {
        assert_eq!(
            did_document_url("did:plc:abc123def"),
            Some("https://plc.directory/abc123def".into())
        );
        assert_eq!(
            did_document_url("did:web:alice.bytescape.social"),
            Some("https://alice.bytescape.social/.well-known/did.json".into())
        );
        assert_eq!(did_document_url("did:key:zabc"), None);
    }

    #[test]
    fn test_did_document_handle_from_also_known_as() {
        let doc = serde_json::json!({
            "alsoKnownAs": ["at://alice.bsky.social", "https://bsky.app/profile/alice.bsky.social"]
        });
        assert_eq!(did_document_handle(&doc), Some("alice.bsky.social".into()));
    }

    #[test]
    fn test_did_document_handle_missing() {
        let doc = serde_json::json!({"id": "did:plc:abc"});
        assert_eq!(did_document_handle(&doc), None);
    }

    #[test]
    fn test_did_document_pds_endpoint() {
        let doc = serde_json::json!({
            "service": [
                {
                    "id": "did:plc:abc#atproto",
                    "type": "AtprotoPersonalDataServer",
                    "serviceEndpoint": "https://bsky.social"
                }
            ]
        });
        assert_eq!(
            did_document_pds_endpoint(&doc),
            Some("https://bsky.social".into())
        );
    }

    #[test]
    fn test_did_document_pds_endpoint_none() {
        let doc = serde_json::json!({"service": []});
        assert_eq!(did_document_pds_endpoint(&doc), None);
    }
}
