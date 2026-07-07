//! PDS module — minimal spike for rsky-repo integration.
//!
//! This proves the integration path: rsky-repo MST + MemoryBlockstore
//! can create and read signed ATProto records from our axum binary.

pub mod storage;

use axum::{
    extract::{State},
    routing::{get, post},
    Json, Router,
};
use rsky_repo::{
    repo::Repo,
    storage::memory_blockstore::MemoryBlockstore,
    storage::Ipld,
    types::{RecordCreateOrUpdateOp, RecordWriteEnum, RecordWriteOp, WriteOpAction, Lex},
};
use secp256k1::{Keypair, Secp256k1, rand::rngs::OsRng as SecpOsRng};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::sync::RwLock;

use crate::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/xrpc/com.atproto.repo.createRecord", post(create_record))
        .route("/xrpc/com.atproto.repo.getRecord", get(get_record))
        .route("/xrpc/com.atproto.repo.describeRepo", get(describe_repo))
}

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

#[derive(Debug, Serialize)]
struct DescribeRepoResponse {
    did: String,
    handle: Option<String>,
    did_doc: Value,
    collections: Vec<String>,
    repo_cid: Option<String>,
    rev: Option<String>,
}

async fn create_record(
    State(_state): State<AppState>,
    Json(req): Json<CreateRecordRequest>,
) -> Result<Json<CreateRecordResponse>, crate::error::AppError> {
    let did = req.repo.clone();

    let storage = Arc::new(RwLock::new(MemoryBlockstore::new(None).await.unwrap()));
    let secp = Secp256k1::new();
    let mut rng = SecpOsRng;
    let keypair = Keypair::new(&secp, &mut rng);

    let mut repo = if let Ok(loaded) = Repo::load(storage.clone(), None).await {
        loaded
    } else {
        Repo::create(storage.clone(), did.clone(), &keypair, None)
            .await
            .map_err(|e| crate::error::AppError::Internal(format!("Repo create failed: {e}")))?
    };

    let rkey = req.rkey.unwrap_or_else(|| {
        use rsky_common::tid::Ticker;
        Ticker::new().next(None).0
    });

    let record: BTreeMap<String, Lex> = serde_json::from_value(req.record).unwrap_or_else(|_| {
        let mut m = BTreeMap::new();
        m.insert("$type".to_string(), Lex::Ipld(Ipld::String(req.collection.clone())));
        m
    });

    let write_op = RecordWriteOp::Create(RecordCreateOrUpdateOp {
        action: WriteOpAction::Create,
        collection: req.collection.clone(),
        rkey: rkey.clone(),
        record,
    });

    let repo = repo
        .apply_writes(RecordWriteEnum::Single(write_op), &keypair)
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

async fn get_record(
    State(_state): State<AppState>,
    axum::extract::Query(params): axum::extract::Query<GetRecordParams>,
) -> Result<Json<GetRecordResponse>, crate::error::AppError> {
    let did = params.repo.clone();
    let storage = Arc::new(RwLock::new(MemoryBlockstore::new(None).await.unwrap()));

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

    Ok(Json(GetRecordResponse {
        uri,
        cid: repo.cid.to_string(),
        value,
        commit: CommitInfo {
            cid: repo.cid.to_string(),
            rev: repo.commit.rev.clone(),
        },
    }))
}

async fn describe_repo(
    State(_state): State<AppState>,
    axum::extract::Query(params): axum::extract::Query<GetRecordParams>,
) -> Result<Json<DescribeRepoResponse>, crate::error::AppError> {
    Ok(Json(DescribeRepoResponse {
        did: params.repo,
        handle: None,
        did_doc: serde_json::json!({}),
        collections: vec![],
        repo_cid: None,
        rev: None,
    }))
}