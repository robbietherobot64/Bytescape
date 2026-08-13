//! Firehose consumer — background task that reconciles pds_indexed_records
//! with pds_firehose_seq events.
//!
//! Design per AD-01 and the firehose postmortem:
//! - Poll every ~100ms for events after the stored consumer offset
//! - Process each op: create/update → decode block from CAR or IPLD store → upsert; delete → remove
//! - Advance offset in the SAME transaction as index writes (no gaps, no dupes on restart)
//! - Batch commits (one event, many ops) are handled atomically

use std::collections::HashMap;
use std::time::Duration;

use sqlx::PgPool;
use tokio::time::sleep;

use crate::appview::lexicons;
use crate::db::pds::{PdsConsumerOffsetRow, PdsFirehoseSeqRow, PdsIpldBlockRow};
use crate::error::{AppError, AppResult};
use crate::pds::car;
use crate::pds::cbor::{self, CborItem};
use crate::pds::cid::Cid;
use crate::pds::firehose_emit::FirehoseOp;

/// Poll interval for the firehose consumer.
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Maximum number of events to process per poll cycle.
const BATCH_SIZE: i64 = 100;

/// Start the firehose consumer as a background task.
///
/// Spawns a tokio task that runs indefinitely, polling for new firehose
/// events and reconciling the indexed records. The task handles its own
/// errors internally and logs them — it never panics.
pub fn start(pool: PgPool) {
    tokio::spawn(async move {
        tracing::info!("firehose consumer starting");
        loop {
            if let Err(e) = poll_cycle(&pool).await {
                tracing::error!(error = %e, "firehose consumer error in poll cycle");
                // Back off briefly on error to avoid tight error loops
                sleep(Duration::from_secs(1)).await;
            }
            sleep(POLL_INTERVAL).await;
        }
    });
}

/// Run a single poll cycle: fetch unprocessed events, index them, advance offset.
async fn poll_cycle(pool: &PgPool) -> AppResult<()> {
    let last_seq = PdsConsumerOffsetRow::get(pool).await.map_err(AppError::Database)?;

    // Fetch the next batch of events after the last processed seq
    let events = fetch_next_events(pool, last_seq, BATCH_SIZE).await?;

    if events.is_empty() {
        return Ok(());
    }

    tracing::debug!(
        count = events.len(),
        from_seq = last_seq + 1,
        "processing firehose events"
    );

    for event in &events {
        process_event(pool, event).await?;
    }

    Ok(())
}

/// Fetch the next batch of firehose events after `after_seq`.
async fn fetch_next_events(
    pool: &PgPool,
    after_seq: i64,
    limit: i64,
) -> Result<Vec<PdsFirehoseSeqRow>, sqlx::Error> {
    sqlx::query_as::<_, PdsFirehoseSeqRow>(
        "SELECT * FROM pds_firehose_seq WHERE seq > $1 ORDER BY seq ASC LIMIT $2",
    )
    .bind(after_seq)
    .bind(limit)
    .fetch_all(pool)
    .await
}

/// Process a single firehose event: decode ops, update index, advance offset.
///
/// All index writes and the offset update happen in a single transaction
/// so that restart recovery is clean: either the whole event is applied
/// or none of it is.
async fn process_event(pool: &PgPool, event: &PdsFirehoseSeqRow) -> AppResult<()> {
    // Decode the ops array from JSONB
    let ops: Vec<FirehoseOp> = serde_json::from_value(event.ops.clone())
        .map_err(|e| AppError::Internal(format!("failed to decode firehose ops: {e}")))?;

    // Build a CID→block map from the event's CAR slice for fast lookup
    let car_blocks = decode_car_blocks(&event.blocks)?;

    // Start a transaction for atomic index writes + offset advance
    let mut tx = pool.begin().await.map_err(AppError::Database)?;

    for op in &ops {
        process_op(&mut tx, event, op, &car_blocks).await?;
    }

    // Advance the consumer offset to this event's seq
    sqlx::query(
        "INSERT INTO pds_consumer_offset (id, last_seq, updated_at) \
         VALUES (1, $1, NOW()) \
         ON CONFLICT (id) DO UPDATE SET last_seq = $1, updated_at = NOW()",
    )
    .bind(event.seq)
    .execute(&mut *tx)
    .await
    .map_err(AppError::Database)?;

    tx.commit().await.map_err(AppError::Database)?;

    Ok(())
}

/// Process a single operation within a firehose event.
async fn process_op(
    tx: &mut sqlx::PgConnection,
    event: &PdsFirehoseSeqRow,
    op: &FirehoseOp,
    car_blocks: &HashMap<String, Vec<u8>>,
) -> AppResult<()> {
    // Split path into collection/rkey
    let (collection, rkey) = split_path(&op.path)?;

    match op.action.as_str() {
        "create" | "update" => {
            let cid_str = op.cid.as_ref().ok_or_else(|| {
                AppError::Internal(format!(
                    "create/update op missing cid: {}/{}",
                    collection, rkey
                ))
            })?;

            // Look up the block: first in CAR slice, then in pds_ipld_blocks
            let block_data = if let Some(data) = car_blocks.get(cid_str) {
                data.clone()
            } else {
                // Fallback: look up in pds_ipld_blocks
                let row = sqlx::query_as::<_, PdsIpldBlockRow>(
                    "SELECT * FROM pds_ipld_blocks WHERE cid = $1",
                )
                .bind(cid_str)
                .fetch_optional(&mut *tx)
                .await
                .map_err(AppError::Database)?;

                match row {
                    Some(r) => r.data,
                    None => {
                        tracing::warn!(
                            cid = %cid_str,
                            did = %event.did,
                            "block not found in CAR or IPLD store, skipping op"
                        );
                        return Ok(());
                    }
                }
            };

            // Decode DAG-CBOR block → JSON value
            let value_json = cbor_block_to_json(&block_data)?;

            // BYTES-49: seed the DID → handle cache from identity/profile
            // records, and maintain the denormalized custom-lexicon tables
            // (vault/events/marketplace/groups).
            match collection.as_str() {
                "com.atproto.identity" => {
                    let handle = value_json
                        .get("handle")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string());
                    if let Some(handle) = handle {
                        crate::appview::handle_resolver::upsert(
                            &mut *tx, &event.did, &handle, None,
                        )
                        .await?;
                    }
                }
                "app.bsky.actor.profile" => {
                    // AT Protocol profile records carry NO `handle` field
                    // (displayName/avatar only). Only upsert when a real
                    // handle is present — falling back to the DID string
                    // would clobber the correct handle (e.g. the one seeded
                    // at signup) with a "did:web:..." value and break
                    // handle ↔ DID resolution.
                    if let Some(handle) = value_json
                        .get("handle")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                    {
                        crate::appview::handle_resolver::upsert(
                            &mut *tx, &event.did, &handle, None,
                        )
                        .await?;
                    }
                }
                _ => {}
            }
            if lexicons::is_lexicon_collection(&collection) {
                lexicons::index_record(
                    &mut *tx,
                    &event.did,
                    &collection,
                    &rkey,
                    cid_str,
                    &value_json,
                )
                .await?;
            }

            // Upsert into pds_indexed_records
            sqlx::query(
                "INSERT INTO pds_indexed_records (did, collection, rkey, cid, value_json, rev, indexed_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, NOW()) \
                 ON CONFLICT (did, collection, rkey) \
                 DO UPDATE SET cid = $4, value_json = $5, rev = $6, indexed_at = NOW()",
            )
            .bind(&event.did)
            .bind(&collection)
            .bind(&rkey)
            .bind(cid_str)
            .bind(&value_json)
            .bind(&event.rev)
            .execute(&mut *tx)
            .await
            .map_err(AppError::Database)?;
        }
        "delete" => {
            sqlx::query(
                "DELETE FROM pds_indexed_records WHERE did = $1 AND collection = $2 AND rkey = $3",
            )
            .bind(&event.did)
            .bind(&collection)
            .bind(&rkey)
            .execute(&mut *tx)
            .await
            .map_err(AppError::Database)?;

            // BYTES-49: remove from denormalized lexicon tables too.
            if lexicons::is_lexicon_collection(&collection) {
                lexicons::delete_record(&mut *tx, &event.did, &collection, &rkey).await?;
            }
        }
        other => {
            tracing::warn!(
                action = other,
                did = %event.did,
                path = %op.path,
                "unknown firehose op action, skipping"
            );
        }
    }

    Ok(())
}

/// Split a firehose path ("collection/rkey") into its components.
fn split_path(path: &str) -> AppResult<(String, String)> {
    let parts: Vec<&str> = path.splitn(2, '/').collect();
    if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
        return Err(AppError::Internal(format!(
            "invalid firehose op path: {path}"
        )));
    }
    Ok((parts[0].to_string(), parts[1].to_string()))
}

/// Decode blocks from a CAR slice into a CID-string → block-data map.
fn decode_car_blocks(car_bytes: &[u8]) -> AppResult<HashMap<String, Vec<u8>>> {
    if car_bytes.is_empty() {
        return Ok(HashMap::new());
    }
    let (_roots, blocks) = car::decode_car(car_bytes)?;
    let mut map = HashMap::with_capacity(blocks.len());
    for (cid, data) in blocks {
        map.insert(cid.to_string(), data);
    }
    Ok(map)
}

/// Convert a record block to a serde_json::Value.
///
/// The write path (atproto_client.rs) serializes records as JSON bytes
/// via `serde_json::to_vec`, then labels the CID as dag-cbor for
/// content-addressing. So we must try JSON first, falling back to
/// actual DAG-CBOR decoding for blocks that genuinely are CBOR-encoded.
fn cbor_block_to_json(data: &[u8]) -> AppResult<serde_json::Value> {
    // Fast path: the write path stores records as JSON bytes
    if let Ok(value) = serde_json::from_slice::<serde_json::Value>(data) {
        return Ok(value);
    }
    // Fallback: actual DAG-CBOR (e.g. from external firehose events)
    let item = cbor::decode(data)?;
    cbor_item_to_json(&item)
}

/// Recursively convert a CborItem to a JSON value.
fn cbor_item_to_json(item: &CborItem) -> AppResult<serde_json::Value> {
    match item {
        CborItem::Unsigned(v) => Ok(serde_json::Value::Number((*v).into())),
        CborItem::Negative(v) => {
            Ok(serde_json::Value::Number((*v).into()))
        }
        CborItem::Bytes(b) => {
            // Byte strings in AT Protocol records are typically CID links
            // or binary data. Encode as base64 for JSON representation.
            use base64::Engine;
            let encoded = base64::engine::general_purpose::STANDARD.encode(b);
            Ok(serde_json::Value::String(encoded))
        }
        CborItem::Text(s) => Ok(serde_json::Value::String(s.clone())),
        CborItem::Array(items) => {
            let arr: Result<Vec<_>, _> = items.iter().map(cbor_item_to_json).collect();
            Ok(serde_json::Value::Array(arr?))
        }
        CborItem::Map(pairs) => {
            let mut map = serde_json::Map::new();
            for (k, v) in pairs {
                let key = match k {
                    CborItem::Text(s) => s.clone(),
                    other => {
                        // Non-string keys are rare in AT Protocol records;
                        // fall back to debug representation
                        format!("{other:?}")
                    }
                };
                map.insert(key, cbor_item_to_json(v)?);
            }
            Ok(serde_json::Value::Object(map))
        }
        CborItem::Tag(42, inner) => {
            // CID reference: decode the CID bytes to a string
            match inner.as_ref() {
                CborItem::Bytes(b) => {
                    let cid = Cid::from_bytes(b)?;
                    Ok(serde_json::Value::String(cid.to_string()))
                }
                _ => Err(AppError::Internal("tag 42 must wrap bytes".into())),
            }
        }
        CborItem::Tag(_tag, inner) => {
            // Other tags: recurse into the inner value
            cbor_item_to_json(inner)
        }
        CborItem::Bool(b) => Ok(serde_json::Value::Bool(*b)),
        CborItem::Null => Ok(serde_json::Value::Null),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_path() {
        let (c, r) = split_path("app.bsky.feed.post/abc123").unwrap();
        assert_eq!(c, "app.bsky.feed.post");
        assert_eq!(r, "abc123");
    }

    #[test]
    fn test_split_path_invalid() {
        assert!(split_path("no-slash").is_err());
        assert!(split_path("/rkey").is_err());
        assert!(split_path("collection/").is_err());
    }

    #[test]
    fn test_cbor_to_json_primitives() {
        // Text
        let cbor = cbor::encode(&cbor::text("hello"));
        let json = cbor_block_to_json(&cbor).unwrap();
        assert_eq!(json, serde_json::json!("hello"));

        // Unsigned
        let cbor = cbor::encode(&cbor::uint(42));
        let json = cbor_block_to_json(&cbor).unwrap();
        assert_eq!(json, serde_json::json!(42));

        // Bool
        let cbor = cbor::encode(&cbor::CborItem::Bool(true));
        let json = cbor_block_to_json(&cbor).unwrap();
        assert_eq!(json, serde_json::json!(true));

        // Null
        let cbor = cbor::encode(&cbor::null());
        let json = cbor_block_to_json(&cbor).unwrap();
        assert_eq!(json, serde_json::json!(null));
    }

    #[test]
    fn test_cbor_to_json_map() {
        // Keys sorted by CBOR-encoded bytes: text(0x64) < $type(0x65) < createdAt(0x69)
        let item = cbor::sorted_map(vec![
            (cbor::text("text"), cbor::text("Hello!")),
            (cbor::text("$type"), cbor::text("app.bsky.feed.post")),
            (cbor::text("createdAt"), cbor::text("2026-08-12T12:00:00Z")),
        ]);
        let cbor_bytes = cbor::encode(&item);
        let json = cbor_block_to_json(&cbor_bytes).unwrap();

        assert_eq!(json["$type"], "app.bsky.feed.post");
        assert_eq!(json["text"], "Hello!");
        assert_eq!(json["createdAt"], "2026-08-12T12:00:00Z");
    }

    #[test]
    fn test_cbor_to_json_cid_ref() {
        let cid = Cid::new_dag_cbor_sha256(b"test data");
        let item = cbor::cid_item(&cid);
        let cbor_bytes = cbor::encode(&item);
        let json = cbor_block_to_json(&cbor_bytes).unwrap();

        // CID should be serialized as a base32 string
        let cid_str = json.as_str().unwrap();
        assert!(cid_str.starts_with('b'));
        let parsed = Cid::from_string(cid_str).unwrap();
        assert_eq!(parsed, cid);
    }

    #[test]
    fn test_cbor_to_json_nested() {
        let item = cbor::sorted_map(vec![
            (cbor::text("$type"), cbor::text("app.bsky.feed.like")),
            (
                cbor::text("subject"),
                cbor::sorted_map(vec![
                    (cbor::text("cid"), cbor::text("bafyreiabc")),
                    (
                        cbor::text("uri"),
                        cbor::text("at://did:plc:other/app.bsky.feed.post/xyz"),
                    ),
                ]),
            ),
        ]);
        let cbor_bytes = cbor::encode(&item);
        let json = cbor_block_to_json(&cbor_bytes).unwrap();

        assert_eq!(json["$type"], "app.bsky.feed.like");
        assert_eq!(json["subject"]["cid"], "bafyreiabc");
    }

    /// The write path (atproto_client.rs) stores record blocks as JSON bytes
    /// via serde_json::to_vec, NOT DAG-CBOR. cbor_block_to_json must handle
    /// this — try JSON first, fall back to CBOR.
    #[test]
    fn test_json_bytes_decoded_first() {
        let record = serde_json::json!({
            "$type": "app.bsky.feed.post",
            "text": "Hello from JSON bytes",
            "createdAt": "2026-08-12T12:00:00Z"
        });
        let json_bytes = serde_json::to_vec(&record).unwrap();

        let decoded = cbor_block_to_json(&json_bytes).unwrap();
        assert_eq!(decoded["$type"], "app.bsky.feed.post");
        assert_eq!(decoded["text"], "Hello from JSON bytes");
    }

    /// CBOR-encoded blocks still work as fallback (e.g. from external relays).
    #[test]
    fn test_cbor_fallback_still_works() {
        // Keys sorted by CBOR-encoded bytes: text(0x64) < $type(0x65)
        let item = cbor::sorted_map(vec![
            (cbor::text("text"), cbor::text("CBOR encoded")),
            (cbor::text("$type"), cbor::text("app.bsky.feed.post")),
        ]);
        let cbor_bytes = cbor::encode(&item);
        let json = cbor_block_to_json(&cbor_bytes).unwrap();
        assert_eq!(json["$type"], "app.bsky.feed.post");
        assert_eq!(json["text"], "CBOR encoded");
    }
}
