//! Firehose emit — records commit events to pds_firehose_seq and notifies subscribers.

use anyhow::Result;
use rsky_repo::types::{CommitData, CommitAction};
use serde_json::{json, Value};
use sqlx::PgPool;

/// A firehose event ready to be sent to subscribers.
#[derive(Debug, Clone)]
pub struct FirehoseEvent {
    pub seq: i64,
    pub did: String,
    pub commit_cid: String,
    pub prev_cid: Option<String>,
    pub rev: String,
    pub ops: Vec<Value>,
    pub blocks: Vec<u8>,
    pub time: chrono::DateTime<chrono::Utc>,
}

/// Record a firehose event in the sequence table.
/// Called after a successful repo commit.
pub async fn emit_commit(
    pool: &PgPool,
    did: &str,
    commit: &CommitData,
    ops: Vec<(CommitAction, String, Option<lexicon_cid::Cid>)>,
) -> Result<FirehoseEvent> {
    // Serialize the relevant blocks into a CAR-like byte array
    // For firehose, we send the blocks that are needed to verify the commit
    let blocks_bytes = serialize_blocks_car(&commit.relevant_blocks);

    // Build ops JSON
    let ops_json: Vec<Value> = ops
        .iter()
        .map(|(action, path, cid)| {
            json!({
                "path": path,
                "action": match action {
                    CommitAction::Create => "create",
                    CommitAction::Update => "update",
                    CommitAction::Delete => "delete",
                },
                "cid": cid.as_ref().map(|c| c.to_string()),
            })
        })
        .collect();

    let time = chrono::Utc::now();

    // Insert into pds_firehose_seq — seq is auto-incremented
    let row: (i64,) = sqlx::query_as(
        "INSERT INTO pds_firehose_seq (did, commit_cid, prev_cid, rev, ops, blocks, time)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         RETURNING seq",
    )
    .bind(did)
    .bind(commit.cid.to_string())
    .bind(commit.prev.as_ref().map(|c| c.to_string()))
    .bind(&commit.rev)
    .bind(sqlx::types::Json(&ops_json))
    .bind(&blocks_bytes)
    .bind(time)
    .fetch_one(pool)
    .await?;

    let event = FirehoseEvent {
        seq: row.0,
        did: did.to_string(),
        commit_cid: commit.cid.to_string(),
        prev_cid: commit.prev.as_ref().map(|c| c.to_string()),
        rev: commit.rev.clone(),
        ops: ops_json,
        blocks: blocks_bytes,
        time,
    };

    // Notify subscribers via PostgreSQL LISTEN/NOTIFY
    sqlx::query("SELECT pg_notify('firehose', $1)")
        .bind(event.seq.to_string())
        .execute(pool)
        .await?;

    Ok(event)
}

/// Serialize a BlockMap into a CAR-like byte array.
/// Format: [header_chunk] [block_chunk...] where each chunk is uvarint-length-prefixed.
fn serialize_blocks_car(blocks: &rsky_repo::block_map::BlockMap) -> Vec<u8> {
    use std::io::Write;

    let mut out = Vec::new();

    // CAR header: {version: 1, roots: []}
    let header = serde_ipld_dagcbor::to_vec(&serde_json::json!({
        "version": 1u8,
        "roots": []
    }))
    .unwrap_or_default();

    // Write header chunk: uvarint(len) + data
    write_uvarint(&mut out, header.len() as u64);
    out.extend_from_slice(&header);

    // Write each block chunk: uvarint(len) + cid_bytes + block_data
    for (cid_str, data) in blocks.map.iter() {
        let cid = lexicon_cid::Cid::try_from(cid_str.as_str())
            .unwrap_or_else(|_| panic!("Invalid CID in BlockMap: {}", cid_str));
        let cid_bytes = cid.to_bytes();
        let chunk_len = cid_bytes.len() + data.0.len();
        write_uvarint(&mut out, chunk_len as u64);
        out.extend_from_slice(&cid_bytes);
        out.extend_from_slice(&data.0);
    }

    out
}

fn write_uvarint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}