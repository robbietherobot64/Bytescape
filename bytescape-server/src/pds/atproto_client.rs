//! AtProtoClient trait and implementations.
//!
//! The trait abstracts over local (Bytescape-hosted) and remote (e.g. bsky.social)
//! PDS writes. App handlers take `Arc<dyn AtProtoClient>` and never branch on PDS type.

use parking_lot::Mutex;

use async_trait::async_trait;
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};

use crate::bluesky::dpop::{self, DpopKey};
use crate::error::{AppError, AppResult};
use crate::pds::cid::Cid;
use crate::pds::storage::{SqlxPostgresStorage, WriteOp};
use crate::pds::tid;

// ============================================================================
// Types
// ============================================================================

/// Result of a record write.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WriteResult {
    /// The AT URI of the written record.
    pub uri: String,
    /// The CID of the written record.
    pub cid: String,
    /// The commit revision.
    pub rev: String,
}

/// Result of a blob upload.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlobUploadResult {
    /// The CID of the uploaded blob.
    pub blob_cid: String,
    /// The MIME type.
    pub mime_type: String,
    /// The size in bytes.
    pub size: usize,
}

/// Input for apply_writes batch operations.
#[derive(Debug, Clone)]
pub struct WriteRequest {
    pub collection: String,
    pub rkey: Option<String>, // None = auto-generate TID
    pub action: WriteAction,
    /// Record value as JSON (for create/update).
    pub record: Option<serde_json::Value>,
}

/// Write action type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteAction {
    Create,
    Update,
    Delete,
}

// ============================================================================
// Trait
// ============================================================================

/// Abstract PDS client. App handlers receive `Arc<dyn AtProtoClient>` and
/// never know whether the user's repo is local or remote.
#[async_trait]
pub trait AtProtoClient: Send + Sync {
    /// Create a single record.
    async fn create_record(
        &self,
        collection: &str,
        rkey: Option<&str>,
        record: &serde_json::Value,
    ) -> AppResult<WriteResult>;

    /// Delete a single record.
    async fn delete_record(
        &self,
        collection: &str,
        rkey: &str,
    ) -> AppResult<WriteResult>;

    /// Apply a batch of writes (create/update/delete) in a single commit.
    async fn apply_writes(&self, writes: Vec<WriteRequest>) -> AppResult<Vec<WriteResult>>;

    /// Upload a blob and return its CID.
    async fn upload_blob(
        &self,
        data: Vec<u8>,
        mime_type: &str,
    ) -> AppResult<BlobUploadResult>;

    /// Get the DID of this client's user.
    fn did(&self) -> &str;
}

// ============================================================================
// LocalPdsClient — writes directly to the Bytescape-hosted PDS
// ============================================================================

/// Client for Bytescape-hosted users. Writes via RepoStorage → signed commit
/// → firehose row + fast-path index insert.
pub struct LocalPdsClient {
    did: String,
    signing_key: Vec<u8>,
    storage: SqlxPostgresStorage,
    s3_bucket: Option<String>,
    s3_client: Option<aws_sdk_s3::Client>,
}

impl LocalPdsClient {
    pub fn new(
        did: String,
        signing_key: Vec<u8>,
        storage: SqlxPostgresStorage,
        s3_bucket: Option<String>,
        s3_client: Option<aws_sdk_s3::Client>,
    ) -> Self {
        Self {
            did,
            signing_key,
            storage,
            s3_bucket,
            s3_client,
        }
    }
}

#[async_trait]
impl AtProtoClient for LocalPdsClient {
    async fn create_record(
        &self,
        collection: &str,
        rkey: Option<&str>,
        record: &serde_json::Value,
    ) -> AppResult<WriteResult> {
        let rkey = rkey
            .map(|r| r.to_string())
            .unwrap_or_else(tid::generate_tid);

        let value_bytes = serde_json::to_vec(record)
            .map_err(|e| AppError::Internal(format!("failed to serialize record: {e}")))?;

        let record_cid = Cid::new_dag_cbor_sha256(&value_bytes);
        let writes = vec![WriteOp::create(collection, &rkey, value_bytes)];
        let (_commit_cid, rev) = self
            .storage
            .apply_writes(&self.did, &self.signing_key, writes)
            .await?;

        Ok(WriteResult {
            uri: format!("at://{}/{collection}/{rkey}", self.did),
            cid: record_cid.to_string(),
            rev,
        })
    }

    async fn delete_record(
        &self,
        collection: &str,
        rkey: &str,
    ) -> AppResult<WriteResult> {
        let writes = vec![WriteOp::delete(collection, rkey)];
        let (commit_cid, rev) = self
            .storage
            .apply_writes(&self.did, &self.signing_key, writes)
            .await?;

        Ok(WriteResult {
            uri: format!("at://{}/{collection}/{rkey}", self.did),
            cid: commit_cid.to_string(),
            rev,
        })
    }

    async fn apply_writes(&self, requests: Vec<WriteRequest>) -> AppResult<Vec<WriteResult>> {
        let mut writes = Vec::new();
        let mut results_meta = Vec::new();

        for req in &requests {
            let rkey = req
                .rkey
                .clone()
                .unwrap_or_else(tid::generate_tid);

            match req.action {
                WriteAction::Create | WriteAction::Update => {
                    let record = req.record.as_ref().ok_or_else(|| {
                        AppError::BadRequest("record required for create/update".into())
                    })?;
                    let value_bytes = serde_json::to_vec(record)
                        .map_err(|e| AppError::Internal(format!("serialization error: {e}")))?;
                    let op_type = if req.action == WriteAction::Create {
                        crate::pds::storage::WriteOpType::Create
                    } else {
                        crate::pds::storage::WriteOpType::Update
                    };
                    writes.push(WriteOp {
                        collection: req.collection.clone(),
                        rkey: rkey.clone(),
                        op_type,
                        value_bytes: value_bytes.clone(),
                    });
                    results_meta.push((req.collection.clone(), rkey, Some(value_bytes)));
                }
                WriteAction::Delete => {
                    writes.push(WriteOp::delete(&req.collection, &rkey));
                    results_meta.push((req.collection.clone(), rkey, None));
                }
            }
        }

        let (commit_cid, rev) = self
            .storage
            .apply_writes(&self.did, &self.signing_key, writes)
            .await?;

        let mut results = Vec::new();
        for (collection, rkey, value_bytes) in results_meta {
            let cid = if let Some(bytes) = value_bytes {
                Cid::new_dag_cbor_sha256(&bytes).to_string()
            } else {
                commit_cid.to_string()
            };
            results.push(WriteResult {
                uri: format!("at://{}/{collection}/{rkey}", self.did),
                cid,
                rev: rev.clone(),
            });
        }

        Ok(results)
    }

    async fn upload_blob(
        &self,
        data: Vec<u8>,
        mime_type: &str,
    ) -> AppResult<BlobUploadResult> {
        let blob_cid = Cid::new_dag_cbor_sha256(&data);
        let size = data.len();

        if let (Some(client), Some(bucket)) = (&self.s3_client, &self.s3_bucket) {
            let key = format!("blobs/{}/{}", self.did, blob_cid);
            client
                .put_object()
                .bucket(bucket)
                .key(&key)
                .body(data.into())
                .content_type(mime_type)
                .send()
                .await
                .map_err(|e| AppError::Internal(format!("S3 upload failed: {e}")))?;

            tracing::debug!(cid = %blob_cid, size = size, "uploaded blob to S3");
        } else {
            // S3 not configured — store in pds_ipld_blocks as a fallback
            self.storage
                .put_block(&blob_cid, &self.did, &data, &tid::generate_tid())
                .await?;

            tracing::debug!(cid = %blob_cid, size = size, "stored blob in IPLD blocks (no S3)");
        }

        Ok(BlobUploadResult {
            blob_cid: blob_cid.to_string(),
            mime_type: mime_type.to_string(),
            size,
        })
    }

    fn did(&self) -> &str {
        &self.did
    }
}

// ============================================================================
// RemotePdsClient — XRPC to the user's remote PDS (e.g. bsky.social)
// ============================================================================

/// Client for Bluesky-hosted users. Writes via XRPC to the remote PDS using
/// the user's access token, with optional DPoP proof-of-possession (required
/// by bsky.social for tokens obtained through AT Protocol OAuth).
pub struct RemotePdsClient {
    did: String,
    pds_endpoint: String,
    access_token: String,
    http: reqwest::Client,
    /// Present when the access token is DPoP-bound (OAuth). `None` for legacy
    /// bearer tokens.
    dpop_key: Option<DpopKey>,
    /// Cached `DPoP-Nonce` from the most recent PDS response.
    dpop_nonce: Mutex<Option<String>>,
}

impl RemotePdsClient {
    /// Build a client that authenticates with a plain bearer token (no DPoP).
    pub fn new(did: String, pds_endpoint: String, access_token: String) -> Self {
        Self {
            did,
            pds_endpoint,
            access_token,
            http: reqwest::Client::new(),
            dpop_key: None,
            dpop_nonce: Mutex::new(None),
        }
    }

    /// Build a DPoP-enabled client for a Bluesky OAuth session.
    ///
    /// `dpop_seed_hex` is the hex-encoded Ed25519 seed persisted in
    /// `linked_accounts.dpop_private_key`.
    pub fn new_with_dpop(
        did: String,
        pds_endpoint: String,
        access_token: String,
        dpop_seed_hex: &str,
    ) -> AppResult<Self> {
        Ok(Self {
            did,
            pds_endpoint,
            access_token,
            http: reqwest::Client::new(),
            dpop_key: Some(DpopKey::from_seed_hex(dpop_seed_hex)?),
            dpop_nonce: Mutex::new(None),
        })
    }

    /// Perform a generic XRPC call against the remote PDS (BYTES-63: DM proxy).
    ///
    /// `lex` is the method id (e.g. `chat.bsky.convo.listConvos`); `query` is
    /// serialized onto the URL query string and `body` (when present) is POSTed
    /// as JSON. A GET is issued when `body` is `None`, a POST otherwise. Used by
    /// the DM layer to proxy `chat.bsky.convo.*` calls — those are chat-service
    /// XRPC procedures, not repo records, so the record helpers above don't fit.
    pub async fn xrpc(
        &self,
        lex: &str,
        query: &[(&str, String)],
        body: Option<&serde_json::Value>,
    ) -> AppResult<serde_json::Value> {
        let url = format!("{}/xrpc/{}", self.pds_endpoint, lex);
        let resp = match body {
            Some(b) => self
                .send("POST", &url, |client| {
                    client.post(url.as_str()).query(query).json(b)
                })
                .await?,
            None => self
                .send("GET", &url, |client| client.get(url.as_str()).query(query))
                .await?,
        };

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::Internal(format!(
                "XRPC {lex} returned {status}: {text}"
            )));
        }

        resp.json()
            .await
            .map_err(|e| AppError::Internal(format!("XRPC {lex} response parse error: {e}")))
    }

    /// Send a request with the correct auth scheme, retrying once on
    /// `use_dpop_nonce` (RFC 9449 §8). The closure builds the request with
    /// everything except auth headers.
    async fn send<F>(&self, method: &str, url: &str, build: F) -> AppResult<reqwest::Response>
    where
        F: Fn(reqwest::Client) -> reqwest::RequestBuilder,
    {
        for attempt in 0..2 {
            let (auth, proof) = self.auth_headers(method, url)?;
            let mut req = build(self.http.clone());
            req = req.header("Authorization", &auth);
            if !proof.is_empty() {
                req = req.header("DPoP", &proof);
            }

            let resp = req
                .send()
                .await
                .map_err(|e| AppError::Internal(format!("XRPC request failed: {e}")))?;

            // Always capture a fresh nonce when the server offers one.
            if let Some(n) = resp
                .headers()
                .get("dpop-nonce")
                .and_then(|v| v.to_str().ok())
            {
                *self.dpop_nonce.lock() = Some(n.to_string());
            }

            let status = resp.status();
            let dpop_retry = self.dpop_key.is_some()
                && (status == StatusCode::UNAUTHORIZED || status == StatusCode::BAD_REQUEST)
                && attempt == 0;
            if !dpop_retry {
                return Ok(resp);
            }
        }
        Err(AppError::Internal(
            "DPoP nonce negotiation exhausted".into(),
        ))
    }

    /// Compute the `Authorization` and `DPoP` header values for a request.
    fn auth_headers(&self, method: &str, url: &str) -> AppResult<(String, String)> {
        let Some(key) = &self.dpop_key else {
            return Ok((format!("Bearer {}", self.access_token), String::new()));
        };
        let nonce = self.dpop_nonce.lock().clone();
        let ath = dpop::access_token_hash(&self.access_token);
        let proof = key.proof(method, url, nonce.as_deref(), Some(&ath))?;
        Ok((format!("DPoP {}", self.access_token), proof))
    }
}

#[async_trait]
impl AtProtoClient for RemotePdsClient {
    async fn create_record(
        &self,
        collection: &str,
        rkey: Option<&str>,
        record: &serde_json::Value,
    ) -> AppResult<WriteResult> {
        let mut body = serde_json::json!({
            "repo": self.did,
            "collection": collection,
            "record": record,
        });
        if let Some(r) = rkey {
            body["rkey"] = serde_json::json!(r);
        }

        let url = format!(
            "{}/xrpc/com.atproto.repo.createRecord",
            self.pds_endpoint
        );
        let resp = self
            .send("POST", &url, |client| client.post(url.as_str()).json(&body))
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::Internal(format!(
                "XRPC createRecord returned {status}: {text}"
            )));
        }

        let resp_body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AppError::Internal(format!("XRPC response parse error: {e}")))?;

        Ok(WriteResult {
            uri: resp_body["uri"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            cid: resp_body["cid"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            rev: resp_body["rev"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
        })
    }

    async fn delete_record(
        &self,
        collection: &str,
        rkey: &str,
    ) -> AppResult<WriteResult> {
        let body = serde_json::json!({
            "repo": self.did,
            "collection": collection,
            "rkey": rkey,
        });

        let url = format!(
            "{}/xrpc/com.atproto.repo.deleteRecord",
            self.pds_endpoint
        );
        let resp = self
            .send("POST", &url, |client| client.post(url.as_str()).json(&body))
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::Internal(format!(
                "XRPC deleteRecord returned {status}: {text}"
            )));
        }

        Ok(WriteResult {
            uri: format!("at://{}/{collection}/{rkey}", self.did),
            cid: String::new(),
            rev: String::new(),
        })
    }

    async fn apply_writes(&self, requests: Vec<WriteRequest>) -> AppResult<Vec<WriteResult>> {
        let mut writes = Vec::new();
        for req in &requests {
            let rkey = req.rkey.clone().unwrap_or_default();
            let mut write = serde_json::json!({
                "collection": req.collection,
                "rkey": rkey,
            });
            match req.action {
                WriteAction::Create => {
                    write["$type"] = serde_json::json!("com.atproto.repo.applyWrites#create");
                    write["value"] = req.record.clone().unwrap_or(serde_json::Value::Null);
                }
                WriteAction::Update => {
                    write["$type"] = serde_json::json!("com.atproto.repo.applyWrites#update");
                    write["value"] = req.record.clone().unwrap_or(serde_json::Value::Null);
                }
                WriteAction::Delete => {
                    write["$type"] = serde_json::json!("com.atproto.repo.applyWrites#delete");
                }
            }
            writes.push(write);
        }

        let body = serde_json::json!({
            "repo": self.did,
            "writes": writes,
        });

        let url = format!(
            "{}/xrpc/com.atproto.repo.applyWrites",
            self.pds_endpoint
        );
        let resp = self
            .send("POST", &url, |client| client.post(url.as_str()).json(&body))
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::Internal(format!(
                "XRPC applyWrites returned {status}: {text}"
            )));
        }

        // Parse results
        let resp_body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AppError::Internal(format!("XRPC response parse error: {e}")))?;

        let mut results = Vec::new();
        if let Some(arr) = resp_body["results"].as_array() {
            for item in arr {
                results.push(WriteResult {
                    uri: item["uri"].as_str().unwrap_or_default().to_string(),
                    cid: item["cid"].as_str().unwrap_or_default().to_string(),
                    rev: item["rev"]
                        .as_str()
                        .or_else(|| resp_body["commit"]["rev"].as_str())
                        .unwrap_or_default()
                        .to_string(),
                });
            }
        }

        Ok(results)
    }

    async fn upload_blob(
        &self,
        data: Vec<u8>,
        mime_type: &str,
    ) -> AppResult<BlobUploadResult> {
        let url = format!(
            "{}/xrpc/com.atproto.repo.uploadBlob",
            self.pds_endpoint
        );
        let resp = self
            .send("POST", &url, |client| {
                client
                    .post(url.as_str())
                    .header("Content-Type", mime_type)
                    .body(data.clone())
            })
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::Internal(format!(
                "XRPC uploadBlob returned {status}: {text}"
            )));
        }

        let resp_body: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| AppError::Internal(format!("XRPC response parse error: {e}")))?;

        Ok(BlobUploadResult {
            blob_cid: resp_body["blob"]["ref"]["$link"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            mime_type: resp_body["blob"]["mimeType"]
                .as_str()
                .unwrap_or(mime_type)
                .to_string(),
            size: data.len(),
        })
    }

    fn did(&self) -> &str {
        &self.did
    }
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_write_result_serialization() {
        let result = WriteResult {
            uri: "at://did:web:alice.bytescape.social/app.bsky.feed.post/abc".to_string(),
            cid: "bafyreiabc123".to_string(),
            rev: "3jui7kd2viz2c".to_string(),
        };

        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["uri"], "at://did:web:alice.bytescape.social/app.bsky.feed.post/abc");
        assert_eq!(json["cid"], "bafyreiabc123");
        assert_eq!(json["rev"], "3jui7kd2viz2c");
    }

    #[test]
    fn test_blob_upload_result_serialization() {
        let result = BlobUploadResult {
            blob_cid: "bafyreitest".to_string(),
            mime_type: "image/jpeg".to_string(),
            size: 12345,
        };

        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["blob_cid"], "bafyreitest");
        assert_eq!(json["mime_type"], "image/jpeg");
        assert_eq!(json["size"], 12345);
    }

    #[test]
    fn test_key_material_not_in_write_result() {
        let result = WriteResult {
            uri: "at://did:web:alice.bytescape.social/app.bsky.feed.post/abc".to_string(),
            cid: "bafyreiabc123".to_string(),
            rev: "3jui7kd2viz2c".to_string(),
        };
        let json = serde_json::to_value(&result).unwrap().to_string();
        assert!(!json.contains("signing_key"));
        assert!(!json.contains("private"));
    }
}
