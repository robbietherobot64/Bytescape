//! Archive import pipeline (FR-1: Facebook, FR-2: Instagram, FR-3: Threads).
//!
//! Endpoints:
//!   POST /api/import/upload            — multipart ZIP upload (body limit disabled)
//!   GET  /api/import/progress/{id}     — SSE progress stream
//!   GET  /api/import/sessions          — recent import sessions for the caller
//!   GET  /api/vault                    — imported archive posts (vault)
//!   GET  /api/blobs/{cid}              — serve imported media blobs
//!
//! Flow (AD-01): the uploaded ZIP is streamed to a temp file, a session row is
//! created, and a background task parses the archive (Facebook, Instagram, or
//! Threads — Threads dispatch handles both the FB-style `your_threads_*.json`
//! and IG-style `content/posts_*.json` layouts), writes
//! `com.bytescape.archive.post` records to the user's PDS (batched signed
//! commits), uploads media as blobs, dedupes by content hash, persists
//! extracted contacts (FR-4), and fast-path indexes each post into
//! `archive_posts` so it appears in the vault immediately.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::{Multipart, Path, Query, State};
use axum::http::HeaderMap;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::IntoResponse;
use axum::Json;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio::sync::broadcast;
use tokio_stream::StreamExt;
use uuid::Uuid;

use crate::db::archive::{
    ArchiveContactRow, ArchivePostRow, ImportErrorRow, ImportSessionRow, NewArchivePost,
};
use crate::db::pds::PdsIpldBlockRow;
use crate::db::users::UserRow;
use crate::db::DbPool;
use crate::error::{AppError, AppResult};
use crate::pds::atproto_client::{AtProtoClient, LocalPdsClient, WriteAction, WriteRequest};
use crate::pds::cid::Cid;
use crate::pds::storage::SqlxPostgresStorage;
use crate::pds::tid;
use crate::AppState;

use super::import_facebook::{parse_posts_file as parse_fb_posts, ParsedFacebookPost};
use super::import_instagram::{
    parse_contacts_file as parse_ig_contacts, parse_posts_file as parse_ig_posts,
    ParsedInstagramContact, ParsedInstagramPost,
};
use super::import_threads::{
    parse_instagram_style_file as parse_threads_ig_style, parse_threads_file as parse_threads_fb_style,
    ParsedThreadsPost,
};

/// Lexicon collection for imported archive posts (AD-01c).
pub const ARCHIVE_POST_COLLECTION: &str = "com.bytescape.archive.post";

/// Number of PDS record writes batched into a single signed commit.
const WRITE_BATCH: usize = 100;

/// Max per-item errors persisted per session (avoid unbounded growth).
const MAX_PERSISTED_ERRORS: usize = 1000;

/// Platforms the import pipeline understands.
const PLATFORMS: [&str; 3] = ["facebook", "instagram", "threads"];

// ============================================================================
// Progress hub (in-memory SSE fan-out)
// ============================================================================

/// One SSE progress event. `kind` is reused as the SSE `event:` name.
#[derive(Debug, Clone, Serialize)]
pub struct ImportEvent {
    pub session_id: String,
    pub kind: String,
    pub imported: i32,
    pub total: i32,
    pub skipped: i32,
    pub media: i32,
    pub contacts: i32,
    pub error_count: i32,
    pub item_key: Option<String>,
    pub message: Option<String>,
}

impl ImportEvent {
    fn progress(session_id: Uuid, imported: i32, total: i32, skipped: i32, media: i32, contacts: i32, error_count: i32) -> Self {
        Self {
            session_id: session_id.to_string(),
            kind: "progress".into(),
            imported,
            total,
            skipped,
            media,
            contacts,
            error_count,
            item_key: None,
            message: None,
        }
    }

    fn error(session_id: Uuid, item_key: &str, message: &str) -> Self {
        Self {
            session_id: session_id.to_string(),
            kind: "item_error".into(),
            imported: 0,
            total: 0,
            skipped: 0,
            media: 0,
            contacts: 0,
            error_count: 1,
            item_key: Some(item_key.to_string()),
            message: Some(message.to_string()),
        }
    }

    fn complete(session_id: Uuid, imported: i32, total: i32, skipped: i32, media: i32, contacts: i32, error_count: i32) -> Self {
        Self {
            session_id: session_id.to_string(),
            kind: "complete".into(),
            imported,
            total,
            skipped,
            media,
            contacts,
            error_count,
            item_key: None,
            message: None,
        }
    }

    fn failed(session_id: Uuid, message: &str) -> Self {
        Self {
            session_id: session_id.to_string(),
            kind: "failed".into(),
            imported: 0,
            total: 0,
            skipped: 0,
            media: 0,
            contacts: 0,
            error_count: 0,
            item_key: None,
            message: Some(message.to_string()),
        }
    }
}

/// In-memory registry mapping session id → broadcast channel.
pub struct ImportProgressHub {
    channels: std::sync::Mutex<HashMap<Uuid, broadcast::Sender<ImportEvent>>>,
}


impl ImportProgressHub {
    pub fn new() -> Self {
        Self {
            channels: std::sync::Mutex::new(HashMap::new()),
        }
    }

    /// Subscribe (creating the channel if needed) to a session's events.
    pub fn subscribe(&self, id: Uuid) -> broadcast::Receiver<ImportEvent> {
        let mut channels = self.channels.lock().expect("progress hub poisoned");
        channels
            .entry(id)
            .or_insert_with(|| broadcast::channel(1024).0)
            .subscribe()
    }

    /// Publish an event to a session's subscribers (no-op if nobody listens).
    pub fn publish(&self, id: Uuid, event: ImportEvent) {
        let channels = self.channels.lock().expect("progress hub poisoned");
        if let Some(tx) = channels.get(&id) {
            let _ = tx.send(event);
        }
    }

    /// Drop a session's channel once the import settles.
    pub fn close(&self, id: Uuid) {
        let mut channels = self.channels.lock().expect("progress hub poisoned");
        channels.remove(&id);
    }
}

// ============================================================================
// Auth helper
// ============================================================================

/// Resolve the authenticated user from the bearer access token.
async fn authenticated_user(state: &AppState, headers: &HeaderMap) -> AppResult<UserRow> {
    let token = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("missing bearer token".into()))?;

    let claims = crate::auth::jwt::validate_access_token(&state.config.jwt_secret, token)
        .map_err(|_| AppError::Auth("invalid or expired token".into()))?;

    let user_id = uuid::Uuid::parse_str(&claims.sub)
        .map_err(|_| AppError::Auth("invalid token subject".into()))?;

    UserRow::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("user not found".into()))
}

// ============================================================================
// Upload endpoint
// ============================================================================

#[derive(Debug, Serialize)]
pub struct UploadResponse {
    pub session_id: String,
    pub status: String,
}

/// POST /api/import/upload
///
/// Accepts a multipart upload: `platform` (optional text field) + `file`
/// (the archive ZIP). The body limit is disabled on this route (spec 4.3).
/// Streams the ZIP to a temp file and spawns the background import.
pub async fn upload(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> AppResult<Json<UploadResponse>> {
    let user = authenticated_user(&state, &headers).await?;
    let did = user
        .did
        .clone()
        .ok_or_else(|| AppError::BadRequest("account has no DID (complete email verification first)".into()))?;

    let mut platform = "auto".to_string();
    let mut file_path: Option<PathBuf> = None;
    let mut file_size: u64 = 0;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("invalid multipart body: {e}")))?
    {
        let name = field.name().unwrap_or("").to_string();
        if name == "platform" {
            if let Ok(value) = field.text().await {
                let v = value.trim().to_ascii_lowercase();
                if !v.is_empty() {
                    platform = v;
                }
            }
            continue;
        }
        if name != "file" {
            continue;
        }

        let tmp = temp_file_path();
        let mut file = tokio::fs::File::create(&tmp)
            .await
            .map_err(|e| AppError::Internal(format!("failed to create temp file: {e}")))?;

        let mut field = field;
        while let Some(chunk) = field
            .chunk()
            .await
            .map_err(|e| AppError::BadRequest(format!("upload read error: {e}")))?
        {
            file.write_all(&chunk)
                .await
                .map_err(|e| AppError::Internal(format!("failed to write temp file: {e}")))?;
            file_size += chunk.len() as u64;
        }
        file.flush()
            .await
            .map_err(|e| AppError::Internal(format!("failed to flush temp file: {e}")))?;
        file_path = Some(tmp);
    }

    let Some(path) = file_path else {
        return Err(AppError::BadRequest("missing 'file' field".into()));
    };
    if file_size == 0 {
        let _ = tokio::fs::remove_file(&path).await;
        return Err(AppError::BadRequest("uploaded file is empty".into()));
    }

    // Resolve the platform: explicit selection, or auto-detect from the
    // archive's file layout (FR-3: Threads dispatch handles both formats).
    let platform = if platform == "auto" {
        detect_platform(&path).await?
    } else {
        platform
    };
    if !PLATFORMS.contains(&platform.as_str()) {
        let _ = tokio::fs::remove_file(&path).await;
        return Err(AppError::BadRequest(format!(
            "platform '{platform}' is not supported yet (supported: facebook, instagram, threads)"
        )));
    }

    let session = ImportSessionRow::create(&state.db, user.id, &did, &platform)
        .await
        .map_err(AppError::Database)?;

    let db = state.db.clone();
    let hub = state.import_hub.clone();
    let session_id = session.id;
    tokio::spawn(async move {
        run_import(db, hub, session_id, platform, path).await;
    });

    Ok(Json(UploadResponse {
        session_id: session_id.to_string(),
        status: "in_progress".to_string(),
    }))
}

fn temp_file_path() -> PathBuf {
    std::env::temp_dir().join(format!(
        "bytescape-import-{}-{}.zip",
        std::process::id(),
        uuid::Uuid::new_v4()
    ))
}

// ============================================================================
// Background import
// ============================================================================

pub struct ImportSummary {
    pub imported: i32,
    pub total: i32,
    pub skipped: i32,
    pub media: i32,
    pub contacts: i32,
    pub error_count: i32,
}

/// Background entrypoint: run the import, then settle the session.
async fn run_import(
    db: DbPool,
    hub: Arc<ImportProgressHub>,
    session_id: Uuid,
    platform: String,
    zip_path: PathBuf,
) {
    let result = import_archive(&db, &hub, session_id, &platform, &zip_path).await;
    let _ = tokio::fs::remove_file(&zip_path).await;

    match result {
        Ok(summary) => {
            let _ = ImportSessionRow::complete(&db, session_id).await;
            hub.publish(
                session_id,
                ImportEvent::complete(
                    session_id,
                    summary.imported,
                    summary.total,
                    summary.skipped,
                    summary.media,
                    summary.contacts,
                    summary.error_count,
                ),
        );
        }
        Err(message) => {
            let _ = ImportSessionRow::fail(&db, session_id, &message).await;
            hub.publish(session_id, ImportEvent::failed(session_id, &message));
        }
    }
    hub.close(session_id);
}

/// The core import: parse the archive and write records + media blobs.
pub async fn import_archive(
    db: &DbPool,
    hub: &Arc<ImportProgressHub>,
    session_id: Uuid,
    platform: &str,
    zip_path: &PathBuf,
) -> Result<ImportSummary, String> {
    // Resolve the session's author DID.
    let session = ImportSessionRow::find(db, session_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "import session not found".to_string())?;
    let did = session.user_did.clone();

    // Build the PDS client for native (Bytescape-hosted) accounts.
    let client = build_local_client(db, &did).await;

    // Parse the archive (platform dispatch; Threads handles both formats).
    let posts = parse_archive(zip_path, platform)
        .await
        .map_err(|e| format!("failed to parse archive: {e}"))?;
    let total = posts.len() as i32;

    hub.publish(session_id, ImportEvent::progress(session_id, 0, total, 0, 0, 0, 0));
    let _ = ImportSessionRow::update_stats(db, session_id, 0, total, 0, 0, 0, 0).await;

    if posts.is_empty() {
        return Err("no posts found in archive".to_string());
    }

    // Extract + persist contacts (FR-2/FR-3 → FR-4 social graph matching).
    let contacts = parse_contacts(zip_path, platform).await;
    let mut contacts_count: i32 = 0;
    for contact in &contacts {
        let contact_ts = contact
            .timestamp
            .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0));
        if ArchiveContactRow::upsert(
            db,
            &did,
            platform,
            &contact.username,
            &contact.relationship,
            contact_ts,
            &session_id.to_string(),
        )
        .await
        .is_ok()
        {
            contacts_count += 1;
        }
    }

    let archive = zip::ZipArchive::new(
        std::fs::File::open(zip_path).map_err(|e| format!("failed to open archive: {e}"))?,
    )
    .map_err(|e| format!("not a valid ZIP archive: {e}"))?;

    let mut imported: i32 = 0;
    let mut skipped: i32 = 0;
    let mut media_count: i32 = 0;
    let mut error_count: i32 = 0;
    let mut uploaded_cids: HashSet<String> = HashSet::new();
    let mut batch: Vec<PendingPost> = Vec::with_capacity(WRITE_BATCH);

    // The archive must outlive the loop; borrow it mutably per media read.
    let archive = Arc::new(std::sync::Mutex::new(archive));

    for post in posts {
        // Original timestamp (unix seconds → RFC3339).
        let Some(original_dt) = chrono::DateTime::from_timestamp(post.timestamp, 0) else {
            error_count += 1;
            record_error(db, hub, session_id, error_count, &item_key(&post), "unparseable timestamp").await;
            continue;
        };

        // Content hash from the post identity (platform + timestamp + text + media refs).
        let content_hash = content_hash(platform, post.timestamp, &post.text, &post.media_uris);
        let is_duplicate = ArchivePostRow::exists_by_hash(db, &did, &content_hash)
            .await
            .map_err(|e| e.to_string())?;
        if is_duplicate {
            skipped += 1;
            continue;
        }

        // Upload media as blobs (dedupe within this import by content CID).
        let mut media_cids = Vec::new();
        let mut media_types: Vec<&'static str> = Vec::new();
        for uri in &post.media_uris {
            match read_media(&archive, uri) {
                Some(data) => {
                    let mime = mime_from_bytes(&data);
                    media_types.push(mime);
                    media_count += 1;
                    match store_blob(db, &client, &did, data, mime).await {
                        Ok(cid) => {
                            if uploaded_cids.insert(cid.clone()) {
                                // first occurrence this import
                            }
                            media_cids.push(cid);
                        }
                        Err(e) => {
                            error_count += 1;
                            record_error(db, hub, session_id, error_count, uri, &format!("media upload failed: {e}")).await;
                        }
                    }
                }
                None => {
                    error_count += 1;
                    record_error(db, hub, session_id, error_count, uri, "missing media reference").await;
                }
            }
        }

        let content_type = classify_content_type(&media_types);
        let rkey = tid::generate_tid();
        let record = build_record(platform, &post.text, &media_cids, &original_dt, session_id, &post.original_url);
        batch.push(PendingPost {
            rkey,
            record,
            content_hash,
            original_ts: original_dt,
            text: post.text,
            media_cids,
            content_type,
        });

        if batch.len() >= WRITE_BATCH {
            let drained = std::mem::take(&mut batch);
            write_batch(db, &client, &did, platform, session_id, &drained).await.map_err(|e| e.to_string())?;
            imported += drained.len() as i32;
            let _ = ImportSessionRow::update_stats(db, session_id, imported, total, skipped, media_count, error_count, contacts_count).await;
            hub.publish(
                session_id,
                ImportEvent::progress(session_id, imported, total, skipped, media_count, contacts_count, error_count),
            );
        }
    }

    if !batch.is_empty() {
        let drained = std::mem::take(&mut batch);
        write_batch(db, &client, &did, platform, session_id, &drained).await.map_err(|e| e.to_string())?;
        imported += drained.len() as i32;
        let _ = ImportSessionRow::update_stats(db, session_id, imported, total, skipped, media_count, error_count, contacts_count).await;
    }

    Ok(ImportSummary {
        imported,
        total,
        skipped,
        media: media_count,
        contacts: contacts_count,
        error_count,
    })
}

/// Build a `LocalPdsClient` for a native account, or `None` for accounts
/// without a local PDS (e.g. Bluesky-hosted) — those fall back to direct
/// index writes so the vault still works.
pub(crate) async fn build_local_client(db: &DbPool, did: &str) -> Option<LocalPdsClient> {
    use crate::db::pds::PdsAccountRow;
    let account = PdsAccountRow::find_by_did(db, did).await.ok().flatten()?;
    Some(LocalPdsClient::new(
        did.to_string(),
        account.signing_key_private,
        SqlxPostgresStorage::new(db.clone()),
        None, // S3 configured via AppState is not threaded through here (local dev path)
        None,
    ))
}

/// A post staged for a batch PDS write + fast-path index.
struct PendingPost {
    rkey: String,
    record: serde_json::Value,
    content_hash: String,
    original_ts: chrono::DateTime<chrono::Utc>,
    text: String,
    media_cids: Vec<String>,
    content_type: String,
}

/// Write a batch of archive posts to the PDS and fast-path index them into
/// `archive_posts` for immediate vault visibility.
async fn write_batch(
    db: &DbPool,
    client: &Option<LocalPdsClient>,
    did: &str,
    platform: &str,
    session_id: Uuid,
    batch: &[PendingPost],
) -> AppResult<()> {
    let cids: Vec<String> = match client {
        Some(c) => {
            let writes: Vec<WriteRequest> = batch
                .iter()
                .map(|p| WriteRequest {
                    collection: ARCHIVE_POST_COLLECTION.to_string(),
                    rkey: Some(p.rkey.clone()),
                    action: WriteAction::Create,
                    record: Some(p.record.clone()),
                })
                .collect();
            c.apply_writes(writes)
                .await?
                .into_iter()
                .map(|r| r.cid)
                .collect()
        }
        None => batch
            .iter()
            .map(|p| {
                let bytes = serde_json::to_vec(&p.record)
                    .map_err(|e| AppError::Internal(format!("serialization error: {e}")))?;
                Ok(Cid::new_dag_cbor_sha256(&bytes).to_string())
            })
            .collect::<AppResult<Vec<String>>>()?,
    };

    for (p, cid) in batch.iter().zip(cids) {
        let uri = format!("at://{did}/{ARCHIVE_POST_COLLECTION}/{}", p.rkey);
        ArchivePostRow::upsert(
            db,
            &NewArchivePost {
                uri,
                cid,
                author_did: did.to_string(),
                source_platform: platform.to_string(),
                content_text: if p.text.is_empty() { None } else { Some(p.text.clone()) },
                content_html: None,
                media_urls: if p.media_cids.is_empty() { None } else { Some(p.media_cids.clone()) },
                original_ts: Some(p.original_ts),
                original_url: None,
                import_batch_id: Some(session_id.to_string()),
                content_hash: Some(p.content_hash.clone()),
                content_type: Some(p.content_type.clone()),
                created_at: p.original_ts,
            },
        )
        .await
        .map_err(AppError::Database)?;
    }
    Ok(())
}

/// Upload media bytes as a PDS blob and return the content CID.
async fn store_blob(
    db: &DbPool,
    client: &Option<LocalPdsClient>,
    did: &str,
    data: Vec<u8>,
    mime: &'static str,
) -> AppResult<String> {
    let cid = Cid::new_dag_cbor_sha256(&data).to_string();
    match client {
        Some(c) => {
            c.upload_blob(data, mime).await?;
        }
        None => {
            // No local PDS — store directly in the IPLD block store so the
            // blob endpoint can still serve it.
            PdsIpldBlockRow::put(db, &cid, did, &data, &tid::generate_tid())
                .await
                .map_err(AppError::Database)?;
        }
    }
    Ok(cid)
}

fn build_record(
    platform: &str,
    text: &str,
    media_cids: &[String],
    original_dt: &chrono::DateTime<chrono::Utc>,
    session_id: Uuid,
    original_url: &Option<String>,
) -> serde_json::Value {
    let ts = original_dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let mut record = serde_json::json!({
        "$type": ARCHIVE_POST_COLLECTION,
        "sourcePlatform": platform,
        "text": text,
        "media": media_cids,
        "originalTs": ts,
        "importBatchId": session_id.to_string(),
        "createdAt": ts,
    });
    if let Some(url) = original_url {
        record["originalUrl"] = serde_json::Value::String(url.clone());
    }
    record
}

fn content_hash(platform: &str, timestamp: i64, text: &str, media_uris: &[String]) -> String {
    let mut uris: Vec<&str> = media_uris.iter().map(|s| s.as_str()).collect();
    uris.sort_unstable();
    let canonical = format!("{platform}\0{timestamp}\0{text}\0{}", uris.join(","));
    blake3::hash(canonical.as_bytes()).to_hex().to_string()
}

fn item_key(post: &ParsedArchivePost) -> String {
    format!("post_{}", post.timestamp)
}

async fn record_error(
    db: &DbPool,
    hub: &Arc<ImportProgressHub>,
    session_id: Uuid,
    error_count: i32,
    item_key: &str,
    message: &str,
) {
    hub.publish(session_id, ImportEvent::error(session_id, item_key, message));
    if error_count as usize <= MAX_PERSISTED_ERRORS {
        let _ = ImportErrorRow::create(db, session_id, item_key, message).await;
    }
}

// ============================================================================
// Archive parsing (ZIP + platform JSON)
// ============================================================================

type SharedArchive = Arc<std::sync::Mutex<zip::ZipArchive<std::fs::File>>>;

/// A post extracted from any supported archive, normalized to the shared
/// shape consumed by the import pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedArchivePost {
    /// Unix epoch seconds when the post was originally created.
    pub timestamp: i64,
    /// Post body text (empty when the post has no caption).
    pub text: String,
    /// Media URIs referenced by the post (relative paths inside the archive).
    pub media_uris: Vec<String>,
    /// Original external link, when the post shared a URL.
    pub original_url: Option<String>,
}

impl From<ParsedFacebookPost> for ParsedArchivePost {
    fn from(p: ParsedFacebookPost) -> Self {
        Self {
            timestamp: p.timestamp,
            text: p.text,
            media_uris: p.media_uris,
            original_url: p.original_url,
        }
    }
}

impl From<ParsedInstagramPost> for ParsedArchivePost {
    fn from(p: ParsedInstagramPost) -> Self {
        Self {
            timestamp: p.timestamp,
            text: p.text,
            media_uris: p.media_uris,
            original_url: None,
        }
    }
}

impl From<ParsedThreadsPost> for ParsedArchivePost {
    fn from(p: ParsedThreadsPost) -> Self {
        Self {
            timestamp: p.timestamp,
            text: p.text,
            media_uris: p.media_uris,
            original_url: p.original_url,
        }
    }
}

/// A contact extracted from an imported archive (FR-2/FR-3 → FR-4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedArchiveContact {
    /// The platform username.
    pub username: String,
    /// Unix epoch seconds when the relationship was recorded, when present.
    pub timestamp: Option<i64>,
    /// 'follower' or 'following'.
    pub relationship: String,
}

/// Extract every post from the archive for the given platform.
///
/// Threads dispatch (FR-3): a Threads archive may use the Facebook-style
/// `your_threads_*.json` layout or the Instagram-style `content/posts_*.json`
/// layout — both are handled, whichever the archive contains.
async fn parse_archive(zip_path: &PathBuf, platform: &str) -> Result<Vec<ParsedArchivePost>, String> {
    let path = zip_path.clone();
    let platform = platform.to_string();
    tokio::task::spawn_blocking(move || parse_archive_blocking(&path, &platform))
        .await
        .map_err(|e| format!("parse task failed: {e}"))?
}

fn parse_archive_blocking(zip_path: &PathBuf, platform: &str) -> Result<Vec<ParsedArchivePost>, String> {
    let file = std::fs::File::open(zip_path).map_err(|e| format!("failed to open archive: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("not a valid ZIP archive: {e}"))?;

    let mut posts: Vec<ParsedArchivePost> = Vec::new();
    let mut post_files: Vec<String> = Vec::new();

    for name in archive.file_names() {
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".json") {
            continue;
        }
        let is_fb_style = lower.contains("your_facebook_activity/")
            || lower.contains("posts_and_comments/")
            || ((lower.starts_with("posts/") || lower.contains("/posts/"))
                && (lower.contains("your_posts") || lower.contains("your_uncategorized_posts")));
        let is_ig_style = lower.contains("your_instagram_activity/")
            || (lower.contains("content/") && (lower.contains("posts_") || lower.contains("reels_") || lower.contains("stories_")))
            || lower.contains("/media/");
        let is_threads = lower.contains("your_threads_activity") || lower.contains("threads_activity/") || lower.contains("/threads_posts/") || lower.contains("your_threads");
        if is_fb_style || is_ig_style || is_threads {
            post_files.push(name.to_string());
        }
    }

    for name in post_files {
        let mut entry = archive.by_name(&name).map_err(|e| format!("failed to read {name}: {e}"))?;
        let mut buf = String::new();
        entry
            .read_to_string(&mut buf)
            .map_err(|e| format!("failed to read {name}: {e}"))?;

        let lower = name.to_ascii_lowercase();
        let parsed: Vec<ParsedArchivePost> = if lower.contains("your_threads") || lower.contains("threads_activity") || lower.contains("/threads_posts/") {
            // Threads, Facebook-style layout.
            parse_threads_fb_style(&buf).into_iter().map(Into::into).collect()
        } else if lower.contains("content/") || lower.contains("your_instagram_activity/") {
            if platform == "threads" {
                // Threads, Instagram-style layout.
                parse_threads_ig_style(&buf).into_iter().map(Into::into).collect()
            } else {
                // Instagram posts/reels/stories.
                parse_ig_posts(&buf).into_iter().map(Into::into).collect()
            }
        } else {
            // Facebook posts.
            parse_fb_posts(&buf).into_iter().map(Into::into).collect()
        };
        posts.extend(parsed);
    }

    Ok(posts)
}

/// Extract contacts from the archive for the given platform.
///
/// Instagram and Threads archives carry `followers_*.json` / `following.json`
/// with `relationships_followers` / `relationships_following` arrays.
/// Facebook archives have no equivalent contact file (FR-1 scope is posts).
async fn parse_contacts(zip_path: &PathBuf, platform: &str) -> Vec<ParsedArchiveContact> {
    if platform != "instagram" && platform != "threads" {
        return Vec::new();
    }
    let path = zip_path.clone();
    tokio::task::spawn_blocking(move || parse_contacts_blocking(&path))
        .await
        .unwrap_or_default()
}

fn parse_contacts_blocking(zip_path: &PathBuf) -> Vec<ParsedArchiveContact> {
    let Ok(file) = std::fs::File::open(zip_path) else {
        return Vec::new();
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return Vec::new();
    };

    let mut contacts: Vec<ParsedArchiveContact> = Vec::new();
    let mut contact_files: Vec<String> = Vec::new();
    for name in archive.file_names() {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".json")
            && (lower.contains("followers") || lower.contains("following"))
            && !lower.contains("your_posts")
        {
            contact_files.push(name.to_string());
        }
    }

    for name in contact_files {
        let mut entry = match archive.by_name(&name) {
            Ok(e) => e,
            Err(_) => continue,
        };
        let mut buf = String::new();
        if entry.read_to_string(&mut buf).is_err() {
            continue;
        }
        let relationship = if name.to_ascii_lowercase().contains("following") {
            "following"
        } else {
            "follower"
        };
        for contact in parse_ig_contacts(&buf) {
            let ParsedInstagramContact { username, timestamp } = contact;
            contacts.push(ParsedArchiveContact {
                username,
                timestamp,
                relationship: relationship.to_string(),
            });
        }
    }

    contacts
}

/// Detect the archive's platform from its file layout (auto-detect).
async fn detect_platform(zip_path: &PathBuf) -> AppResult<String> {
    let path = zip_path.clone();
    tokio::task::spawn_blocking(move || {
        let file = std::fs::File::open(&path).map_err(|e| AppError::BadRequest(format!("failed to open archive: {e}")))?;
        let archive = zip::ZipArchive::new(file).map_err(|e| AppError::BadRequest(format!("not a valid ZIP archive: {e}")))?;

        let mut has_fb_posts = false;
        let mut has_ig_posts = false;
        let mut has_threads = false;
        for name in archive.file_names() {
            let lower = name.to_ascii_lowercase();
            // Threads: your_threads_activity/, threads_activity/, or threads_posts/
            if lower.contains("your_threads_activity") || lower.contains("threads_activity/") || lower.contains("/threads_posts/") {
                has_threads = true;
            // Instagram: your_instagram_activity/, content/posts_, or /media/
            } else if lower.contains("your_instagram_activity/") || (lower.contains("content/") && (lower.contains("posts_") || lower.contains("reels_") || lower.contains("stories_"))) || lower.contains("/media/") {
                has_ig_posts = true;
            // Facebook: your_facebook_activity/, posts/, posts_and_comments/
            } else if lower.contains("your_facebook_activity/") || lower.contains("posts_and_comments/") || ((lower.starts_with("posts/") || lower.contains("/posts/")) && (lower.contains("your_posts") || lower.contains("your_uncategorized_posts"))) {
                has_fb_posts = true;
            }
        }

        if has_threads {
            Ok("threads".to_string())
        } else if has_ig_posts {
            Ok("instagram".to_string())
        } else if has_fb_posts {
            Ok("facebook".to_string())
        } else {
            Err(AppError::BadRequest(
                "could not detect the archive platform (expected a Facebook, Instagram, or Threads export)".into(),
            ))
        }
    })
    .await
    .map_err(|e| AppError::Internal(format!("detect task failed: {e}")))?
}

/// Resolve a media URI to its bytes inside the archive (any platform).
fn read_media(archive: &SharedArchive, uri: &str) -> Option<Vec<u8>> {
    let mut archive = archive.lock().expect("archive mutex poisoned");
    let normalized = normalize_uri(uri);

    if let Some(bytes) = read_by_name(&mut archive, &normalized) {
        return Some(bytes);
    }

    // Fallback: match by basename (Facebook URIs sometimes include an
    // export-root prefix that differs from the archive's internal paths).
    let base = normalized.rsplit('/').next().unwrap_or(&normalized);
    if base.is_empty() {
        return None;
    }
    let mut matches: Vec<String> = archive
        .file_names()
        .filter(|n| n.rsplit('/').next() == Some(base))
        .map(|n| n.to_string())
        .collect();
    matches.sort();
    matches.dedup();
    for name in matches {
        if let Some(bytes) = read_by_name(&mut archive, &name) {
            return Some(bytes);
        }
    }
    None
}

fn read_by_name(archive: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<Vec<u8>> {
    let mut entry = archive.by_name(name).ok()?;
    if entry.is_dir() {
        return None;
    }
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).ok()?;
    Some(buf)
}

fn normalize_uri(uri: &str) -> String {
    let mut s = uri.replace('\\', "/");
    // Strip a leading export root if present.
    for root in [
        "your_activity_across_facebook/",
        "your_facebook_activity/",
        "facebook-",
        "your_instagram_activity/",
        "instagram-",
        "your_threads_activity/",
        "threads-",
    ] {
        if let Some(stripped) = s.strip_prefix(root) {
            s = stripped.to_string();
            break;
        }
    }
    s.trim_start_matches("./")
        .trim_start_matches('/')
        .to_string()
}

/// Sniff a media content type from magic bytes.
fn mime_from_bytes(data: &[u8]) -> &'static str {
    if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        "image/png"
    } else if data.starts_with(b"GIF8") {
        "image/gif"
    } else if data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        "image/webp"
    } else if data.len() >= 12 && &data[4..8] == b"ftyp" {
        "video/mp4"
    } else {
        "application/octet-stream"
    }
}

/// Classify a post's vault content type from its media MIME types (FR-5).
/// Values: 'text' (no media), 'image', 'video', or 'mixed' (image + video).
fn classify_content_type(media_types: &[&'static str]) -> String {
    let mut has_image = false;
    let mut has_video = false;
    for mime in media_types {
        if mime.starts_with("image/") {
            has_image = true;
        } else if mime.starts_with("video/") {
            has_video = true;
        }
    }
    match (has_image, has_video) {
        (true, true) => "mixed".to_string(),
        (true, false) => "image".to_string(),
        (false, true) => "video".to_string(),
        (false, false) => "text".to_string(),
    }
}

// ============================================================================
// SSE progress endpoint
// ============================================================================

#[derive(Debug, Deserialize)]
pub struct ProgressQuery {
    pub token: Option<String>,
}

/// Boxed SSE event stream (both branches of the progress handler share it).
type SseEventStream =
    Box<dyn tokio_stream::Stream<Item = Result<Event, std::convert::Infallible>> + Send + Unpin>;


/// GET /api/import/progress/{session_id}
///
/// Streams import progress as server-sent events. Authentication uses a
/// `?token=` query param (EventSource cannot set headers) validated against
/// the session owner's DID.
pub async fn import_progress(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    Query(params): Query<ProgressQuery>,
) -> Result<Sse<axum::response::sse::KeepAliveStream<SseEventStream>>, AppError> {
    let id = Uuid::parse_str(&session_id).map_err(|_| AppError::BadRequest("invalid session id".into()))?;

    let session = ImportSessionRow::find(&state.db, id)
        .await
        .map_err(AppError::Database)?
        .ok_or_else(|| AppError::NotFound("import session not found".into()))?;

    // Authorize: the token's DID must match the session owner.
    let token = params
        .token
        .ok_or_else(|| AppError::Auth("missing token".into()))?;
    let claims = crate::auth::jwt::validate_access_token(&state.config.jwt_secret, &token)
        .map_err(|_| AppError::Auth("invalid or expired token".into()))?;
    if claims.did.as_deref() != Some(session.user_did.as_str()) {
        return Err(AppError::Forbidden("session belongs to another user".into()));
    }

    // Already settled → send a single terminal event and close.
    if session.status == "completed" || session.status == "failed" {
        let event = if session.status == "completed" {
            ImportEvent::complete(
                id,
                session.imported_posts,
                session.total_posts,
                session.skipped_posts,
                session.media_count,
                session.contacts_count,
                session.error_count,
            )
        } else {
            ImportEvent::failed(id, session.error_message.as_deref().unwrap_or("import failed"))
        };
        let stream: SseEventStream =
            Box::new(tokio_stream::iter(vec![Ok::<_, std::convert::Infallible>(to_sse_event(event))]));
        return Ok(Sse::new(stream).keep_alive(KeepAlive::default()));
    }

    // Snapshot current progress, then stream live events.
    let snapshot = ImportEvent::progress(
        id,
        session.imported_posts,
        session.total_posts,
        session.skipped_posts,
        session.media_count,
        session.contacts_count,
        session.error_count,
    );

    let rx = state.import_hub.subscribe(id);
    let snapshot_stream = tokio_stream::iter(vec![Ok::<_, std::convert::Infallible>(to_sse_event(snapshot))]);
    let live_stream = tokio_stream::wrappers::BroadcastStream::new(rx)
        .filter_map(|item| match item {
            Ok(ev) => Some(Ok::<_, std::convert::Infallible>(to_sse_event(ev))),
            Err(_) => None,
        });

    let stream: SseEventStream =
        Box::new(snapshot_stream.chain(live_stream));
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

fn to_sse_event(ev: ImportEvent) -> Event {
    let kind = ev.kind.clone();
    Event::default()
        .event(kind)
        .json_data(ev)
        .unwrap_or_else(|e| Event::default().event("error").data(format!("{{\"message\":\"{e}\"}}")))
}

// ============================================================================
// Sessions + Vault + Blobs
// ============================================================================

#[derive(Debug, Serialize)]
pub struct SessionEntry {
    pub id: String,
    pub source: String,
    pub status: String,
    pub total_posts: i32,
    pub imported_posts: i32,
    pub skipped_posts: i32,
    pub media_count: i32,
    pub contacts_count: i32,
    pub error_count: i32,
    pub started_at: String,
    pub completed_at: Option<String>,
}

/// GET /api/import/sessions — recent import sessions for the caller.
pub async fn list_sessions(State(state): State<AppState>, headers: HeaderMap) -> AppResult<Json<Vec<SessionEntry>>> {
    let user = authenticated_user(&state, &headers).await?;
    let Some(did) = user.did else {
        return Ok(Json(Vec::new()));
    };
    let rows = ImportSessionRow::list_by_did(&state.db, &did, 20)
        .await
        .map_err(AppError::Database)?;
    let entries = rows
        .into_iter()
        .map(|r| SessionEntry {
            id: r.id.to_string(),
            source: r.source,
            status: r.status,
            total_posts: r.total_posts,
            imported_posts: r.imported_posts,
            skipped_posts: r.skipped_posts,
            media_count: r.media_count,
            contacts_count: r.contacts_count,
            error_count: r.error_count,
            started_at: r.started_at.to_rfc3339(),
            completed_at: r.completed_at.map(|t| t.to_rfc3339()),
        })
        .collect();
    Ok(Json(entries))
}

#[derive(Debug, Deserialize)]
pub struct VaultParams {
    pub platform: Option<String>,
    /// Content type filter: 'text' | 'image' | 'video' | 'mixed'
    pub content_type: Option<String>,
    /// Date range (RFC3339, inclusive lower bound)
    pub date_from: Option<String>,
    /// Date range (RFC3339, inclusive upper bound)
    pub date_to: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct VaultPost {
    pub uri: String,
    pub source_platform: String,
    pub content_type: Option<String>,
    pub content_text: Option<String>,
    pub media: Vec<String>,
    pub original_ts: Option<String>,
    pub original_url: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct VaultResponse {
    pub posts: Vec<VaultPost>,
    pub cursor: Option<String>,
}

/// Parse a vault date-filter bound. Accepts RFC3339 (`2020-01-15T00:00:00Z`)
/// or a bare `YYYY-MM-DD` (the frontend's `<input type="date">` value).
/// `end_of_day=true` maps a bare date to 23:59:59 UTC so single-day ranges
/// are inclusive; `end_of_day=false` maps it to midnight UTC.
fn parse_date_bound(value: &str, end_of_day: bool) -> Option<chrono::DateTime<chrono::Utc>> {
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(value) {
        return Some(dt.with_timezone(&chrono::Utc));
    }
    let date = chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()?;
    let naive = if end_of_day {
        date.and_hms_opt(23, 59, 59)?
    } else {
        date.and_hms_opt(0, 0, 0)?
    };
    Some(chrono::DateTime::from_naive_utc_and_offset(naive, chrono::Utc))
}

/// GET /api/vault — imported archive posts for the caller (FR-5 vault).
///
/// Filters: platform, content type, and date range (original post date).
/// Cursor pagination is by original_ts (descending), matching the sort.
pub async fn vault(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<VaultParams>,
) -> AppResult<Json<VaultResponse>> {
    let user = authenticated_user(&state, &headers).await?;
    let Some(did) = user.did else {
        return Ok(Json(VaultResponse { posts: Vec::new(), cursor: None }));
    };

    let limit = params.limit.unwrap_or(50).clamp(1, 100);
    let cursor_dt = params
        .cursor
        .as_deref()
        .and_then(|c| chrono::DateTime::parse_from_rfc3339(c).ok())
        .map(|dt| dt.with_timezone(&chrono::Utc));
    // Date filters accept RFC3339 or a bare `YYYY-MM-DD` (the frontend's
    // `<input type="date">` value). A bare date_from is midnight UTC; a bare
    // date_to is end-of-day (23:59:59) so a single-day range is inclusive.
    let date_from = params
        .date_from
        .as_deref()
        .and_then(|c| parse_date_bound(c, false))
        .map(|dt| dt.with_timezone(&chrono::Utc));
    let date_to = params
        .date_to
        .as_deref()
        .and_then(|c| parse_date_bound(c, true))
        .map(|dt| dt.with_timezone(&chrono::Utc));

    // Content-type filter: firehose-indexed rows may lack content_type, so
    // fall back to a media-presence heuristic for those rows.
    let content_type = params.content_type.as_deref();
    let type_filter = match content_type {
        Some("text") => Some("AND (ap.content_type = 'text' OR (ap.content_type IS NULL AND ap.media_urls IS NULL))"),
        Some("image") => Some("AND (ap.content_type = 'image' OR (ap.content_type IS NULL AND ap.media_urls IS NOT NULL))"),
        Some("video") => Some("AND ap.content_type = 'video'"),
        Some("mixed") => Some("AND ap.content_type = 'mixed'"),
        _ => None,
    };

    let rows: Vec<(
        String,
        String,
        Option<String>,
        Option<String>,
        Option<Vec<String>>,
        Option<chrono::DateTime<chrono::Utc>>,
        Option<String>,
    )> = sqlx::query_as(
        &format!(
            "SELECT uri, source_platform, content_type, content_text, media_urls, original_ts, original_url
             FROM archive_posts ap
             WHERE author_did = $1
               AND ($2::text IS NULL OR source_platform = $2)
               AND ($3::timestamptz IS NULL OR original_ts < $3)
               AND ($4::timestamptz IS NULL OR original_ts >= $4)
               AND ($5::timestamptz IS NULL OR original_ts <= $5)
               {type_clause}
             ORDER BY original_ts DESC NULLS LAST, created_at DESC
             LIMIT $6",
            type_clause = type_filter.unwrap_or(""),
        ),
    )
    .bind(&did)
    .bind(params.platform.as_deref())
    .bind(cursor_dt)
    .bind(date_from)
    .bind(date_to)
    .bind(limit + 1)
    .fetch_all(&state.db)
    .await
    .map_err(AppError::Database)?;

    let has_more = rows.len() as i64 > limit;
    let rows = &rows[..rows.len().min(limit as usize)];
    let cursor = if has_more {
        rows.last()
            .and_then(|r| r.5)
            .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
    } else {
        None
    };

    let posts = rows
        .iter()
        .map(|(uri, platform, ctype, text, media, ts, url)| VaultPost {
            uri: uri.clone(),
            source_platform: platform.clone(),
            content_type: ctype.clone(),
            content_text: text.clone(),
            media: media.clone().unwrap_or_default(),
            original_ts: ts.map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
            original_url: url.clone(),
        })
        .collect();

    Ok(Json(VaultResponse { posts, cursor }))
}

/// GET /api/blobs/{cid} — serve an imported media blob from the IPLD store.
pub async fn get_blob(
    State(state): State<AppState>,
    Path(cid): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let row = PdsIpldBlockRow::get(&state.db, &cid)
        .await
        .map_err(AppError::Database)?
        .ok_or_else(|| AppError::NotFound("blob not found".into()))?;

    let mime = mime_from_bytes(&row.data);
    Ok((
        [(axum::http::header::CONTENT_TYPE, mime.to_string())],
        row.data,
    ))
}

