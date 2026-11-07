//! PDS module — AT Protocol PDS endpoints for our axum binary.
//!
//! Uses rsky-repo for MST + signed commits, SqlxPostgresStorage for persistence.

pub mod account;
pub mod did_doc;
pub mod firehose_emit;
pub mod firehose_consumer;
pub mod storage;

use axum::{
    extract::{Query, State},
    routing::{get, post},
    Json, Router,
};
use rsky_repo::{
    repo::Repo,
    types::{RecordCreateOrUpdateOp, RecordWriteEnum, RecordWriteOp, WriteOpAction, Lex},
};
use rsky_repo::storage::Ipld;
use sha2::Digest;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::str::FromStr;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::AppState;
use crate::pds::account::PdsAccount;
use crate::pds::storage::SqlxPostgresStorage;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/xrpc/com.atproto.repo.createRecord", post(create_record))
        .route("/xrpc/com.atproto.repo.uploadBlob", post(upload_blob))
        .route("/xrpc/com.atproto.repo.getRecord", get(get_record))
        .route("/xrpc/com.atproto.repo.listRecords", get(list_records))
        .route("/xrpc/com.atproto.repo.putRecord", post(put_record))
        .route("/xrpc/com.atproto.repo.deleteRecord", post(delete_record))
        .route("/xrpc/com.atproto.repo.describeRepo", get(describe_repo))
        .route("/xrpc/com.atproto.server.createAccount", post(create_account))
        .route("/xrpc/com.atproto.server.createSession", post(create_session))
        .route("/xrpc/com.atproto.server.getSession", get(get_session))
        .route("/xrpc/com.atproto.sync.subscribeRepos", get(subscribe_repos_ws))
        .route("/xrpc/com.atproto.sync.getBlob", get(get_blob))
        .route(
            "/.well-known/did.json",
            get(did_doc::instance_did_document),
        )
        .route(
            "/{handle}/.well-known/did.json",
            get(did_doc::user_did_document),
        )
        .route(
            "/.well-known/atproto-did",
            get(did_doc::atproto_did_instance),
        )
        .route(
            "/{handle}/.well-known/atproto-did",
            get(did_doc::atproto_did),
        )
}

// ─── createRecord ───────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct CreateRecordRequest {
    repo: String,
    collection: String,
    rkey: Option<String>,
    record: Value,
}

#[derive(Debug, Serialize)]
struct CreateRecordResponse {
    uri: String,
    cid: String,
    commit: CommitInfo,
}

#[derive(Debug, Serialize)]
struct CommitInfo {
    cid: String,
    rev: String,
}

async fn create_record(
    State(state): State<AppState>,
    Json(req): Json<CreateRecordRequest>,
) -> Result<Json<CreateRecordResponse>, crate::error::AppError> {
    let rkey = req.rkey.clone();
    let (uri, cid, rev) = create_record_internal(
        &state.db,
        &req.repo,
        &req.collection,
        rkey.as_deref(),
        &req.record,
        Some(&state.config.domain),
    ).await?;

    Ok(Json(CreateRecordResponse {
        uri,
        cid: cid.clone(),
        commit: CommitInfo { cid, rev },
    }))
}

/// Internal createRecord logic — callable from other modules (e.g. /api/posts/create).
/// Creates a PDS record, emits firehose event, and triggers PDS→AP bridge.
pub async fn create_record_internal(
    db: &sqlx::PgPool,
    did: &str,
    collection: &str,
    rkey: Option<&str>,
    record: &serde_json::Value,
    domain: Option<&str>,
) -> Result<(String, String, String), crate::error::AppError> {
    let account = PdsAccount::load(db, did)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Account load failed: {e}")))?
        .ok_or_else(|| crate::error::AppError::NotFound("Account not found".into()))?;

    // Resolve domain: prefer explicit param, fall back to env var for backwards compat
    let domain_owned;
    let domain_str = match domain {
        Some(d) => d,
        None => {
            domain_owned = std::env::var("DOMAIN").unwrap_or_else(|_| "bytescape.social".to_string());
            tracing::warn!("create_record_internal called without explicit domain — using env var fallback (deprecated)");
            &domain_owned
        }
    };

    let storage = Arc::new(RwLock::new(SqlxPostgresStorage::new(
        db.clone(),
        did.to_string(),
    )));

    let mut repo = match Repo::load(storage.clone(), None).await {
        Ok(r) => r,
        Err(_) => {
            Repo::create(storage.clone(), did.to_string(), &account.keypair, None)
                .await
                .map_err(|e| crate::error::AppError::Internal(format!("Repo create failed: {e}")))?
        }
    };

    let rkey = rkey.map(|s| s.to_string()).unwrap_or_else(|| {
        use rsky_common::tid::Ticker;
        Ticker::new().next(None).0
    });

    let record_map: BTreeMap<String, Lex> =
        serde_json::from_value(record.clone()).unwrap_or_else(|_| {
            let mut m = BTreeMap::new();
            m.insert(
                "$type".to_string(),
                Lex::Ipld(Ipld::String(collection.to_string())),
            );
            m.insert(
                "text".to_string(),
                Lex::Ipld(Ipld::String(
                    record
                        .get("text")
                        .and_then(|t| t.as_str())
                        .unwrap_or("")
                        .to_string(),
                )),
            );
            m
        });

    let write_op = RecordWriteOp::Create(RecordCreateOrUpdateOp {
        action: WriteOpAction::Create,
        collection: collection.to_string(),
        rkey: rkey.clone(),
        record: record_map,
    });

    let commit_data = repo
        .format_commit(RecordWriteEnum::Single(write_op.clone()), &account.keypair)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("format_commit failed: {e}")))?;

    let repo = repo
        .apply_commit(commit_data.clone())
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("apply_commit failed: {e}")))?;

    // Emit firehose event
    let record_bytes = serde_ipld_dagcbor::to_vec(record).unwrap_or_default();
    let mut sha = sha2::Sha256::new();
    sha.update(&record_bytes);
    let hash = sha.finalize();
    let record_cid = lexicon_cid::Cid::new_v1(
        0x71,
        lexicon_cid::multihash::MultihashGeneric::wrap(0x12, &hash).unwrap(),
    );
    let ops = vec![(
        rsky_repo::types::CommitAction::Create,
        format!("{}/{}", collection, rkey),
        Some(record_cid),
    )];
    let _event = firehose_emit::emit_commit(db, did, &commit_data, ops)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("firehose emit failed: {e}")))?;

    // PDS→AP bridge removed — Sprint 1 (AP subtraction)

    let uri = format!("at://{}/{}/{}", did, collection, rkey);
    let cid = repo.cid.to_string();
    let rev = repo.commit.rev.clone();

    Ok((uri, cid, rev))
}

// ─── getRecord ──────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct GetRecordParams {
    repo: String,
    collection: String,
    rkey: String,
}

#[derive(Debug, Serialize)]
struct GetRecordResponse {
    uri: String,
    cid: String,
    value: Value,
    commit: CommitInfo,
}

async fn get_record(
    State(state): State<AppState>,
    Query(params): Query<GetRecordParams>,
) -> Result<Json<GetRecordResponse>, crate::error::AppError> {
    let did = params.repo.clone();

    // Read from derived index (pds_indexed_records) — maintained by firehose consumer
    let row: Option<(String, serde_json::Value, String)> = sqlx::query_as(
        "SELECT cid, value_json, rev FROM pds_indexed_records
         WHERE did = $1 AND collection = $2 AND rkey = $3",
    )
    .bind(&did)
    .bind(&params.collection)
    .bind(&params.rkey)
    .fetch_optional(&state.db)
    .await
    .map_err(|e| crate::error::AppError::Internal(format!("Index query failed: {e}")))?;

    let (cid, value, rev) = row
        .ok_or_else(|| crate::error::AppError::NotFound("Record not found".into()))?;

    let uri = format!("at://{}/{}/{}", did, params.collection, params.rkey);

    Ok(Json(GetRecordResponse {
        uri,
        cid: cid.clone(),
        value,
        commit: CommitInfo { cid, rev },
    }))
}

// ─── listRecords ─────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct ListRecordsParams {
    repo: String,
    collection: String,
    limit: Option<u32>,
    cursor: Option<String>,
}

#[derive(Debug, Serialize)]
struct ListRecordsResponse {
    records: Vec<ListRecordEntry>,
    cursor: Option<String>,
}

#[derive(Debug, Serialize)]
struct ListRecordEntry {
    uri: String,
    cid: String,
    value: Value,
}

async fn list_records(
    State(state): State<AppState>,
    Query(params): Query<ListRecordsParams>,
) -> Result<Json<ListRecordsResponse>, crate::error::AppError> {
    let did = params.repo.clone();
    let limit = params.limit.unwrap_or(50).min(100) as i64;

    // Read from derived index (pds_indexed_records)
    let rows: Vec<(String, String, serde_json::Value)> = sqlx::query_as(
        "SELECT rkey, cid, value_json FROM pds_indexed_records
         WHERE did = $1 AND collection = $2
         ORDER BY rkey ASC
         LIMIT $3",
    )
    .bind(&did)
    .bind(&params.collection)
    .bind(limit)
    .fetch_all(&state.db)
    .await
    .map_err(|e| crate::error::AppError::Internal(format!("Index query failed: {e}")))?;

    let records: Vec<ListRecordEntry> = rows
        .into_iter()
        .map(|(rkey, cid, value)| ListRecordEntry {
            uri: format!("at://{}/{}/{}", did, params.collection, rkey),
            cid,
            value,
        })
        .collect();

    let next_cursor = if records.len() as i64 >= limit {
        records.last().map(|r| {
            r.uri.split('/').last().unwrap_or("").to_string()
        })
    } else {
        None
    };

    Ok(Json(ListRecordsResponse {
        records,
        cursor: next_cursor,
    }))
}

// ─── blobs ────────────────────────────────────────────────────────

/// Store a blob in the PDS blob store; returns (cid, size). The CID is the
/// standard DAG-CBOR-free raw-blob CIDv1 (0x71 0x12 0x20 + sha256).
pub async fn put_blob_internal(
    db: &sqlx::PgPool,
    did: &str,
    bytes: &[u8],
    mime_type: &str,
) -> Result<(String, i64), crate::error::AppError> {
    let mut sha = sha2::Sha256::new();
    sha.update(bytes);
    let hash = sha.finalize();
    let cid = lexicon_cid::Cid::new_v1(
        0x71,
        lexicon_cid::multihash::MultihashGeneric::wrap(0x12, &hash).unwrap(),
    )
    .to_string();
    sqlx::query(
        "INSERT INTO pds_blobs (did, cid, mime_type, size, bytes) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (did, cid) DO NOTHING",
    )
    .bind(did)
    .bind(&cid)
    .bind(mime_type)
    .bind(bytes.len() as i64)
    .bind(bytes)
    .execute(db)
    .await
    .map_err(|e| crate::error::AppError::Internal(format!("blob insert failed: {e}")))?;
    Ok((cid, bytes.len() as i64))
}

/// Read a blob back (mime + bytes).
pub async fn get_blob_internal(
    db: &sqlx::PgPool,
    did: &str,
    cid: &str,
) -> Result<Option<(String, Vec<u8>)>, crate::error::AppError> {
    let row: Option<(String, Vec<u8>)> = sqlx::query_as(
        "SELECT mime_type, bytes FROM pds_blobs WHERE did = $1 AND cid = $2",
    )
    .bind(did)
    .bind(cid)
    .fetch_optional(db)
    .await
    .map_err(|e| crate::error::AppError::Internal(format!("blob read failed: {e}")))?;
    Ok(row)
}

#[derive(Debug, Deserialize)]
struct UploadBlobQuery {
    repo: String,
}

/// com.atproto.repo.uploadBlob — raw body in, ATProto blob ref out. The repo
/// must be a known PDS account (same posture as createRecord on this surface).
async fn upload_blob(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
    axum::extract::Query(q): axum::extract::Query<UploadBlobQuery>,
    body: axum::body::Bytes,
) -> Result<Json<Value>, crate::error::AppError> {
    if body.is_empty() {
        return Err(crate::error::AppError::BadRequest("empty blob".into()));
    }
    PdsAccount::load(&state.db, &q.repo)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Account load failed: {e}")))?
        .ok_or_else(|| crate::error::AppError::NotFound("Account not found".into()))?;

    let mime = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();
    let (cid, size) = put_blob_internal(&state.db, &q.repo, &body, &mime).await?;
    Ok(Json(serde_json::json!({
        "blob": {"$type": "blob", "ref": {"$link": cid}, "mimeType": mime, "size": size}
    })))
}

#[derive(Debug, Deserialize)]
struct GetBlobQuery {
    did: String,
    cid: String,
}

/// com.atproto.sync.getBlob — public blob read. Supports Range requests
/// (video elements, iOS Safari especially, require them for playback).
async fn get_blob(
    State(state): State<AppState>,
    axum::extract::Query(q): axum::extract::Query<GetBlobQuery>,
    headers: axum::http::HeaderMap,
) -> Result<axum::response::Response, crate::error::AppError> {
    let range = headers
        .get(axum::http::header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    if let Some((mime, bytes)) = get_blob_internal(&state.db, &q.did, &q.cid).await? {
        return local_blob_response(mime, bytes, range.as_deref());
    }
    // External authors keep blobs on their own PDS — relay them (streamed;
    // story videos run to the full blob limit). Two resolution paths: a
    // linked Bluesky account carries its PDS in the OAuth metadata (fast),
    // every other DID resolves through its DID document. Without the
    // document fallback, stories from plain followed accounts 404 — a dead
    // black viewer.
    let acct: Option<crate::db::accounts::LinkedAccountRow> =
        sqlx::query_as("SELECT * FROM linked_accounts WHERE external_id = $1 LIMIT 1")
            .bind(&q.did)
            .fetch_optional(&state.db)
            .await
            .map_err(|e| crate::error::AppError::Internal(format!("blob lookup failed: {e}")))?
            .filter(|a: &crate::db::accounts::LinkedAccountRow| a.provider == "bluesky");
    let mut pds: Option<String> = acct
        .as_ref()
        .map(|a| crate::oauth::bluesky::get_pds_url(&a.metadata));
    if pds.is_none() {
        let http = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(|e| crate::error::AppError::Internal(format!("client build failed: {e}")))?;
        pds = crate::oauth::bluesky::resolve_pds_endpoint(&http, &q.did).await.ok();
    }
    if let Some(pds) = pds {
        let url = format!(
            "{}/xrpc/com.atproto.sync.getBlob?did={}&cid={}",
            pds,
            urlencoding::encode(&q.did),
            urlencoding::encode(&q.cid)
        );
        let mut req = reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(300))
            .build()
            .map_err(|e| crate::error::AppError::Internal(format!("client build failed: {e}")))?
            .get(&url);
        if let Some(r) = &range {
            req = req.header(axum::http::header::RANGE, r.as_str());
        }
        let resp = req
            .send()
            .await
            .map_err(|e| crate::error::AppError::Internal(format!("remote blob fetch failed: {e}")))?;
        if resp.status().is_success() {
            let status = resp.status().as_u16();
            let mime = resp
                .headers()
                .get(axum::http::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("application/octet-stream")
                .to_string();
            let content_range = resp
                .headers()
                .get(axum::http::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            // Pass the length through: chunked video responses without a
            // Content-Length stall or refuse to play in stricter browsers
            // (Safari especially).
            let content_length = resp
                .headers()
                .get(axum::http::header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_string());
            // Some upstream PDSes ignore Range on getBlob and answer 200
            // with the full blob. Serve the requested window from the
            // stream ourselves in that case.
            if content_range.is_none() {
                if let Some((start, end)) = range.as_deref().and_then(parse_range) {
                    let total: u64 = content_length
                        .as_deref()
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                    if total > 0 {
                        let end = end.min(total - 1);
                        if start > end || start >= total {
                            return axum::response::Response::builder()
                                .status(416)
                                .header(
                                    axum::http::header::CONTENT_RANGE,
                                    format!("bytes */{total}"),
                                )
                                .body(axum::body::Body::empty())
                                .map_err(|e| {
                                    crate::error::AppError::Internal(format!(
                                        "response build failed: {e}"
                                    ))
                                });
                        }
                        let len = end - start + 1;
                        let stream = RangeSlice {
                            inner: Box::pin(resp.bytes_stream()),
                            skip: start,
                            remaining: len,
                        };
                        return axum::response::Response::builder()
                            .status(206)
                            .header(axum::http::header::CONTENT_TYPE, mime)
                            .header(axum::http::header::ACCEPT_RANGES, "bytes")
                            .header(
                                axum::http::header::CONTENT_RANGE,
                                format!("bytes {start}-{end}/{total}"),
                            )
                            .header(axum::http::header::CONTENT_LENGTH, len.to_string())
                            .body(axum::body::Body::from_stream(stream))
                            .map_err(|e| {
                                crate::error::AppError::Internal(format!(
                                    "response build failed: {e}"
                                ))
                            });
                    }
                }
            }
            let mut builder = axum::response::Response::builder()
                .status(status)
                .header(axum::http::header::CONTENT_TYPE, mime)
                .header(axum::http::header::ACCEPT_RANGES, "bytes");
            if let Some(cr) = content_range {
                builder = builder.header(axum::http::header::CONTENT_RANGE, cr);
            }
            if let Some(cl) = content_length {
                builder = builder.header(axum::http::header::CONTENT_LENGTH, cl);
            }
            return builder
                .body(axum::body::Body::from_stream(resp.bytes_stream()))
                .map_err(|e| crate::error::AppError::Internal(format!("response build failed: {e}")));
        }
    }
    Err(crate::error::AppError::NotFound("blob not found".into()))
}

/// Serve a byte window out of a chunked upstream stream: discard `skip`
/// bytes, then yield at most `remaining` bytes (sub-slicing chunks — no
/// copying). Needed because upstream PDSes don't all honor Range on getBlob
/// and a video element won't start playback on a full-size 200 response.
struct RangeSlice<S> {
    inner: std::pin::Pin<Box<S>>,
    skip: u64,
    remaining: u64,
}

impl<S, E> futures::Stream for RangeSlice<S>
where
    S: futures::Stream<Item = Result<bytes::Bytes, E>>,
{
    type Item = Result<bytes::Bytes, E>;

    fn poll_next(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        let this = self.get_mut();
        loop {
            if this.remaining == 0 {
                return std::task::Poll::Ready(None);
            }
            match this.inner.as_mut().poll_next(cx) {
                std::task::Poll::Ready(Some(Ok(chunk))) => {
                    let chunk = if this.skip > 0 {
                        let n = std::cmp::min(this.skip, chunk.len() as u64) as usize;
                        this.skip -= n as u64;
                        chunk.slice(n..)
                    } else {
                        chunk
                    };
                    if chunk.is_empty() {
                        continue;
                    }
                    let take = std::cmp::min(this.remaining, chunk.len() as u64) as usize;
                    this.remaining -= take as u64;
                    return std::task::Poll::Ready(Some(Ok(chunk.slice(..take))));
                }
                std::task::Poll::Ready(Some(Err(e))) => {
                    return std::task::Poll::Ready(Some(Err(e)))
                }
                std::task::Poll::Ready(None) => return std::task::Poll::Ready(None),
                std::task::Poll::Pending => return std::task::Poll::Pending,
            }
        }
    }
}

fn local_blob_response(
    mime: String,
    bytes: Vec<u8>,
    range: Option<&str>,
) -> Result<axum::response::Response, crate::error::AppError> {
    let total = bytes.len() as u64;
    if let Some((start, end)) = range.and_then(parse_range) {
        let end = end.min(total.saturating_sub(1));
        if start > end || start >= total {
            return axum::response::Response::builder()
                .status(416)
                .header(axum::http::header::CONTENT_RANGE, format!("bytes */{total}"))
                .body(axum::body::Body::empty())
                .map_err(|e| crate::error::AppError::Internal(format!("response build failed: {e}")));
        }
        let slice = bytes[start as usize..=end as usize].to_vec();
        return axum::response::Response::builder()
            .status(206)
            .header(axum::http::header::CONTENT_TYPE, mime)
            .header(axum::http::header::ACCEPT_RANGES, "bytes")
            .header(
                axum::http::header::CONTENT_RANGE,
                format!("bytes {start}-{end}/{total}"),
            )
            .body(axum::body::Body::from(slice))
            .map_err(|e| crate::error::AppError::Internal(format!("response build failed: {e}")));
    }
    axum::response::Response::builder()
        .header(axum::http::header::CONTENT_TYPE, mime)
        .header(axum::http::header::ACCEPT_RANGES, "bytes")
        .body(axum::body::Body::from(bytes))
        .map_err(|e| crate::error::AppError::Internal(format!("response build failed: {e}")))
}

/// Parse a single-range `bytes=start-end` header (end optional).
fn parse_range(v: &str) -> Option<(u64, u64)> {
    let spec = v.strip_prefix("bytes=")?;
    let (a, b) = spec.split_once('-')?;
    let start: u64 = a.parse().ok()?;
    let end: u64 = if b.is_empty() { u64::MAX } else { b.parse().ok()? };
    Some((start, end))
}

// ─── putRecord ───────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct PutRecordRequest {
    repo: String,
    collection: String,
    rkey: String,
    record: Value,
}

async fn put_record(
    State(state): State<AppState>,
    Json(req): Json<PutRecordRequest>,
) -> Result<Json<CreateRecordResponse>, crate::error::AppError> {
    let (uri, cid, rev) = put_record_internal(
        &state.db,
        &req.repo,
        &req.collection,
        &req.rkey,
        &req.record,
    )
    .await?;
    Ok(Json(CreateRecordResponse {
        uri,
        cid: cid.clone(),
        commit: CommitInfo { cid, rev },
    }))
}

/// Internal putRecord logic (upsert) — used for self-keyed records that are
/// written repeatedly (app.bsky.actor.status/self).
pub async fn put_record_internal(
    db: &sqlx::PgPool,
    did: &str,
    collection: &str,
    rkey: &str,
    record: &serde_json::Value,
) -> Result<(String, String, String), crate::error::AppError> {
    let account = PdsAccount::load(db, did)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Account load failed: {e}")))?
        .ok_or_else(|| crate::error::AppError::NotFound("Account not found".into()))?;

    let storage = Arc::new(RwLock::new(SqlxPostgresStorage::new(
        db.clone(),
        did.to_string(),
    )));

    let mut repo = match Repo::load(storage.clone(), None).await {
        Ok(r) => r,
        Err(_) => {
            Repo::create(storage.clone(), did.to_string(), &account.keypair, None)
                .await
                .map_err(|e| crate::error::AppError::Internal(format!("Repo create failed: {e}")))?
        }
    };

    let record_map: BTreeMap<String, Lex> =
        serde_json::from_value(record.clone()).unwrap_or_else(|_| {
            let mut m = BTreeMap::new();
            m.insert(
                "$type".to_string(),
                Lex::Ipld(Ipld::String(collection.to_string())),
            );
            m
        });

    let write_op = RecordWriteOp::Update(RecordCreateOrUpdateOp {
        action: WriteOpAction::Update,
        collection: collection.to_string(),
        rkey: rkey.to_string(),
        record: record_map,
    });

    let commit_data = repo
        .format_commit(RecordWriteEnum::Single(write_op.clone()), &account.keypair)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("format_commit failed: {e}")))?;

    let repo = repo
        .apply_commit(commit_data.clone())
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("putRecord apply_commit failed: {e}")))?;

    let record_bytes = serde_ipld_dagcbor::to_vec(record).unwrap_or_default();
    let mut sha = sha2::Sha256::new();
    sha.update(&record_bytes);
    let hash = sha.finalize();
    let record_cid = lexicon_cid::Cid::new_v1(
        0x71,
        lexicon_cid::multihash::MultihashGeneric::wrap(0x12, &hash).unwrap(),
    );

    let ops = vec![(
        rsky_repo::types::CommitAction::Create,
        format!("{}/{}", collection, rkey),
        Some(record_cid),
    )];
    let _event = firehose_emit::emit_commit(db, did, &commit_data, ops)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("firehose emit failed: {e}")))?;

    let uri = format!("at://{}/{}/{}", did, collection, rkey);
    let cid = repo.cid.to_string();
    let rev = repo.commit.rev.clone();
    Ok((uri, cid, rev))
}

// ─── deleteRecord ────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct DeleteRecordRequest {
    repo: String,
    collection: String,
    rkey: String,
}

async fn delete_record(
    State(state): State<AppState>,
    Json(req): Json<DeleteRecordRequest>,
) -> Result<Json<CommitInfo>, crate::error::AppError> {
    let (cid, rev) =
        delete_record_internal(&state.db, &req.repo, &req.collection, &req.rkey).await?;
    Ok(Json(CommitInfo { cid, rev }))
}

/// Internal deleteRecord logic — callable from other modules (stories expiry
/// transition, manual story deletion).
pub async fn delete_record_internal(
    db: &sqlx::PgPool,
    did: &str,
    collection: &str,
    rkey: &str,
) -> Result<(String, String), crate::error::AppError> {
    let account = PdsAccount::load(db, did)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Account load failed: {e}")))?
        .ok_or_else(|| crate::error::AppError::NotFound("Account not found".into()))?;

    let storage = Arc::new(RwLock::new(SqlxPostgresStorage::new(
        db.clone(),
        did.to_string(),
    )));

    let mut repo = Repo::load(storage, None)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Repo load failed: {e}")))?;

    let delete_op = RecordWriteOp::Delete(rsky_repo::types::RecordDeleteOp {
        action: WriteOpAction::Delete,
        collection: collection.to_string(),
        rkey: rkey.to_string(),
    });

    let commit_data = repo
        .format_commit(RecordWriteEnum::Single(delete_op.clone()), &account.keypair)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("deleteRecord format_commit failed: {e}")))?;

    let repo = repo
        .apply_commit(commit_data.clone())
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("deleteRecord apply_commit failed: {e}")))?;

    let ops = vec![(
        rsky_repo::types::CommitAction::Delete,
        format!("{}/{}", collection, rkey),
        None::<lexicon_cid::Cid>,
    )];
    let _event = firehose_emit::emit_commit(db, did, &commit_data, ops)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("firehose emit failed: {e}")))?;

    Ok((repo.cid.to_string(), repo.commit.rev.clone()))
}

/// Purge every record in a native Bytescape PDS repo for a DID. Used on account
/// deletion for native accounts ("full delete" policy — Bytescape owns the PDS).
/// Enumerates the derived record index and deletes each record. Best-effort:
/// individual failures are logged and skipped so one bad record doesn't block
/// account deletion.
pub async fn purge_native_repo(db: &sqlx::PgPool, did: &str) {
    let records: Vec<(String, String)> = sqlx::query_as::<_, (String, String)>(
        "SELECT collection, rkey FROM pds_indexed_records WHERE did = $1",
    )
    .bind(did)
    .fetch_all(db)
    .await
    .unwrap_or_default();
    for (collection, rkey) in records {
        if let Err(e) = delete_record_internal(db, did, &collection, &rkey).await {
            tracing::warn!("[PDS] purge deleteRecord failed for {did}/{collection}/{rkey}: {e}");
        }
    }
}

// ─── describeRepo ───────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct DescribeRepoParams {
    repo: String,
}

#[derive(Debug, Serialize)]
struct DescribeRepoResponse {
    did: String,
    handle: Option<String>,
    did_doc: Value,
    collections: Vec<String>,
    repo_cid: Option<String>,
    rev: Option<String>,
}

async fn describe_repo(
    State(state): State<AppState>,
    Query(params): Query<DescribeRepoParams>,
) -> Result<Json<DescribeRepoResponse>, crate::error::AppError> {
    let did = params.repo.clone();
    let domain = state.config.domain.clone();

    let account = PdsAccount::load(&state.db, &did)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Account load failed: {e}")))?;

    let storage = Arc::new(RwLock::new(SqlxPostgresStorage::new(
        state.db.clone(),
        did.clone(),
    )));

    let (repo_cid, rev, collections) = match Repo::load(storage, None).await {
        Ok(mut repo) => {
            let cid = repo.cid.to_string();
            let rev = repo.commit.rev.clone();
            let contents = repo.get_contents().await.unwrap_or_default();
            let cols: Vec<String> = contents.keys().cloned().collect();
            (Some(cid), Some(rev), cols)
        }
        Err(_) => (None, None, vec![]),
    };

    let did_doc = if let Some(ref acc) = account {
        serde_json::json!({
            "id": did,
            "verificationMethod": [{
                "id": format!("{}#signing-key", did),
                "type": "Multikey",
                "controller": did,
                "publicKeyMultibase": crate::pds::account::encode_public_key_multibase(&acc.keypair),
            }],
            "service": [
                {
                    "id": format!("{}#atproto_pds", did),
                    "type": "AtprotoPersonalDataServer",
                    "serviceEndpoint": format!("https://{}", domain),
                }
            ]
        })
    } else {
        serde_json::json!({})
    };

    Ok(Json(DescribeRepoResponse {
        did,
        handle: account.as_ref().map(|a| a.handle.clone()),
        did_doc,
        collections,
        repo_cid,
        rev,
    }))
}

// ─── createAccount ───────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct CreateAccountRequest {
    handle: String,
    password: String,
    email: Option<String>,
}

#[derive(Debug, Serialize)]
struct CreateAccountResponse {
    did: String,
    handle: String,
    access_token: String,
    refresh_token: String,
}

async fn create_account(
    State(state): State<AppState>,
    Json(req): Json<CreateAccountRequest>,
) -> Result<Json<CreateAccountResponse>, crate::error::AppError> {
    let domain = state.config.domain.clone();

    // Check if handle already exists
    let existing = PdsAccount::load_by_handle(&state.db, &req.handle)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Account check failed: {e}")))?;
    if existing.is_some() {
        return Err(crate::error::AppError::Conflict("Handle already taken".into()));
    }

    // Create the PDS account with secp256k1 signing key
    let account = PdsAccount::create(&state.db, &req.handle, &domain, None)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Account creation failed: {e}")))?;

    // Create initial empty repo
    let storage = Arc::new(RwLock::new(SqlxPostgresStorage::new(
        state.db.clone(),
        account.did.clone(),
    )));
    Repo::create(storage, account.did.clone(), &account.keypair, None)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Repo init failed: {e}")))?;

    let did = account.did.clone();
    let access_token = format!("pds_token_{}_{}", did, chrono::Utc::now().timestamp());
    let refresh_token = format!("pds_refresh_{}_{}", did, chrono::Utc::now().timestamp());

    Ok(Json(CreateAccountResponse {
        did,
        handle: req.handle,
        access_token,
        refresh_token,
    }))
}

// ─── createSession ──────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct CreateSessionRequest {
    handle: String,
    password: String,
}

#[derive(Debug, Serialize)]
struct CreateSessionResponse {
    did: String,
    handle: String,
    access_token: String,
    refresh_token: String,
}

async fn create_session(
    State(state): State<AppState>,
    Json(req): Json<CreateSessionRequest>,
) -> Result<Json<CreateSessionResponse>, crate::error::AppError> {
    let domain = state.config.domain.clone();

    let account = PdsAccount::load_by_handle(&state.db, &req.handle)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Account load failed: {e}")))?
        .ok_or_else(|| crate::error::AppError::NotFound("Account not found".into()))?;

    // TODO: verify password against hash (Sprint 3 — OAuth). For now, accept any password.
    let did = format!("did:web:{}.{}", req.handle, domain);
    let access_token = format!("pds_token_{}_{}", did, chrono::Utc::now().timestamp());
    let refresh_token = format!("pds_refresh_{}_{}", did, chrono::Utc::now().timestamp());

    Ok(Json(CreateSessionResponse {
        did,
        handle: req.handle,
        access_token,
        refresh_token,
    }))
}

// ─── getSession ──────────────────────────────────────────────────

#[derive(Debug, Serialize)]
struct GetSessionResponse {
    did: String,
    handle: String,
}

async fn get_session(
    State(state): State<AppState>,
) -> Result<Json<GetSessionResponse>, crate::error::AppError> {
    // TODO: extract DID from Authorization header (Sprint 3). For now, stub.
    Ok(Json(GetSessionResponse {
        did: "did:web:placeholder".to_string(),
        handle: "placeholder".to_string(),
    }))
}

// ─── subscribeRepos (WebSocket) ───────────────────────────────

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};

#[derive(Debug, Deserialize)]
struct SubscribeReposParams {
    cursor: Option<i64>,
}

async fn subscribe_repos_ws(
    ws: WebSocketUpgrade,
    Query(params): Query<SubscribeReposParams>,
    State(state): State<AppState>,
) -> impl axum::response::IntoResponse {
    ws.on_upgrade(move |socket| subscribe_repos_handler(socket, params.cursor, state.db.clone()))
}

async fn subscribe_repos_handler(mut socket: WebSocket, cursor: Option<i64>, pool: sqlx::PgPool) {
    tracing::info!("subscribeRepos WebSocket connected, cursor: {:?}", cursor);

    // If cursor provided, replay past events first
    if let Some(start_seq) = cursor {
        let rows = sqlx::query_as::<_, (i64, String, String, Option<String>, String, serde_json::Value, Vec<u8>)>(
            "SELECT seq, did, commit_cid, prev_cid, rev, ops, blocks
             FROM pds_firehose_seq
             WHERE seq > $1
             ORDER BY seq ASC
             LIMIT 1000",
        )
        .bind(start_seq)
        .fetch_all(&pool)
        .await
        .unwrap_or_default();

        for (seq, did, commit_cid, prev_cid, rev, ops, blocks) in rows {
            let event = build_commit_event(seq, &did, &commit_cid, prev_cid.as_deref(), &rev, &ops, &blocks);
            if let Some(msg) = event {
                if socket.send(Message::Binary(bytes::Bytes::from(msg))).await.is_err() {
                    return;
                }
            }
        }
    }

    // Now stream live events by polling
    let mut last_sent_seq: i64 = cursor.unwrap_or(0);

    // Get current max seq
    let max_seq: Option<i64> = sqlx::query_scalar("SELECT MAX(seq) FROM pds_firehose_seq")
        .fetch_one(&pool)
        .await
        .ok()
        .flatten();
    if let Some(ms) = max_seq {
        last_sent_seq = last_sent_seq.max(ms);
    }

    loop {
        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

        let rows = sqlx::query_as::<_, (i64, String, String, Option<String>, String, serde_json::Value, Vec<u8>)>(
            "SELECT seq, did, commit_cid, prev_cid, rev, ops, blocks
             FROM pds_firehose_seq
             WHERE seq > $1
             ORDER BY seq ASC
             LIMIT 100",
        )
        .bind(last_sent_seq)
        .fetch_all(&pool)
        .await
        .unwrap_or_default();

        if rows.is_empty() {
            // Send a ping to keep connection alive
            if socket.send(Message::Ping(bytes::Bytes::from(vec![0]))).await.is_err() {
                break;
            }
            continue;
        }

        for (seq, did, commit_cid, prev_cid, rev, ops, blocks) in rows {
            let event = build_commit_event(seq, &did, &commit_cid, prev_cid.as_deref(), &rev, &ops, &blocks);
            if let Some(msg) = event {
                if socket.send(Message::Binary(bytes::Bytes::from(msg))).await.is_err() {
                    tracing::info!("subscribeRepos WebSocket disconnected");
                    return;
                }
            }
            last_sent_seq = seq;
        }
    }
}

/// Build a CBOR-encoded #commit event for the firehose.
/// Format: [header CBOR] [body CBOR]
fn build_commit_event(
    seq: i64,
    did: &str,
    commit_cid: &str,
    prev_cid: Option<&str>,
    rev: &str,
    ops: &serde_json::Value,
    blocks: &[u8],
) -> Option<Vec<u8>> {
    // Header: {t: "#commit", op: 1}
    let header = ciborium::value::Value::Map(vec![
        (
            ciborium::value::Value::Text("t".to_string()),
            ciborium::value::Value::Text("#commit".to_string()),
        ),
        (
            ciborium::value::Value::Text("op".to_string()),
            ciborium::value::Value::Integer(1.into()),
        ),
    ]);
    let mut header_bytes = Vec::new();
    ciborium::ser::into_writer(&header, &mut header_bytes).ok()?;

    // Body: SubscribeReposCommit as CBOR
    let body = serde_json::json!({
        "seq": seq,
        "time": chrono::Utc::now().to_rfc3339(),
        "rebase": false,
        "tooBig": false,
        "repo": did,
        "commit": commit_cid,
        "prev": prev_cid,
        "rev": rev,
        "since": null,
        "blocks": blocks,
        "ops": ops,
        "blobs": []
    });

    // Encode body as DAG-CBOR
    let body_bytes = serde_ipld_dagcbor::to_vec(&body).ok()?;

    let mut out = Vec::with_capacity(header_bytes.len() + body_bytes.len());
    out.extend_from_slice(&header_bytes);
    out.extend_from_slice(&body_bytes);
    Some(out)
}