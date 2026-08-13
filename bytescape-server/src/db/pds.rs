#![allow(dead_code)]

use sqlx::{FromRow, PgPool};
use uuid::Uuid;

/// PDS account row. Maps to `pds_accounts` table.
/// Only Bytescape-hosted users have a row here.
#[derive(Debug, Clone, FromRow)]
pub struct PdsAccountRow {
    pub did: String,
    pub handle: String,
    pub user_id: Uuid,
    pub signing_key_private: Vec<u8>,
    pub signing_key_public: String,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl PdsAccountRow {
    pub async fn create(
        pool: &PgPool,
        did: &str,
        handle: &str,
        user_id: Uuid,
        signing_key_private: &[u8],
        signing_key_public: &str,
    ) -> Result<Self, sqlx::Error> {
        sqlx::query_as(
            "INSERT INTO pds_accounts (did, handle, user_id, signing_key_private, signing_key_public)
             VALUES ($1, $2, $3, $4, $5) RETURNING *",
        )
        .bind(did)
        .bind(handle)
        .bind(user_id)
        .bind(signing_key_private)
        .bind(signing_key_public)
        .fetch_one(pool)
        .await
    }

    pub async fn find_by_did(pool: &PgPool, did: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM pds_accounts WHERE did = $1")
            .bind(did)
            .fetch_optional(pool)
            .await
    }

    pub async fn find_by_handle(pool: &PgPool, handle: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM pds_accounts WHERE handle = $1")
            .bind(handle)
            .fetch_optional(pool)
            .await
    }

    pub async fn find_by_user_id(pool: &PgPool, user_id: Uuid) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM pds_accounts WHERE user_id = $1")
            .bind(user_id)
            .fetch_optional(pool)
            .await
    }
}

/// PDS IPLD block row. Content-addressed storage.
#[derive(Debug, Clone, FromRow)]
pub struct PdsIpldBlockRow {
    pub cid: String,
    pub did: String,
    pub data: Vec<u8>,
    pub rev: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

impl PdsIpldBlockRow {
    pub async fn put(
        pool: &PgPool,
        cid: &str,
        did: &str,
        data: &[u8],
        rev: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("INSERT INTO pds_ipld_blocks (cid, did, data, rev) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING")
            .bind(cid)
            .bind(did)
            .bind(data)
            .bind(rev)
            .execute(pool)
            .await?;
        Ok(())
    }

    pub async fn get(pool: &PgPool, cid: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM pds_ipld_blocks WHERE cid = $1")
            .bind(cid)
            .fetch_optional(pool)
            .await
    }

    pub async fn exists(pool: &PgPool, cid: &str) -> Result<bool, sqlx::Error> {
        let row: (bool,) = sqlx::query_as("SELECT EXISTS(SELECT 1 FROM pds_ipld_blocks WHERE cid = $1)")
            .bind(cid)
            .fetch_one(pool)
            .await?;
        Ok(row.0)
    }
}

/// PDS repo root row. Tracks current repo state.
#[derive(Debug, Clone, FromRow)]
pub struct PdsRepoRootRow {
    pub did: String,
    pub root_cid: String,
    pub data_cid: String,
    pub rev: String,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl PdsRepoRootRow {
    pub async fn upsert(
        pool: &PgPool,
        did: &str,
        root_cid: &str,
        data_cid: &str,
        rev: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO pds_repo_roots (did, root_cid, data_cid, rev, updated_at)
             VALUES ($1, $2, $3, $4, NOW())
             ON CONFLICT (did) DO UPDATE SET root_cid = $2, data_cid = $3, rev = $4, updated_at = NOW()",
        )
        .bind(did)
        .bind(root_cid)
        .bind(data_cid)
        .bind(rev)
        .execute(pool)
        .await?;
        Ok(())
    }

    pub async fn find_by_did(pool: &PgPool, did: &str) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM pds_repo_roots WHERE did = $1")
            .bind(did)
            .fetch_optional(pool)
            .await
    }
}

/// PDS indexed record row. Generic record index.
#[derive(Debug, Clone, FromRow)]
pub struct PdsIndexedRecordRow {
    pub id: i64,
    pub did: String,
    pub collection: String,
    pub rkey: String,
    pub cid: String,
    pub value_json: serde_json::Value,
    pub rev: String,
    pub indexed_at: chrono::DateTime<chrono::Utc>,
}

impl PdsIndexedRecordRow {
    pub async fn upsert<'e, E>(
        executor: E,
        did: &str,
        collection: &str,
        rkey: &str,
        cid: &str,
        value_json: &serde_json::Value,
        rev: &str,
    ) -> Result<(), sqlx::Error>
    where
        E: sqlx::PgExecutor<'e>,
    {
        sqlx::query(
            "INSERT INTO pds_indexed_records (did, collection, rkey, cid, value_json, rev, indexed_at)
             VALUES ($1, $2, $3, $4, $5, $6, NOW())
             ON CONFLICT (did, collection, rkey) DO UPDATE SET cid = $4, value_json = $5, rev = $6, indexed_at = NOW()",
        )
        .bind(did)
        .bind(collection)
        .bind(rkey)
        .bind(cid)
        .bind(value_json)
        .bind(rev)
        .execute(executor)
        .await?;
        Ok(())
    }

    pub async fn find(
        pool: &PgPool,
        did: &str,
        collection: &str,
        rkey: &str,
    ) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM pds_indexed_records WHERE did = $1 AND collection = $2 AND rkey = $3")
            .bind(did)
            .bind(collection)
            .bind(rkey)
            .fetch_optional(pool)
            .await
    }

    pub async fn list_by_did_collection(
        pool: &PgPool,
        did: &str,
        collection: &str,
        limit: i64,
        cursor: Option<&str>,
    ) -> Result<Vec<Self>, sqlx::Error> {
        match cursor {
            Some(c) => sqlx::query_as(
                "SELECT * FROM pds_indexed_records WHERE did = $1 AND collection = $2 AND rkey < $3 ORDER BY rkey DESC LIMIT $4"
            )
            .bind(did).bind(collection).bind(c).bind(limit)
            .fetch_all(pool).await,
            None => sqlx::query_as(
                "SELECT * FROM pds_indexed_records WHERE did = $1 AND collection = $2 ORDER BY rkey DESC LIMIT $3"
            )
            .bind(did).bind(collection).bind(limit)
            .fetch_all(pool).await,
        }
    }

    /// List records matching a collection prefix for a DID.
    ///
    /// The prefix is matched with `collection LIKE prefix || '%'`, which uses
    /// the existing `idx_pds_indexed_records_collection` index.
    /// Returns records across all matching collections, ordered by rkey DESC.
    pub async fn list_by_did_prefix(
        pool: &PgPool,
        did: &str,
        prefix: &str,
        limit: i64,
        cursor: Option<&str>,
    ) -> Result<Vec<Self>, sqlx::Error> {
        match cursor {
            Some(c) => sqlx::query_as(
                "SELECT * FROM pds_indexed_records \
                 WHERE did = $1 AND collection LIKE $2 AND rkey < $3 \
                 ORDER BY rkey DESC LIMIT $4",
            )
            .bind(did)
            .bind(format!("{prefix}%"))
            .bind(c)
            .bind(limit)
            .fetch_all(pool)
            .await,
            None => sqlx::query_as(
                "SELECT * FROM pds_indexed_records \
                 WHERE did = $1 AND collection LIKE $2 \
                 ORDER BY rkey DESC LIMIT $3",
            )
            .bind(did)
            .bind(format!("{prefix}%"))
            .bind(limit)
            .fetch_all(pool)
            .await,
        }
    }

    /// Count records grouped by collection, filtered by prefix.
    ///
    /// Returns (collection, count) pairs for each matching collection.
    pub async fn count_by_did_prefix(
        pool: &PgPool,
        did: &str,
        prefix: &str,
    ) -> Result<Vec<(String, i64)>, sqlx::Error> {
        sqlx::query_as(
            "SELECT collection, COUNT(*) as count \
             FROM pds_indexed_records \
             WHERE did = $1 AND collection LIKE $2 \
             GROUP BY collection \
             ORDER BY collection",
        )
        .bind(did)
        .bind(format!("{prefix}%"))
        .fetch_all(pool)
        .await
    }

    /// List all distinct collections for a DID that match a prefix.
    pub async fn collections_by_prefix(
        pool: &PgPool,
        did: &str,
        prefix: &str,
    ) -> Result<Vec<String>, sqlx::Error> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT DISTINCT collection FROM pds_indexed_records \
             WHERE did = $1 AND collection LIKE $2 \
             ORDER BY collection",
        )
        .bind(did)
        .bind(format!("{prefix}%"))
        .fetch_all(pool)
        .await?;

        Ok(rows.into_iter().map(|r| r.0).collect())
    }

    pub async fn delete<'e, E>(
        executor: E,
        did: &str,
        collection: &str,
        rkey: &str,
    ) -> Result<(), sqlx::Error>
    where
        E: sqlx::PgExecutor<'e>,
    {
        sqlx::query("DELETE FROM pds_indexed_records WHERE did = $1 AND collection = $2 AND rkey = $3")
            .bind(did)
            .bind(collection)
            .bind(rkey)
            .execute(executor)
            .await?;
        Ok(())
    }
}

/// PDS firehose sequence row. Each commit emits one row.
#[derive(Debug, Clone, FromRow)]
pub struct PdsFirehoseSeqRow {
    pub seq: i64,
    pub did: String,
    pub commit_cid: String,
    pub rev: String,
    pub since: Option<String>,
    pub prev_data_cid: Option<String>,
    pub ops: serde_json::Value,
    pub blocks: Vec<u8>,
    pub time: chrono::DateTime<chrono::Utc>,
}

impl PdsFirehoseSeqRow {
    /// Insert a firehose event row. Returns the assigned sequence number.
    pub async fn insert(
        pool: &PgPool,
        did: &str,
        commit_cid: &str,
        rev: &str,
        since: Option<&str>,
        prev_data_cid: Option<&str>,
        ops: &serde_json::Value,
        blocks: &[u8],
    ) -> Result<i64, sqlx::Error> {
        let row: (i64,) = sqlx::query_as(
            "INSERT INTO pds_firehose_seq (did, commit_cid, rev, since, prev_data_cid, ops, blocks)
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING seq",
        )
        .bind(did)
        .bind(commit_cid)
        .bind(rev)
        .bind(since)
        .bind(prev_data_cid)
        .bind(ops)
        .bind(blocks)
        .fetch_one(pool)
        .await?;
        Ok(row.0)
    }

    /// Get the latest sequence number for a DID.
    pub async fn latest_seq_for_did(pool: &PgPool, did: &str) -> Result<Option<i64>, sqlx::Error> {
        let row: Option<(i64,)> = sqlx::query_as(
            "SELECT seq FROM pds_firehose_seq WHERE did = $1 ORDER BY seq DESC LIMIT 1",
        )
        .bind(did)
        .fetch_optional(pool)
        .await?;
        Ok(row.map(|r| r.0))
    }
}

/// PDS consumer offset. Single-row tracking.
#[derive(Debug, Clone, FromRow)]
pub struct PdsConsumerOffsetRow {
    pub id: i32,
    pub last_seq: i64,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl PdsConsumerOffsetRow {
    pub async fn get(pool: &PgPool) -> Result<i64, sqlx::Error> {
        let row: Option<(i64,)> = sqlx::query_as("SELECT last_seq FROM pds_consumer_offset WHERE id = 1")
            .fetch_optional(pool)
            .await?;
        Ok(row.map(|r| r.0).unwrap_or(0))
    }

    pub async fn update<'e, E>(executor: E, last_seq: i64) -> Result<(), sqlx::Error>
    where
        E: sqlx::PgExecutor<'e>,
    {
        sqlx::query(
            "INSERT INTO pds_consumer_offset (id, last_seq, updated_at)
             VALUES (1, $1, NOW())
             ON CONFLICT (id) DO UPDATE SET last_seq = $1, updated_at = NOW()",
        )
        .bind(last_seq)
        .execute(executor)
        .await?;
        Ok(())
    }
}