//! Postgres-backed storage for the Bytescape-hosted PDS (AD-02:
//! `pds/storage.rs`).
//!
//! [`SqlxPostgresStorage`] is the persistence layer for PDS accounts and
//! the full repo storage (MST blocks, repo roots, firehose sequence).

use std::collections::{HashMap, VecDeque};

use uuid::Uuid;

use crate::db::pds::{PdsAccountRow, PdsIpldBlockRow, PdsRepoRootRow};
use crate::db::users::UserRow;
use crate::db::DbPool;
use crate::error::{AppError, AppResult};
use crate::pds::car;
use crate::pds::cid::Cid;
use crate::pds::commit::{self, Commit};
use crate::pds::firehose_emit::{self, FirehoseOp};
use crate::pds::mst::{self, InMemoryMst};
use crate::pds::tid;

/// Postgres-backed storage for PDS data.
#[derive(Debug, Clone)]
pub struct SqlxPostgresStorage {
    pool: DbPool,
}

impl SqlxPostgresStorage {
    /// Create storage bound to a connection pool.
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }

    /// The underlying connection pool.
    pub fn pool(&self) -> &DbPool {
        &self.pool
    }

    // ======================================================================
    // Account CRUD (existing)
    // ======================================================================

    /// Persist a new PDS account row.
    pub async fn create_pds_account(
        &self,
        did: &str,
        handle: &str,
        user_id: Uuid,
        signing_key_private: &[u8],
        signing_key_public: &str,
    ) -> AppResult<PdsAccountRow> {
        PdsAccountRow::create(
            &self.pool,
            did,
            handle,
            user_id,
            signing_key_private,
            signing_key_public,
        )
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(dbe) if dbe.code().as_deref() == Some("23505") => {
                AppError::Conflict(format!(
                    "handle {handle} or DID {did} is already registered"
                ))
            }
            _ => AppError::Database(e),
        })
    }

    /// Link a user row to its DID (writes `users.did`).
    pub async fn set_user_did(&self, user_id: Uuid, did: &str) -> AppResult<()> {
        UserRow::set_did(&self.pool, user_id, did)
            .await
            .map_err(AppError::Database)
    }

    /// Look up a PDS account by handle (canonicalized).
    pub async fn find_account_by_handle(&self, handle: &str) -> AppResult<Option<PdsAccountRow>> {
        PdsAccountRow::find_by_handle(&self.pool, handle)
            .await
            .map_err(AppError::Database)
    }

    /// Look up a PDS account by its full DID.
    pub async fn find_account_by_did(&self, did: &str) -> AppResult<Option<PdsAccountRow>> {
        PdsAccountRow::find_by_did(&self.pool, did)
            .await
            .map_err(AppError::Database)
    }

    /// Look up a PDS account by the owning user id.
    pub async fn find_account_by_user_id(
        &self,
        user_id: Uuid,
    ) -> AppResult<Option<PdsAccountRow>> {
        PdsAccountRow::find_by_user_id(&self.pool, user_id)
            .await
            .map_err(AppError::Database)
    }

    // ======================================================================
    // Block store (pds_ipld_blocks)
    // ======================================================================

    /// Store a block in the content-addressed block store.
    /// Returns silently if the block already exists (idempotent).
    pub async fn put_block(&self, cid: &Cid, did: &str, data: &[u8], rev: &str) -> AppResult<()> {
        PdsIpldBlockRow::put(&self.pool, &cid.to_string(), did, data, rev)
            .await
            .map_err(AppError::Database)
    }

    /// Retrieve a block by CID.
    pub async fn get_block(&self, cid: &Cid) -> AppResult<Option<Vec<u8>>> {
        match PdsIpldBlockRow::get(&self.pool, &cid.to_string())
            .await
            .map_err(AppError::Database)?
        {
            Some(row) => Ok(Some(row.data)),
            None => Ok(None),
        }
    }

    /// Get a block or return an error if not found.
    pub async fn get_block_required(&self, cid: &Cid) -> AppResult<Vec<u8>> {
        self.get_block(cid).await?.ok_or_else(|| {
            AppError::NotFound(format!("block not found: {cid}"))
        })
    }

    /// Check if a block exists.
    pub async fn block_exists(&self, cid: &Cid) -> AppResult<bool> {
        PdsIpldBlockRow::exists(&self.pool, &cid.to_string())
            .await
            .map_err(AppError::Database)
    }

    // ======================================================================
    // Repo roots (pds_repo_roots)
    // ======================================================================

    /// Get the current repo root for a DID.
    pub async fn get_repo_root(&self, did: &str) -> AppResult<Option<PdsRepoRootRow>> {
        PdsRepoRootRow::find_by_did(&self.pool, did)
            .await
            .map_err(AppError::Database)
    }

    /// Update the repo root for a DID.
    pub async fn set_repo_root(
        &self,
        did: &str,
        root_cid: &Cid,
        data_cid: &Cid,
        rev: &str,
    ) -> AppResult<()> {
        PdsRepoRootRow::upsert(
            &self.pool,
            did,
            &root_cid.to_string(),
            &data_cid.to_string(),
            rev,
        )
        .await
        .map_err(AppError::Database)
    }

    // ======================================================================
    // Indexed records (pds_indexed_records) — fast-path
    // ======================================================================

    /// Upsert a record into the fast-path index (read-after-write consistency).
    pub async fn index_record(
        &self,
        did: &str,
        collection: &str,
        rkey: &str,
        cid: &Cid,
        value: &serde_json::Value,
        rev: &str,
    ) -> AppResult<()> {
        crate::db::pds::PdsIndexedRecordRow::upsert(
            &self.pool,
            did,
            collection,
            rkey,
            &cid.to_string(),
            value,
            rev,
        )
        .await
        .map_err(AppError::Database)
    }

    /// Remove a record from the fast-path index.
    pub async fn deindex_record(
        &self,
        did: &str,
        collection: &str,
        rkey: &str,
    ) -> AppResult<()> {
        crate::db::pds::PdsIndexedRecordRow::delete(&self.pool, did, collection, rkey)
            .await
            .map_err(AppError::Database)
    }

    // ======================================================================
    // MST block loading (async, iterative)
    // ======================================================================

    /// Load all MST blocks reachable from a root CID.
    ///
    /// Walks the MST tree iteratively: loads a node, parses its CIDs,
    /// enqueues unseen children. Returns a CID→bytes map.
    async fn load_mst_blocks(
        &self,
        mst_root: &Cid,
        _did: &str,
    ) -> AppResult<HashMap<Cid, Vec<u8>>> {
        let mut block_map = HashMap::new();
        let mut queue = VecDeque::new();
        queue.push_back(mst_root.clone());

        while let Some(cid) = queue.pop_front() {
            if block_map.contains_key(&cid) {
                continue;
            }
            let data = self.get_block_required(&cid).await?;
            // Parse to find child CIDs (left subtree, entry right subtrees)
            if let Ok(node) = mst::decode_node(&data) {
                if let Some(ref left) = node.left {
                    if !block_map.contains_key(left) {
                        queue.push_back(left.clone());
                    }
                }
                for entry in &node.entries {
                    if let Some(ref tree) = entry.tree {
                        if !block_map.contains_key(tree) {
                            queue.push_back(tree.clone());
                        }
                    }
                }
            }
            block_map.insert(cid, data);
        }

        Ok(block_map)
    }

    // ======================================================================
    // Repo operations (high-level)
    // ======================================================================

    /// Apply a batch of write operations to a DID's repo.
    ///
    /// This is the core PDS write path:
    /// 1. Load current MST blocks async
    /// 2. Build InMemoryMst from the block map
    /// 3. Apply create/delete operations
    /// 4. Encode new MST blocks
    /// 5. Create and sign commit
    /// 6. Store all blocks
    /// 7. Update repo root
    /// 8. Emit firehose event
    /// 9. Fast-path index update
    ///
    /// Returns (commit_cid, rev).
    pub async fn apply_writes(
        &self,
        did: &str,
        signing_key: &[u8],
        writes: Vec<WriteOp>,
    ) -> AppResult<(Cid, String)> {
        // 1. Get current state
        let root = self.get_repo_root(did).await?;
        let (prev_root_cid, prev_data_cid, prev_rev) = match &root {
            Some(r) => {
                let root_cid = Cid::from_string(&r.root_cid)?;
                let data_cid = Cid::from_string(&r.data_cid)?;
                (Some(root_cid), Some(data_cid), Some(r.rev.clone()))
            }
            None => (None, None, None),
        };

        // 2. Load current MST (async, iterative)
        let mut mst = match &prev_data_cid {
            Some(data_cid) => {
                let block_map = self.load_mst_blocks(data_cid, did).await?;
                InMemoryMst::from_blocks(data_cid, &block_map)?
            }
            None => InMemoryMst::new(),
        };

        // 3. Apply operations
        let rev = tid::generate_tid();
        let mut ops = Vec::new();
        let mut indexed_records = Vec::new();

        for write in &writes {
            let path = format!("{}/{}", write.collection, write.rkey);
            match write.op_type {
                WriteOpType::Create | WriteOpType::Update => {
                    let cid = Cid::new_dag_cbor_sha256(&write.value_bytes);
                    // Store the record block
                    self.put_block(&cid, did, &write.value_bytes, &rev).await?;
                    mst.put(&path, cid.clone());
                    ops.push(FirehoseOp {
                        path: path.clone(),
                        action: if write.op_type == WriteOpType::Create {
                            "create".to_string()
                        } else {
                            "update".to_string()
                        },
                        cid: Some(cid.to_string()),
                    });
                    indexed_records.push(IndexedRecord {
                        did: did.to_string(),
                        collection: write.collection.clone(),
                        rkey: write.rkey.clone(),
                        cid: cid.to_string(),
                        value_json: serde_json::from_slice(&write.value_bytes)
                            .unwrap_or(serde_json::Value::Null),
                    });
                }
                WriteOpType::Delete => {
                    mst.delete(&path);
                    ops.push(FirehoseOp {
                        path: path.clone(),
                        action: "delete".to_string(),
                        cid: None,
                    });
                    self.deindex_record(did, &write.collection, &write.rkey)
                        .await?;
                }
            }
        }

        // 4. Encode MST blocks
        let (data_cid, mst_blocks) = mst.to_blocks()?;
        let mut all_blocks = mst_blocks;

        // 5. Create and sign commit
        let commit = Commit {
            did: did.to_string(),
            version: 3,
            rev: rev.clone(),
            prev: prev_root_cid,
            data: data_cid.clone(),
        };

        let signed = commit::sign_commit(&commit, signing_key)?;
        let signed_bytes = commit::encode_signed_commit(&signed);
        let commit_cid = Cid::new_dag_cbor_sha256(&signed_bytes);

        // Add commit block to the set
        all_blocks.push((commit_cid.clone(), signed_bytes));

        // 6. Store all new blocks (idempotent — skips existing)
        for (cid, data) in &all_blocks {
            if !self.block_exists(cid).await? {
                self.put_block(cid, did, data, &rev).await?;
            }
        }

        // 7. Update repo root
        self.set_repo_root(did, &commit_cid, &data_cid, &rev)
            .await?;

        // 8. Build CAR for firehose (all diff blocks)
        let car_bytes = car::encode_car(&commit_cid, &all_blocks);

        // 9. Emit firehose event
        firehose_emit::emit_commit(
            &self.pool,
            did,
            &commit_cid.to_string(),
            &rev,
            prev_rev.as_deref(),
            prev_data_cid.as_ref().map(|c| c.to_string()).as_deref(),
            ops,
            &car_bytes,
        )
        .await?;

        // 10. Fast-path index updates
        for rec in &indexed_records {
            self.index_record(
                &rec.did,
                &rec.collection,
                &rec.rkey,
                &Cid::from_string(&rec.cid)?,
                &rec.value_json,
                &rev,
            )
            .await?;
        }

        Ok((commit_cid, rev))
    }

    /// Export a DID's repo as a CAR file.
    ///
    /// Returns the CAR bytes containing the commit root and all blocks.
    pub async fn export_repo_car(&self, did: &str) -> AppResult<Vec<u8>> {
        let root = self.get_repo_root(did).await?.ok_or_else(|| {
            AppError::NotFound(format!("no repo for DID {did}"))
        })?;

        let root_cid = Cid::from_string(&root.root_cid)?;

        // Collect all blocks for this DID
        let rows = sqlx::query_as::<_, PdsIpldBlockRow>(
            "SELECT * FROM pds_ipld_blocks WHERE did = $1",
        )
        .bind(did)
        .fetch_all(&self.pool)
        .await
        .map_err(AppError::Database)?;

        let blocks: Vec<(Cid, Vec<u8>)> = rows
            .iter()
            .filter_map(|r| {
                Cid::from_string(&r.cid)
                    .ok()
                    .map(|cid| (cid, r.data.clone()))
            })
            .collect();

        Ok(car::encode_car(&root_cid, &blocks))
    }
}

// ============================================================================
// Write operation types
// ============================================================================

/// Type of write operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteOpType {
    Create,
    Update,
    Delete,
}

/// A single write operation to apply to a repo.
#[derive(Debug, Clone)]
pub struct WriteOp {
    pub collection: String,
    pub rkey: String,
    pub op_type: WriteOpType,
    /// The dag-cbor-encoded record value (empty for deletes).
    pub value_bytes: Vec<u8>,
}

impl WriteOp {
    pub fn create(collection: &str, rkey: &str, value_bytes: Vec<u8>) -> Self {
        Self {
            collection: collection.to_string(),
            rkey: rkey.to_string(),
            op_type: WriteOpType::Create,
            value_bytes,
        }
    }

    pub fn update(collection: &str, rkey: &str, value_bytes: Vec<u8>) -> Self {
        Self {
            collection: collection.to_string(),
            rkey: rkey.to_string(),
            op_type: WriteOpType::Update,
            value_bytes,
        }
    }

    pub fn delete(collection: &str, rkey: &str) -> Self {
        Self {
            collection: collection.to_string(),
            rkey: rkey.to_string(),
            op_type: WriteOpType::Delete,
            value_bytes: Vec::new(),
        }
    }
}

/// Internal helper for tracking indexed records during apply_writes.
struct IndexedRecord {
    did: String,
    collection: String,
    rkey: String,
    cid: String,
    value_json: serde_json::Value,
}
