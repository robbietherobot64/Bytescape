//! Relay firehose consumer — subscribes to wss://bsky.network,
//! parses commit events, and indexes app.bsky.feed.post records.

use sqlx::PgPool;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use futures_util::StreamExt;
use serde_cbor::Value as CborValue;
use tracing::{info, warn, error};

const RELAY_URL: &str = "wss://bsky.network/xrpc/com.atproto.sync.subscribeRepos";

/// Start the relay firehose consumer as a background task.
pub fn start_consumer(pool: PgPool) {
    tokio::spawn(async move {
        let mut backoff = 1u64;
        let mut failures = 0u64;
        loop {
            info!("[AppView] Connecting to relay firehose: {}", RELAY_URL);
            match connect_consumer(&pool).await {
                Ok(()) => {
                    info!("[AppView] Firehose consumer ended normally");
                    backoff = 1;
                    failures = 0;
                }
                Err(e) => {
                    error!("[AppView] Firehose consumer error: {}", e);
                    failures += 1;
                    if failures >= 3 {
                        // The relay refuses multi-day backlogs over
                        // subscribeRepos: a cursor stuck in the past loops
                        // through reset -> replay -> reset forever and never
                        // reaches the present (the "feeds start 3 days ago"
                        // bug). Jump to the live head — retention keeps only
                        // days of history anyway.
                        warn!("[AppView] cursor appears stuck — jumping to live head");
                        let _ = sqlx::query(
                            "UPDATE appview_cursor SET cursor = 0, updated_at = now() WHERE id = 1",
                        )
                        .execute(&pool)
                        .await;
                        failures = 0;
                        backoff = 1;
                    }
                    if backoff < 60 {
                        warn!("[AppView] Reconnecting in {}s", backoff);
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(backoff)).await;
                    backoff = (backoff * 2).min(60);
                }
            }
        }
    });
}

async fn connect_consumer(pool: &PgPool) -> Result<(), String> {
    let cursor: i64 = sqlx::query_scalar("SELECT cursor FROM appview_cursor WHERE id = 1")
        .fetch_one(pool)
        .await
        .unwrap_or(0);

    let url = if cursor > 0 {
        format!("{}?cursor={}", RELAY_URL, cursor)
    } else {
        RELAY_URL.to_string()
    };

    let (ws_stream, resp) = connect_async(&url)
        .await
        .map_err(|e| format!("WebSocket connect failed: {}", e))?;

    info!("[AppView] Connected to relay firehose (cursor={})", cursor);

    let (mut _write, mut read) = ws_stream.split();
    let mut last_cursor = cursor;
    let mut count = 0u64;
    let mut processed = 0u64;
    let mut parse_fails = 0u64;

    while let Some(msg) = read.next().await {
        match msg {
            Ok(Message::Binary(data)) => {
                count += 1;
                if let Err(e) = process_frame(pool, &data, &mut last_cursor).await {
                    if !e.contains("skip") {
                        parse_fails += 1;
                        if parse_fails <= 5 {
                            warn!("[AppView] frame failed: {}", e);
                        }
                    }
                } else {
                    processed += 1;
                }
                if count % 100 == 0 {
                    // Periodic progress: frames seen vs frames fully processed
                    // tells us where the ingest goes missing.
                    info!("[AppView] frames={} processed={} parse_fails={}", count, processed, parse_fails);
                    if let Err(e) = sqlx::query("UPDATE appview_cursor SET cursor = $1, updated_at = now() WHERE id = 1")
                        .bind(last_cursor)
                        .execute(pool)
                        .await {
                        warn!("[AppView] Failed to update cursor: {}", e);
                    }
                }
            }
            Ok(Message::Close(_)) => {
                warn!("[AppView] WebSocket closed by relay");
                break;
            }
            Err(e) => {
                // Persist progress before surfacing the error — losing the
                // cursor on every reset made reconnects replay stale frames.
                if let Err(u) = sqlx::query("UPDATE appview_cursor SET cursor = $1, updated_at = now() WHERE id = 1")
                    .bind(last_cursor)
                    .execute(pool)
                    .await {
                    warn!("[AppView] Failed to save cursor on error: {}", u);
                }
                return Err(format!("WebSocket error: {}", e));
            }
            _ => {}
        }
    }

    if let Err(e) = sqlx::query("UPDATE appview_cursor SET cursor = $1, updated_at = now() WHERE id = 1")
        .bind(last_cursor)
        .execute(pool)
        .await {
        warn!("[AppView] Failed to update final cursor: {}", e);
    }

    Ok(())
}

/// Process a single firehose frame (CBOR header + CBOR body).
async fn process_frame(pool: &PgPool, data: &[u8], cursor: &mut i64) -> Result<(), String> {
    // AT Protocol firehose frame: [CBOR header][CBOR body]
    // Header: {"t": "#commit", "op": 1}
    // Body for #commit: {repo, ops, blocks, rev, seq, since, time}

    use serde::de::Deserialize;
    let mut deserializer = serde_cbor::Deserializer::from_slice(data);
    let header_val: CborValue = Deserialize::deserialize(&mut deserializer)
        .map_err(|e| format!("Header CBOR parse: {}", e))?;

    let header_end = deserializer.byte_offset();
    let body = &data[header_end..];
    let frame_type = cbor_text(&header_val, "t").unwrap_or("");
    
    if frame_type == "#handle" {
        // Handle update event — store DID → handle mapping
        let commit: CborValue = serde_cbor::from_slice(body)
            .map_err(|e| format!("Body CBOR parse (handle): {}", e))?;
        let did = cbor_text(&commit, "did").unwrap_or("");
        let handle = cbor_text(&commit, "handle").unwrap_or("");
        if !did.is_empty() && !handle.is_empty() {
            // Store in did_handle mapping table
            if let Err(e) = sqlx::query(
                "INSERT INTO appview_did_handle (did, handle, resolved_at) VALUES ($1, $2, now())
                 ON CONFLICT (did) DO UPDATE SET handle = EXCLUDED.handle, resolved_at = now()"
            )
            .bind(did).bind(handle)
            .execute(pool).await {
                warn!("[AppView] Failed to upsert did_handle mapping: {}", e);
            }
            
            // Also update existing posts with this DID
            if let Err(e) = sqlx::query("UPDATE appview_posts SET author_handle = $1 WHERE author_did = $2")
                .bind(handle).bind(did)
                .execute(pool).await {
                warn!("[AppView] Failed to update author_handle for {}: {}", did, e);
            }
        }
        return Err("skip: handle event processed".to_string());
    }
    
    if frame_type != "#commit" {
        return Err("skip: not a commit".to_string());
    }

    let commit: CborValue = serde_cbor::from_slice(body)
        .map_err(|e| format!("Body CBOR parse: {} (body len={})", e, body.len()))?;

    // Update cursor from seq
    if let Some(seq) = cbor_int(&commit, "seq") {
        *cursor = seq;
    }

    let did = cbor_text(&commit, "repo").unwrap_or("");
    if did.is_empty() {
        return Err("skip: no repo DID".to_string());
    }

    let ops = match &commit {
        CborValue::Map(map) => map.get(&CborValue::Text("ops".to_string())).and_then(|v| if let CborValue::Array(a) = v { Some(a) } else { None }),
        _ => None,
    };

    let blocks_bytes = match &commit {
        CborValue::Map(map) => map.get(&CborValue::Text("blocks".to_string())).and_then(|v| if let CborValue::Bytes(b) = v { Some(b.clone()) } else { None }),
        _ => None,
    };

    if let Some(ops) = ops {
        for op in ops {
            let action = cbor_text(op, "action").unwrap_or("");
            let path = cbor_text(op, "path").unwrap_or("");

            // Handle post indexing (existing logic)
            if path.starts_with("app.bsky.feed.post/") {
                let uri = format!("at://{}/{}", did, path);

                if action == "create" || action == "update" {
                    let cid_bytes = match op {
                        CborValue::Map(map) => map.get(&CborValue::Text("cid".to_string())).and_then(|v| if let CborValue::Bytes(b) = v { Some(b.clone()) } else { None }),
                        _ => None,
                    };
                    // Store the canonical base32 CID — the op carries raw CID
                    // bytes and a hex dump here poisoned every like/repost
                    // ("Invalid CID string").
                    let cid_str = cid_bytes
                        .as_deref()
                        .and_then(crate::oauth::bluesky::cid_from_bytes)
                        .unwrap_or_default();

                    if let Some(ref blocks_data) = blocks_bytes {
                        if let Some(record) = extract_record_from_car(blocks_data) {
                            // Postgres UTF8 rejects NUL bytes — some network
                            // posts carry them in text.
                            let text = cbor_text(&record, "text").unwrap_or("").replace('\u{0}', "");
                            let created_at = cbor_text(&record, "createdAt");
                            let reply_parent = cbor_text_cborecord(&record, "reply", "parent", "uri");
                            let reply_root = cbor_text_cborecord(&record, "reply", "root", "uri");
                            let langs = match &record {
                                CborValue::Map(map) => map.get(&CborValue::Text("langs".to_string())).and_then(|v| if let CborValue::Array(a) = v { Some(a.iter().filter_map(|v| if let CborValue::Text(s) = v { Some(s.clone()) } else { None }).collect::<Vec<_>>()) } else { None }),
                                _ => None,
                            };

                            // Extract labels (self-labels for NSFW etc.)
                            let labels = extract_labels(&record);

                            // Extract embeds (images, videos, link cards)
                            let (embeds_json, has_media) = extract_embeds(&record, did);

                            let created_ts = created_at.and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|dt| dt.with_timezone(&chrono::Utc));

                            if let Err(e) = sqlx::query(
                                r#"INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, reply_parent, reply_root, languages, created_at, embeds, labels, has_media)
                                   VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
                                   ON CONFLICT (uri) DO UPDATE SET
                                     cid = EXCLUDED.cid, text = EXCLUDED.text,
                                     reply_parent = EXCLUDED.reply_parent, reply_root = EXCLUDED.reply_root,
                                     embeds = EXCLUDED.embeds, labels = EXCLUDED.labels, has_media = EXCLUDED.has_media,
                                     indexed_at = now()"#
                            )
                            .bind(&uri).bind(&cid_str).bind(did)
                            .bind::<Option<&str>>(None).bind(text)
                            .bind(reply_parent.as_deref()).bind(reply_root.as_deref())
                            .bind(langs.as_deref()).bind(created_ts)
                            .bind(embeds_json.as_ref().map(|j| j))
                            .bind(labels.as_ref().map(|j| j))
                            .bind(has_media)
                            .execute(pool).await {
                                warn!("[AppView] Failed to upsert post {}: {}", uri, e);
                            }

                            // Track reply engagement: increment reply_count on parent post
                            if let Some(ref parent_uri) = reply_parent {
                                if !parent_uri.is_empty() {
                                    if let Err(e) = sqlx::query(
                                        "UPDATE appview_posts SET reply_count = reply_count + 1 WHERE uri = $1"
                                    )
                                    .bind(parent_uri)
                                    .execute(pool).await {
                                        warn!("[AppView] Failed to increment reply_count for {}: {}", parent_uri, e);
                                    }
                                }
                            }
                        }
                    }
                } else if action == "delete" {
                    if let Err(e) = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
                        .bind(&uri).execute(pool).await {
                        warn!("[AppView] Failed to delete post {}: {}", uri, e);
                    }
                }
            }

            // Handle like events: increment like_count on the referenced post
            if path.starts_with("app.bsky.feed.like/") && (action == "create" || action == "update") {
                if let Some(ref blocks_data) = blocks_bytes {
                    if let Some(record) = extract_record_from_car_by_field(blocks_data, "subject") {
                        if let Some(subject_uri) = cbor_text_nested(&record, "subject", "uri") {
                            if !subject_uri.is_empty() {
                                if let Err(e) = sqlx::query(
                                    "UPDATE appview_posts SET like_count = like_count + 1 WHERE uri = $1"
                                )
                                .bind(&subject_uri)
                                .execute(pool).await {
                                    warn!("[AppView] Failed to increment like_count for {}: {}", subject_uri, e);
                                }
                            }
                        }
                    }
                }
            }

            // Handle like deletion: decrement like_count on the referenced post
            if path.starts_with("app.bsky.feed.like/") && action == "delete" {
                // For deletes, the subject URI isn't in the record anymore.
                // We can't easily resolve which post was liked, so we skip.
                // The like_count will be corrected by periodic re-indexing.
            }

            // Wide net (2026-10-25): index any other content-bearing record —
            // events, marketplace listings, live streams, custom lexicons — so
            // new AT Protocol content surfaces in the feed before we build
            // dedicated modules. Repos are public by protocol, but private and
            // graph/moderation namespaces are dropped explicitly: chat and
            // social-graph data must never become feed content.
            // Chat in ANY namespace is private — never feed content
            // (place.stream.chat.message proved custom NSIDs need this too).
            let generic_skip = path.contains(".chat.")
                || path.starts_with("chat.")
                || path.starts_with("app.bsky.feed.")
                || path.starts_with("app.bsky.graph.follow/")
                || path.starts_with("app.bsky.graph.block/")
                || path.starts_with("app.bsky.graph.mute/")
                || path.starts_with("app.bsky.graph.listitem")
                || path.starts_with("app.bsky.graph.listblock")
                || path.starts_with("app.bsky.graph.verification")
                || path.starts_with("app.bsky.actor.")
                || path.starts_with("app.bsky.notification.")
                || path.starts_with("app.bsky.labeler.")
                || path.starts_with("chat.")
                || path.starts_with("com.atproto.")
                || !path.contains('/');
            if !generic_skip {
                let uri = format!("at://{}/{}", did, path);
                if action == "create" || action == "update" {
                    let cid_bytes = match op {
                        CborValue::Map(map) => map.get(&CborValue::Text("cid".to_string())).and_then(|v| if let CborValue::Bytes(b) = v { Some(b.clone()) } else { None }),
                        _ => None,
                    };
                    let cid_str = cid_bytes
                        .as_deref()
                        .and_then(crate::oauth::bluesky::cid_from_bytes)
                        .unwrap_or_default();
                    if let Some(ref blocks_data) = blocks_bytes {
                        if let Some(record) = extract_record_from_car_generic(blocks_data) {
                            let text = generic_text(&record);
                            let created_ts = generic_created_at(&record).unwrap_or_else(chrono::Utc::now);
                            let (embeds_json, has_media) = extract_embeds(&record, did);
                            // Records with no text and no media can neither
                            // render in a card nor match interests — pure
                            // signals (pings, likes, streaks, sync records)
                            // are not feed content. Keeps the generic index
                            // content-dense so topic scans stop early.
                            if text.is_empty() && !has_media {
                                continue;
                            }
                            if let Err(e) = sqlx::query(
                                r#"INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, created_at, embeds, has_media)
                                   VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                                   ON CONFLICT (uri) DO UPDATE SET
                                     cid = EXCLUDED.cid, text = EXCLUDED.text,
                                     embeds = EXCLUDED.embeds, has_media = EXCLUDED.has_media,
                                     indexed_at = now()"#
                            )
                            .bind(&uri).bind(&cid_str).bind(did)
                            .bind::<Option<&str>>(None).bind(&text).bind(created_ts)
                            .bind(embeds_json.as_ref().map(|j| j))
                            .bind(has_media)
                            .execute(pool).await {
                                warn!("[AppView] Failed to upsert generic record {}: {}", uri, e);
                            }
                        }
                    }
                } else if action == "delete" {
                    if let Err(e) = sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
                        .bind(&uri).execute(pool).await {
                        warn!("[AppView] Failed to delete record {}: {}", uri, e);
                    }
                }
            }

            // Handle repost events: increment repost_count on the referenced post
            if path.starts_with("app.bsky.feed.repost/") && (action == "create" || action == "update") {
                if let Some(ref blocks_data) = blocks_bytes {
                    if let Some(record) = extract_record_from_car_by_field(blocks_data, "subject") {
                        if let Some(subject_uri) = cbor_text_nested(&record, "subject", "uri") {
                            if !subject_uri.is_empty() {
                                if let Err(e) = sqlx::query(
                                    "UPDATE appview_posts SET repost_count = repost_count + 1 WHERE uri = $1"
                                )
                                .bind(&subject_uri)
                                .execute(pool).await {
                                    warn!("[AppView] Failed to increment repost_count for {}: {}", subject_uri, e);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

/// Extract any record from CAR blocks for custom lexicons: the first block
/// that parses as a map carrying "$type" (MST nodes don't have one).
fn extract_record_from_car_generic(data: &[u8]) -> Option<CborValue> {
    let mut pos = 0;
    let (header_len, n) = read_uvarint(&data[pos..])?;
    pos += n + header_len as usize;
    if pos >= data.len() { return None; }
    while pos < data.len() {
        let (entry_len, n) = match read_uvarint(&data[pos..]) {
            Some(v) => v, None => break,
        };
        pos += n;
        let entry_end = pos + entry_len as usize;
        if entry_end > data.len() { break; }
        let entry = &data[pos..entry_end];
        pos = entry_end;
        for cid_len in [36, 38, 40, 32, 34, 42, 44, 48, 52].iter() {
            if *cid_len >= entry.len() { continue; }
            if let Ok(val) = serde_cbor::from_slice::<CborValue>(&entry[*cid_len..]) {
                if let CborValue::Map(map) = &val {
                    if map.contains_key(&CborValue::Text("$type".to_string())) {
                        return Some(val);
                    }
                }
            }
        }
    }
    None
}

/// Best-effort display text for non-post records (events, listings, …).
fn generic_text(record: &CborValue) -> String {
    let mut parts: Vec<String> = Vec::new();
    let _ = &parts;
    for field in ["title", "name", "text", "description", "caption", "summary", "message", "body"] {
        if let Some(s) = cbor_text(record, field) {
            if !s.is_empty() && !parts.iter().any(|p| p.as_str() == s) {
                parts.push(s.to_string());
            }
        }
    }
    parts.join("\n").replace('\u{0}', "")
}

/// Creation time for non-post records. Event dates ("startsAt") are
/// deliberately excluded: future timestamps fall outside feed windows.
fn generic_created_at(record: &CborValue) -> Option<chrono::DateTime<chrono::Utc>> {
    for field in ["createdAt", "publishedAt", "updatedAt"] {
        if let Some(s) = cbor_text(record, field) {
            if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&s) {
                return Some(dt.with_timezone(&chrono::Utc));
            }
        }
    }
    None
}

/// Extract a post record from CAR-encoded blocks.
/// CAR format: [header section][CID+block pairs...]
fn extract_record_from_car(data: &[u8]) -> Option<CborValue> {
    let mut pos = 0;
    let (header_len, n) = read_uvarint(&data[pos..])?;
    pos += n + header_len as usize;
    if pos >= data.len() { return None; }

    while pos < data.len() {
        let (entry_len, n) = match read_uvarint(&data[pos..]) {
            Some(v) => v, None => break,
        };
        pos += n;
        let entry_end = pos + entry_len as usize;
        if entry_end > data.len() { break; }
        let entry = &data[pos..entry_end];
        pos = entry_end;

        // Entry: [CID bytes][DAG-CBOR block data]
        // CID v1 is typically 36 bytes. Try common CID lengths.
        for cid_len in [36, 38, 40, 32, 34, 42, 44, 48, 52].iter() {
            if *cid_len >= entry.len() { continue; }
            if let Ok(val) = serde_cbor::from_slice::<CborValue>(&entry[*cid_len..]) {
                // Check if this looks like a post record (has "text" field)
                if cbor_text(&val, "text").is_some() {
                    return Some(val);
                }
            }
        }
    }
    None
}

/// Extract a record from CAR-encoded blocks by looking for a specific field name.
/// Used for like/repost records which have a "subject" field instead of "text".
fn extract_record_from_car_by_field(data: &[u8], field_name: &str) -> Option<CborValue> {
    let mut pos = 0;
    let (header_len, n) = read_uvarint(&data[pos..])?;
    pos += n + header_len as usize;
    if pos >= data.len() { return None; }

    while pos < data.len() {
        let (entry_len, n) = match read_uvarint(&data[pos..]) {
            Some(v) => v, None => break,
        };
        pos += n;
        let entry_end = pos + entry_len as usize;
        if entry_end > data.len() { break; }
        let entry = &data[pos..entry_end];
        pos = entry_end;

        for cid_len in [36, 38, 40, 32, 34, 42, 44, 48, 52].iter() {
            if *cid_len >= entry.len() { continue; }
            if let Ok(val) = serde_cbor::from_slice::<CborValue>(&entry[*cid_len..]) {
                if cbor_text(&val, field_name).is_some() {
                    return Some(val);
                }
            }
        }
    }
    None
}

fn read_uvarint(data: &[u8]) -> Option<(u64, usize)> {
    let mut result = 0u64;
    let mut shift = 0u32;
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        i += 1;
        result |= ((b & 0x7f) as u64) << shift;
        if b & 0x80 == 0 { return Some((result, i)); }
        shift += 7;
        if shift >= 64 { return None; }
    }
    None
}

// === CBOR helper functions ===

fn cbor_text<'a>(val: &'a CborValue, key: &str) -> Option<&'a str> {
    match val {
        CborValue::Map(map) => map.get(&CborValue::Text(key.to_string())).and_then(|v| if let CborValue::Text(s) = v { Some(s.as_str()) } else { None }),
        _ => None,
    }
}

fn cbor_int(val: &CborValue, key: &str) -> Option<i64> {
    match val {
        CborValue::Map(map) => map.get(&CborValue::Text(key.to_string())).and_then(|v| if let CborValue::Integer(i) = v { Some(i128_to_i64(*i)) } else { None }),
        _ => None,
    }
}

fn cbor_text_cborecord(val: &CborValue, key1: &str, key2: &str, key3: &str) -> Option<String> {
    // Navigate: val[key1][key2][key3] where key1 and key2 are maps, key3 is text
    match val {
        CborValue::Map(map) => {
            map.get(&CborValue::Text(key1.to_string())).and_then(|v1| {
                match v1 {
                    CborValue::Map(m2) => m2.get(&CborValue::Text(key2.to_string())).and_then(|v2| {
                        match v2 {
                            CborValue::Map(m3) => m3.get(&CborValue::Text(key3.to_string())).and_then(|v3| {
                                if let CborValue::Text(s) = v3 { Some(s.clone()) } else { None }
                            }),
                            _ => None,
                        }
                    }),
                    _ => None,
                }
            })
        }
        _ => None,
    }
}

/// Navigate val[key1][key2] and return the text value.
/// Used for extracting subject.uri from like/repost records.
fn cbor_text_nested(val: &CborValue, key1: &str, key2: &str) -> Option<String> {
    match val {
        CborValue::Map(map) => {
            map.get(&CborValue::Text(key1.to_string())).and_then(|v1| {
                match v1 {
                    CborValue::Map(m2) => m2.get(&CborValue::Text(key2.to_string())).and_then(|v2| {
                        if let CborValue::Text(s) = v2 { Some(s.clone()) } else { None }
                    }),
                    _ => None,
                }
            })
        }
        _ => None,
    }
}
fn i128_to_i64(i: i128) -> i64 {
    if i > i64::MAX as i128 { i64::MAX }
    else if i < i64::MIN as i128 { i64::MIN }
    else { i as i64 }
}

/// Convert raw CID bytes (from DAG-CBOR blob ref) to a base32 CID string (bafy...)
/// CIDv1 format: [version][codec][multihash]
/// We encode as base32 lower-case with "b" prefix.
fn cid_bytes_to_string(bytes: &[u8]) -> String {
    // In DAG-CBOR, CID references are encoded with a 0x00 multibase prefix byte
    // followed by the raw CIDv1 bytes: [version=0x01, codec, multihash...]
    // We skip the 0x00 prefix and base32-encode the CID.
    let cid_bytes = if bytes.len() > 1 && bytes[0] == 0x00 {
        &bytes[1..]
    } else {
        bytes
    };
    
    let mut base32 = String::new();
    const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
    let mut buffer: u32 = 0;
    let mut bits: u32 = 0;
    for &b in cid_bytes {
        buffer = (buffer << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            base32.push(ALPHABET[((buffer >> bits) & 0x1f) as usize] as char);
        }
    }
    if bits > 0 {
        base32.push(ALPHABET[((buffer << (5 - bits)) & 0x1f) as usize] as char);
    }
    format!("b{}", base32)
}

/// Extract self-labels from a post record (NSFW, etc.)
/// Returns a JSON array of label strings like ["!warn", "nsfw", "porn"]
fn extract_labels(record: &CborValue) -> Option<serde_json::Value> {
    let labels_val = match record {
        CborValue::Map(map) => map.get(&CborValue::Text("labels".to_string())),
        _ => None,
    }?;
    
    // labels can be a self-labels object: { "$type": "com.atproto.label.defs#selfLabels", "values": [{ "val": "nsfw" }] }
    let values = match labels_val {
        CborValue::Map(map) => map.get(&CborValue::Text("values".to_string())),
        _ => None,
    }?;
    
    if let CborValue::Array(arr) = values {
        let labels: Vec<String> = arr.iter().filter_map(|v| {
            match v {
                CborValue::Map(m) => m.get(&CborValue::Text("val".to_string())).and_then(|v| if let CborValue::Text(s) = v { Some(s.clone()) } else { None }),
                _ => None,
            }
        }).collect();
        
        if labels.is_empty() { return None; }
        return Some(serde_json::Value::Array(labels.into_iter().map(serde_json::Value::String).collect()));
    }
    
    None
}

/// Extract embeds from a post record (images, videos, link cards).
/// Returns (JSON representation, has_media flag)
fn extract_embeds(record: &CborValue, author_did: &str) -> (Option<serde_json::Value>, bool) {
    let embed_val = match record {
        CborValue::Map(map) => {
            // Try both "embed" and "$type" as keys
            map.get(&CborValue::Text("embed".to_string()))
        },
        _ => None,
    };
    
    let embed = match embed_val {
        Some(e) => e,
        None => return (None, false),
    };
    
    // Debug: dump all keys in the embed
    if let CborValue::Map(map) = embed {
        let keys: Vec<String> = map.keys().filter_map(|k| if let CborValue::Text(s) = k { Some(s.clone()) } else { None }).collect();
    }
    
    let embed_type = cbor_text(embed, "$type").unwrap_or("");
    
    if embed_type.contains("images") {
        // Image embed: { images: [{ alt, image: { ref: { $link }, mimeType, ... }, thumb, fullsize }] }
        let images = match embed {
            CborValue::Map(map) => map.get(&CborValue::Text("images".to_string())),
            _ => None,
        };
        
        if let Some(CborValue::Array(arr)) = images {
            let mut media_urls = vec![];
            for img in arr {
                let alt = cbor_text(img, "alt").unwrap_or("");
                
                // Debug: dump image keys
                if let CborValue::Map(m) = img {
                    let keys: Vec<String> = m.keys().filter_map(|k| if let CborValue::Text(s) = k { Some(s.clone()) } else { None }).collect();
                }
                
                // Get image blob — structure: { "$type": "blob", "ref": { "$link": "bafy..." }, "mimeType": "image/jpeg", "size": N }
                let image_blob = match img {
                    CborValue::Map(map) => map.get(&CborValue::Text("image".to_string())),
                    _ => None,
                };
                
                let cid = match image_blob {
                    Some(CborValue::Map(blob_map)) => {
                        let ref_val = blob_map.get(&CborValue::Text("ref".to_string()));
                        ref_val.and_then(|r| {
                            match r {
                                CborValue::Bytes(b) => Some(cid_bytes_to_string(b)),
                                CborValue::Map(ref_map) => ref_map.get(&CborValue::Text("$link".to_string())).and_then(|l| if let CborValue::Text(s) = l { Some(s.clone()) } else { None }),
                                _ => None,
                            }
                        })
                    },
                    Some(CborValue::Tag(tag, val)) => {
                        // Tag 42 = CID in DAG-CBOR
                        if let CborValue::Bytes(b) = val.as_ref() {
                            Some(hex::encode(b))
                        } else { None }
                    },
                    _ => {
                        None
                    }
                };
                
                let mime = image_blob.and_then(|b| if let CborValue::Map(m) = b { m.get(&CborValue::Text("mimeType".to_string())).and_then(|v| if let CborValue::Text(s) = v { Some(s.clone()) } else { None }) } else { None }).unwrap_or_default();
                
                
                if let Some(cid) = cid {
                    // Bluesky blob URLs: https://cdn.bsky.app/img/feed_thumbnail/plain/{did}/{cid}@jpeg
                    // We don't have the author DID here easily, so store the CID and resolve later
                    media_urls.push(serde_json::json!({
                        "type": "image",
                        "cid": cid,
                        "mime_type": mime,
                        "alt": alt,
                    }));
                }
            }
            
            if !media_urls.is_empty() {
                return (Some(serde_json::Value::Array(media_urls.clone())), true);
            }
        }
    } else if embed_type.contains("video") {
        // Video embed — the video is a blob, playlist URL is at cdn.bsky.app/hls/{did}/{cid}/playlist.m3u8
        let video_blob = match embed {
            CborValue::Map(map) => map.get(&CborValue::Text("video".to_string())),
            _ => None,
        };
        let cid = match video_blob {
            Some(CborValue::Map(blob_map)) => {
                blob_map.get(&CborValue::Text("ref".to_string())).and_then(|r| {
                    match r {
                        CborValue::Bytes(b) => Some(cid_bytes_to_string(b)),
                        CborValue::Map(ref_map) => ref_map.get(&CborValue::Text("$link".to_string())).and_then(|l| if let CborValue::Text(s) = l { Some(s.clone()) } else { None }),
                        _ => None,
                    }
                })
            },
            _ => None,
        };
        if let Some(cid) = cid {
            // We don't have the author DID here, so we'll store the CID and resolve in the feed
            return (Some(serde_json::json!([{"type": "video", "cid": cid}])), true);
        }
    } else if embed_type.contains("record") {
        // Quote post — extract the quoted post URI
        let record = match embed {
            CborValue::Map(map) => map.get(&CborValue::Text("record".to_string())),
            _ => None,
        };
        let uri = match record {
            Some(CborValue::Map(rec_map)) => rec_map.get(&CborValue::Text("uri".to_string())).and_then(|v| if let CborValue::Text(s) = v { Some(s.clone()) } else { None }),
            _ => None,
        };
        if let Some(uri) = uri {
            return (Some(serde_json::json!([{"type": "quote", "uri": uri}])), false);
        }
    } else if embed_type.contains("external") {
        // Link card — extract URI, title, description, and thumbnail
        let external = match embed {
            CborValue::Map(map) => map.get(&CborValue::Text("external".to_string())),
            _ => None,
        };
        if let Some(ext) = external {
            let uri = cbor_text(ext, "uri").unwrap_or("");
            let title = cbor_text(ext, "title").unwrap_or("");
            let desc = cbor_text(ext, "description").unwrap_or("");
            // Extract thumbnail — it's a blob ref in the "thumb" field
            let thumb = match ext {
                CborValue::Map(map) => map.get(&CborValue::Text("thumb".to_string())),
                _ => None,
            };
            let thumb_cid = match thumb {
                Some(CborValue::Map(blob_map)) => {
                    blob_map.get(&CborValue::Text("ref".to_string())).and_then(|r| {
                        match r {
                            CborValue::Bytes(b) => Some(cid_bytes_to_string(b)),
                            CborValue::Map(ref_map) => ref_map.get(&CborValue::Text("$link".to_string())).and_then(|l| if let CborValue::Text(s) = l { Some(s.clone()) } else { None }),
                            _ => None,
                        }
                    })
                }
                _ => None,
            };
            // We need the author DID for the CDN URL — get it from the record
            let thumb_url = thumb_cid.map(|cid| format!("https://cdn.bsky.app/img/feed_thumbnail/plain/{}/{}@jpeg", author_did, cid));
            return (Some(serde_json::json!([{"type": "link", "url": uri, "title": title, "description": desc, "thumbnail": thumb_url}])), false);
        }
    }
    
    (None, false)
}
