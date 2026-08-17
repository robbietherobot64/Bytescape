//! Firehose consumer — background task that reads our own firehose events
//! and writes derived index data to pds_indexed_records.

use anyhow::Result;
use sqlx::PgPool;
use std::sync::Arc;
use tokio::sync::Notify;

/// Spawn the firehose consumer as a background task.
/// It reads from pds_firehose_seq, processes events, and writes to pds_indexed_records.
pub fn spawn(pool: PgPool, shutdown: Arc<Notify>) {
    tokio::spawn(async move {
        tracing::info!("Firehose consumer started");

        // Get last consumed offset
        let last_seq: i64 = sqlx::query_scalar(
            "SELECT last_seq FROM pds_consumer_offset WHERE id = 1",
        )
        .fetch_one(&pool)
        .await
        .unwrap_or(0);

        tracing::info!("Firehose consumer starting from seq {}", last_seq);

        let mut current_seq = last_seq;

        loop {
            tokio::select! {
                _ = shutdown.notified() => {
                    tracing::info!("Firehose consumer shutting down");
                    break;
                }
                _ = tokio::time::sleep(tokio::time::Duration::from_millis(100)) => {
                    // Poll for new events
                    match fetch_events(&pool, current_seq).await {
                        Ok(events) => {
                            if events.is_empty() {
                                continue;
                            }
                            for event in events {
                                match process_event(&pool, &event).await {
                                    Ok(_) => {
                                        current_seq = event.seq;
                                        update_offset(&pool, current_seq).await.ok();
                                    }
                                    Err(e) => {
                                        tracing::error!("Firehose consumer error processing seq {}: {}", event.seq, e);
                                        // Don't advance offset on error — retry next poll
                                        break;
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            tracing::error!("Firehose consumer fetch error: {}", e);
                        }
                    }
                }
            }
        }
    });
}

#[derive(Debug, Clone)]
pub struct FirehoseRow {
    pub seq: i64,
    pub did: String,
    pub commit_cid: String,
    pub prev_cid: Option<String>,
    pub rev: String,
    pub ops: serde_json::Value,
    pub blocks: Vec<u8>,
}

async fn fetch_events(pool: &PgPool, after_seq: i64) -> Result<Vec<FirehoseRow>> {
    let rows = sqlx::query_as::<_, (i64, String, String, Option<String>, String, serde_json::Value, Vec<u8>)>(
        "SELECT seq, did, commit_cid, prev_cid, rev, ops, blocks
         FROM pds_firehose_seq
         WHERE seq > $1
         ORDER BY seq ASC
         LIMIT 100",
    )
    .bind(after_seq)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|(seq, did, commit_cid, prev_cid, rev, ops, blocks)| FirehoseRow {
            seq,
            did,
            commit_cid,
            prev_cid,
            rev,
            ops,
            blocks,
        })
        .collect())
}

async fn process_event(pool: &PgPool, event: &FirehoseRow) -> Result<()> {
    let empty_vec = vec![];
    let ops = event.ops.as_array().unwrap_or(&empty_vec);

    for op in ops {
        let path = op.get("path").and_then(|v| v.as_str()).unwrap_or("");
        let action = op.get("action").and_then(|v| v.as_str()).unwrap_or("");
        let cid = op.get("cid").and_then(|v| v.as_str());

        // Parse path into collection/rkey
        let parts: Vec<&str> = path.splitn(2, '/').collect();
        if parts.len() != 2 {
            continue;
        }
        let collection = parts[0];
        let rkey = parts[1];

        match action {
            "create" | "update" => {
                if let Some(cid_str) = cid {
                    // Decode the record from the CAR blocks
                    let value_json = decode_record_from_car(&event.blocks, cid_str);

                    sqlx::query(
                        "INSERT INTO pds_indexed_records (did, collection, rkey, cid, value_json, rev)
                         VALUES ($1, $2, $3, $4, $5, $6)
                         ON CONFLICT (did, collection, rkey)
                         DO UPDATE SET cid = $4, value_json = $5, rev = $6, indexed_at = NOW()",
                    )
                    .bind(&event.did)
                    .bind(collection)
                    .bind(rkey)
                    .bind(cid_str)
                    .bind(sqlx::types::Json(&value_json))
                    .bind(&event.rev)
                    .execute(pool)
                    .await?;
                }
            }
            "delete" => {
                sqlx::query(
                    "DELETE FROM pds_indexed_records
                     WHERE did = $1 AND collection = $2 AND rkey = $3",
                )
                .bind(&event.did)
                .bind(collection)
                .bind(rkey)
                .execute(pool)
                .await?;
            }
            _ => {}
        }
    }

    Ok(())
}

async fn update_offset(pool: &PgPool, seq: i64) -> Result<()> {
    sqlx::query(
        "UPDATE pds_consumer_offset SET last_seq = $1, updated_at = NOW() WHERE id = 1",
    )
    .bind(seq)
    .execute(pool)
    .await?;
    Ok(())
}

/// Decode a record from CAR-encoded blocks by CID.
/// The CAR format is: [header_chunk] [block_chunk...] where each chunk is uvarint-length-prefixed.
/// Each block chunk is: [cid_bytes] [block_data].
fn decode_record_from_car(blocks: &[u8], target_cid: &str) -> serde_json::Value {
    use std::io::{Cursor, Read};

    let mut reader = Cursor::new(blocks);

    // Read CAR header chunk (skip it)
    if let Ok(header_len) = read_uvarint(&mut reader) {
        let mut header = vec![0u8; header_len as usize];
        let _ = reader.read_exact(&mut header);
    }

    // Read block chunks
    while let Ok(chunk_len) = read_uvarint(&mut reader) {
        let mut chunk = vec![0u8; chunk_len as usize];
        if reader.read_exact(&mut chunk).is_err() {
            break;
        }

        // Parse CID from chunk
        let mut chunk_reader = Cursor::new(&chunk);
        let cid_result: Result<lexicon_cid::Cid, _> = lexicon_cid::Cid::read_bytes(&mut chunk_reader);
        match cid_result {
            Ok(cid) => {
                if cid.to_string() == target_cid {
                    // Found the target block — decode as DAG-CBOR
                    let remaining = &chunk[chunk_reader.position() as usize..];
                    if let Ok(value) = serde_ipld_dagcbor::from_reader::<serde_json::Value, _>(&mut Cursor::new(remaining)) {
                        return value;
                    }
                }
            }
            Err(_) => continue,
        }
    }

    // Fallback: if we can't decode, store the CID reference
    serde_json::json!({"cid": target_cid})
}

fn read_uvarint(reader: &mut std::io::Cursor<&[u8]>) -> Result<u64, std::io::Error> {
    use std::io::Read;

    let mut out: u64 = 0;
    let mut buf = [0u8; 1];
    let mut i = 0;

    while reader.read(&mut buf).map(|n| n > 0).unwrap_or(false) {
        let b = buf[0] as u64;
        let k = b & 0x7F;
        out |= k << (i * 7);

        if b & 0x80 == 0 {
            return Ok(out);
        }
        i += 1;
        if i > 9 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "uvarint too long"));
        }
    }

    Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "uvarint eof"))
}