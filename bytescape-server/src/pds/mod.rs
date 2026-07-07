//! PDS module — AT Protocol PDS endpoints for our axum binary.
//!
//! Uses rsky-repo for MST + signed commits, SqlxPostgresStorage for persistence.

pub mod account;
pub mod did_doc;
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
        .route("/xrpc/com.atproto.repo.getRecord", get(get_record))
        .route("/xrpc/com.atproto.repo.listRecords", get(list_records))
        .route("/xrpc/com.atproto.repo.putRecord", post(put_record))
        .route("/xrpc/com.atproto.repo.deleteRecord", post(delete_record))
        .route("/xrpc/com.atproto.repo.describeRepo", get(describe_repo))
        .route("/xrpc/com.atproto.server.createAccount", post(create_account))
        .route("/xrpc/com.atproto.server.createSession", post(create_session))
        .route("/xrpc/com.atproto.server.getSession", get(get_session))
        .route(
            "/.well-known/did.json",
            get(did_doc::instance_did_document),
        )
        .route(
            "/{handle}/.well-known/did.json",
            get(did_doc::user_did_document),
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
    let did = req.repo.clone();

    let account = PdsAccount::load(&state.db, &did)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Account load failed: {e}")))?
        .ok_or_else(|| crate::error::AppError::NotFound("Account not found".into()))?;

    let storage = Arc::new(RwLock::new(SqlxPostgresStorage::new(
        state.db.clone(),
        did.clone(),
    )));

    let mut repo = match Repo::load(storage.clone(), None).await {
        Ok(r) => r,
        Err(_) => {
            Repo::create(storage.clone(), did.clone(), &account.keypair, None)
                .await
                .map_err(|e| crate::error::AppError::Internal(format!("Repo create failed: {e}")))?
        }
    };

    let rkey = req.rkey.unwrap_or_else(|| {
        use rsky_common::tid::Ticker;
        Ticker::new().next(None).0
    });

    let record: BTreeMap<String, Lex> =
        serde_json::from_value(req.record.clone()).unwrap_or_else(|_| {
            let mut m = BTreeMap::new();
            m.insert(
                "$type".to_string(),
                Lex::Ipld(Ipld::String(req.collection.clone())),
            );
            m.insert(
                "text".to_string(),
                Lex::Ipld(Ipld::String(
                    req.record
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
        collection: req.collection.clone(),
        rkey: rkey.clone(),
        record,
    });

    let repo = repo
        .apply_writes(RecordWriteEnum::Single(write_op), &account.keypair)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("apply_writes failed: {e}")))?;

    let uri = format!("at://{}/{}/{}", did, req.collection, rkey);
    let cid = repo.cid.to_string();
    let rev = repo.commit.rev.clone();

    Ok(Json(CreateRecordResponse {
        uri,
        cid: cid.clone(),
        commit: CommitInfo { cid, rev },
    }))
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
    let storage = Arc::new(RwLock::new(SqlxPostgresStorage::new(
        state.db.clone(),
        did.clone(),
    )));

    let mut repo = Repo::load(storage, None)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Repo load failed: {e}")))?;

    let record = repo
        .get_record(params.collection.clone(), params.rkey.clone())
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("get_record failed: {e}")))?
        .ok_or_else(|| crate::error::AppError::NotFound("Record not found".into()))?;

    let value: Value = serde_json::to_value(&record).unwrap_or(Value::Null);
    let uri = format!("at://{}/{}/{}", did, params.collection, params.rkey);
    let cid = repo.cid.to_string();
    let rev = repo.commit.rev.clone();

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
    let storage = Arc::new(RwLock::new(SqlxPostgresStorage::new(
        state.db.clone(),
        did.clone(),
    )));
    let limit = params.limit.unwrap_or(50).min(100) as usize;

    let mut repo = Repo::load(storage, None)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Repo load failed: {e}")))?;

    let records_iter = repo.walk_records(params.cursor.clone()).await;
    let mut records = Vec::new();
    let mut next_cursor = None;

    for rec in records_iter {
        if rec.collection != params.collection {
            continue;
        }
        let value: Value = serde_json::to_value(&rec.record).unwrap_or(Value::Null);
        records.push(ListRecordEntry {
            uri: format!("at://{}/{}/{}", did, rec.collection, rec.rkey),
            cid: rec.cid.to_string(),
            value,
        });
        if records.len() >= limit {
            next_cursor = Some(rec.rkey);
            break;
        }
    }

    Ok(Json(ListRecordsResponse {
        records,
        cursor: next_cursor,
    }))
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
    let did = req.repo.clone();

    let account = PdsAccount::load(&state.db, &did)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Account load failed: {e}")))?
        .ok_or_else(|| crate::error::AppError::NotFound("Account not found".into()))?;

    let storage = Arc::new(RwLock::new(SqlxPostgresStorage::new(
        state.db.clone(),
        did.clone(),
    )));

    let mut repo = match Repo::load(storage.clone(), None).await {
        Ok(r) => r,
        Err(_) => {
            Repo::create(storage.clone(), did.clone(), &account.keypair, None)
                .await
                .map_err(|e| crate::error::AppError::Internal(format!("Repo create failed: {e}")))?
        }
    };

    let record: BTreeMap<String, Lex> =
        serde_json::from_value(req.record).unwrap_or_else(|_| {
            let mut m = BTreeMap::new();
            m.insert(
                "$type".to_string(),
                Lex::Ipld(Ipld::String(req.collection.clone())),
            );
            m
        });

    let write_op = RecordWriteOp::Update(RecordCreateOrUpdateOp {
        action: WriteOpAction::Update,
        collection: req.collection.clone(),
        rkey: req.rkey.clone(),
        record,
    });

    let repo = repo
        .apply_writes(RecordWriteEnum::Single(write_op), &account.keypair)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("putRecord failed: {e}")))?;

    let uri = format!("at://{}/{}/{}", did, req.collection, req.rkey);
    let cid = repo.cid.to_string();
    let rev = repo.commit.rev.clone();

    Ok(Json(CreateRecordResponse {
        uri,
        cid: cid.clone(),
        commit: CommitInfo { cid, rev },
    }))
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
    let did = req.repo.clone();

    let account = PdsAccount::load(&state.db, &did)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Account load failed: {e}")))?
        .ok_or_else(|| crate::error::AppError::NotFound("Account not found".into()))?;

    let storage = Arc::new(RwLock::new(SqlxPostgresStorage::new(
        state.db.clone(),
        did.clone(),
    )));

    let mut repo = Repo::load(storage, None)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("Repo load failed: {e}")))?;

    let delete_op = RecordWriteOp::Delete(rsky_repo::types::RecordDeleteOp {
        action: WriteOpAction::Delete,
        collection: req.collection,
        rkey: req.rkey,
    });

    let repo = repo
        .apply_writes(RecordWriteEnum::Single(delete_op), &account.keypair)
        .await
        .map_err(|e| crate::error::AppError::Internal(format!("deleteRecord failed: {e}")))?;

    let cid = repo.cid.to_string();
    let rev = repo.commit.rev.clone();

    Ok(Json(CommitInfo { cid, rev }))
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
    let account = PdsAccount::create(&state.db, &req.handle, &domain)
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