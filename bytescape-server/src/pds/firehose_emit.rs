//! Firehose event emission for PDS commits.
//!
//! Every commit writes a row to `pds_firehose_seq` containing:
//! - The commit CID, revision, and chain pointers
//! - The operations performed (path, action, CID)
//! - A CAR slice of the new/changed blocks
//!
//! WebSocket subscribeRepos streaming is a later story.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;

use crate::db::pds::PdsFirehoseSeqRow;
use crate::error::{AppError, AppResult};

/// A single operation in a firehose event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FirehoseOp {
    /// Record path: "collection/rkey"
    pub path: String,
    /// Action: "create", "update", or "delete"
    pub action: String,
    /// Record CID (None for deletes).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cid: Option<String>,
}

/// Result of emitting a firehose event.
#[derive(Debug, Clone)]
pub struct FirehoseEmitResult {
    /// The assigned sequence number.
    pub seq: i64,
}

/// Emit a firehose event for a commit.
///
/// Appends a row to `pds_firehose_seq` with the commit metadata,
/// operations, and a CAR-encoded slice of blocks.
pub async fn emit_commit(
    pool: &PgPool,
    did: &str,
    commit_cid: &str,
    rev: &str,
    since: Option<&str>,
    prev_data_cid: Option<&str>,
    ops: Vec<FirehoseOp>,
    car_blocks: &[u8],
) -> AppResult<FirehoseEmitResult> {
    let ops_json = serde_json::to_value(&ops)
        .map_err(|e| AppError::Internal(format!("failed to serialize ops: {e}")))?;

    let seq = PdsFirehoseSeqRow::insert(
        pool,
        did,
        commit_cid,
        rev,
        since,
        prev_data_cid,
        &ops_json,
        car_blocks,
    )
    .await
    .map_err(AppError::Database)?;

    tracing::debug!(
        seq = seq,
        did = did,
        commit_cid = commit_cid,
        rev = rev,
        ops_count = ops.len(),
        "emitted firehose event"
    );

    Ok(FirehoseEmitResult { seq })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_firehose_op_serialization() {
        let op = FirehoseOp {
            path: "app.bsky.feed.post/abc123".to_string(),
            action: "create".to_string(),
            cid: Some("bafyreiabc123".to_string()),
        };

        let json = serde_json::to_value(&op).unwrap();
        assert_eq!(json["path"], "app.bsky.feed.post/abc123");
        assert_eq!(json["action"], "create");
        assert_eq!(json["cid"], "bafyreiabc123");
    }

    #[test]
    fn test_firehose_op_delete_no_cid() {
        let op = FirehoseOp {
            path: "app.bsky.feed.post/abc123".to_string(),
            action: "delete".to_string(),
            cid: None,
        };

        let json = serde_json::to_value(&op).unwrap();
        assert!(json.get("cid").is_none() || json["cid"].is_null());
    }
}
