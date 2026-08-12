//! Record query endpoints for the AppView.
//!
//! Provides collection-scoped record listing and counting — the primitive
//! that cross-lexicon vault/events/marketplace/groups queries (BYTES-49)
//! will build on.

use axum::extract::{Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::db::pds::PdsIndexedRecordRow;
use crate::error::{AppResult};
use crate::AppState;

/// Query parameters for listRecords.
#[derive(Debug, Deserialize)]
pub struct ListRecordsParams {
    pub did: String,
    pub collection: String,
    pub cursor: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: i64,
}

fn default_limit() -> i64 {
    50
}

/// Response for listRecords.
#[derive(Debug, Serialize)]
pub struct ListRecordsResponse {
    pub records: Vec<RecordEntry>,
    pub cursor: Option<String>,
}

/// A single record in the list response.
#[derive(Debug, Serialize)]
pub struct RecordEntry {
    pub uri: String,
    pub cid: String,
    pub value: serde_json::Value,
    pub rev: String,
    pub indexed_at: String,
}

/// Query parameters for countRecords.
#[derive(Debug, Deserialize)]
pub struct CountRecordsParams {
    pub did: String,
    pub collection: String,
}

/// Response for countRecords.
#[derive(Debug, Serialize)]
pub struct CountRecordsResponse {
    pub count: i64,
}

/// GET /xrpc/com.bytescape.appview.listRecords
///
/// Lists records for a (did, collection) pair with cursor-based pagination.
/// Returns records in reverse rkey order (newest first, since TIDs sort
/// lexicographically by creation time).
pub async fn list_records(
    State(state): State<AppState>,
    Query(params): Query<ListRecordsParams>,
) -> AppResult<Json<ListRecordsResponse>> {
    let limit = params.limit.clamp(1, 100);

    let rows = PdsIndexedRecordRow::list_by_did_collection(
        &state.db,
        &params.did,
        &params.collection,
        limit + 1, // fetch one extra to detect if there are more
        params.cursor.as_deref(),
    )
    .await?;

    let has_more = rows.len() as i64 > limit;
    let records: Vec<RecordEntry> = rows
        .into_iter()
        .take(limit as usize)
        .map(|r| {
            let uri = format!("at://{}/{}/{}", r.did, r.collection, r.rkey);
            RecordEntry {
                uri,
                cid: r.cid,
                value: r.value_json,
                rev: r.rev,
                indexed_at: r.indexed_at.to_rfc3339(),
            }
        })
        .collect();

    let cursor = if has_more {
        records.last().map(|r| {
            // Extract rkey from URI: at://did/collection/rkey → rkey
            r.uri
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_string()
        })
    } else {
        None
    };

    Ok(Json(ListRecordsResponse { records, cursor }))
}

/// GET /xrpc/com.bytescape.appview.countRecords
///
/// Returns the total number of indexed records for a (did, collection) pair.
pub async fn count_records(
    State(state): State<AppState>,
    Query(params): Query<CountRecordsParams>,
) -> AppResult<Json<CountRecordsResponse>> {
    let row: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM pds_indexed_records WHERE did = $1 AND collection = $2",
    )
    .bind(&params.did)
    .bind(&params.collection)
    .fetch_one(&state.db)
    .await?;

    Ok(Json(CountRecordsResponse { count: row.0 }))
}
