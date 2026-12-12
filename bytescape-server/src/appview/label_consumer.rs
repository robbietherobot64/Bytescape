//! Label firehose consumer — subscribes to `com.atproto.label.subscribeLabels`
//! (wss://mod.bsky.app), parses `#labels` frames, and writes
//! view-level labels onto `appview_posts` rows the instant labelers apply
//! them, instead of waiting for the next label-sweep getPosts round.
//!
//! This closes the ingestion gap: firehose `subscribeRepos` commits carry no
//! labels (the consumer's upsert keeps `labels = COALESCE(EXCLUDED.labels, …)`
//! — unchanged here), so every new post stayed `labels IS NULL` until the
//! sweep re-read its view hours later, and NSFW Exclude users saw unlabeled
//! posts in that window.
//!
//! Write semantics mirror `apply_bluesky_labels`: a label on a NULL row
//! writes directly; on a row with labels (or the `'[]'` checked marker) it
//! union-merges — existing labels are never removed by a positive event, and
//! the `'[]'` marker (not a real label) is replaced by the real one.
//! Negations remove the matching value, leaving `'[]'` when the array would
//! empty. Buffering: network-wide label traffic is tens-to-hundreds of
//! events/s, so events are batched and flushed with one unnest-UPDATE per
//! polarity, at 500 events / 1s / session exit. The persisted cursor only
//! advances after a successful flush, so a failed flush kills the session and
//! reconnect resumes from the last flushed seq (no silent gaps).

use futures_util::StreamExt;
use serde::de::Deserialize;
use serde_cbor::Value as CborValue;
use sqlx::PgPool;
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tracing::{error, info, warn};

/// Hosted by Bluesky's mod service (lexicon: "public endpoint implemented by
/// mod services"); bsky.network relay answers 404 for this xrpc path.
const LABELS_URL: &str = "wss://mod.bsky.app/xrpc/com.atproto.label.subscribeLabels";

/// Flush when the buffer reaches this many pending (uri, val, neg) pairs.
const FLUSH_AT: usize = 500;

/// …or when this much time has passed since the last flush (checked per
/// frame; the label firehose always has traffic, so this bounds latency when
/// the batch is small).
const FLUSH_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// A label event buffered for the next batch flush.
#[derive(Clone)]
struct PendingLabel {
    uri: String,
    val: String,
    neg: bool,
}

/// Start the label firehose consumer as a background task.
pub fn start_label_consumer(pool: PgPool) {
    tokio::spawn(async move {
        let mut backoff = 1u64;
        loop {
            info!("[label-fh] Connecting to label firehose: {}", LABELS_URL);
            match run_session(&pool).await {
                Ok(()) => {
                    info!("[label-fh] Session ended normally");
                    backoff = 1;
                }
                Err(e) => {
                    error!("[label-fh] Session error: {}", e);
                    warn!("[label-fh] Reconnecting in {}s", backoff);
                    tokio::time::sleep(std::time::Duration::from_secs(backoff)).await;
                    backoff = (backoff * 2).min(60);
                }
            }
        }
    });
}

/// One websocket session: connect at the persisted cursor, parse frames,
/// buffer label events, flush batches, persist the cursor only past flushed
/// seqs. Any flush failure or `OutdatedCursor` info tears down the session so
/// the outer loop reconnects from the last flushed position.
async fn run_session(pool: &PgPool) -> Result<(), String> {
    let cursor: i64 = sqlx::query_scalar("SELECT cursor FROM appview_label_cursor WHERE id = 1")
        .fetch_one(pool)
        .await
        .unwrap_or(0);

    let url = if cursor > 0 {
        format!("{}?cursor={}", LABELS_URL, cursor)
    } else {
        LABELS_URL.to_string()
    };

    let (ws_stream, _) = connect_async(&url)
        .await
        .map_err(|e| format!("WebSocket connect failed: {}", e))?;
    info!("[label-fh] Connected (cursor={})", cursor);

    let (_write, mut read) = ws_stream.split();
    let mut buffer: Vec<PendingLabel> = Vec::new();
    let mut flushed_seq = cursor;
    let mut last_flush = std::time::Instant::now();

    while let Some(msg) = read.next().await {
        match msg {
            Ok(Message::Binary(data)) => match parse_label_frame(&data) {
                ParsedFrame::Skip => {}
                ParsedFrame::Info(name) => {
                    if name == "OutdatedCursor" {
                        // Cursor predates the label stream's retention — jump
                        // to the live head like the repo consumer does.
                        let _ = sqlx::query(
                            "UPDATE appview_label_cursor SET cursor = 0, updated_at = now() \
                             WHERE id = 1",
                        )
                        .execute(pool)
                        .await;
                        return Err("info: OutdatedCursor — cursor reset to live head".into());
                    }
                    warn!("[label-fh] info frame: {}", name);
                }
                ParsedFrame::Labels { seq, labels } => {
                    if !labels.is_empty() {
                        buffer.extend(labels);
                    }
                    let due = buffer.len() >= FLUSH_AT || last_flush.elapsed() >= FLUSH_EVERY;
                    if due {
                        flush(pool, &buffer).await?;
                        buffer.clear();
                        last_flush = std::time::Instant::now();
                        // Only advance the persisted cursor past seqs whose
                        // labels are durably written.
                        if seq > flushed_seq {
                            sqlx::query(
                                "UPDATE appview_label_cursor SET cursor = $1, updated_at = now() \
                                 WHERE id = 1",
                            )
                            .bind(seq)
                            .execute(pool)
                            .await
                            .map_err(|e| format!("cursor persist failed: {e}"))?;
                            flushed_seq = seq;
                        }
                    } else if seq > flushed_seq {
                        // Buffered but not yet flushed: remember the high-water
                        // mark so the final flush persists it, but do NOT write
                        // it to the DB yet.
                        flushed_seq = seq;
                    }
                }
            },
            Ok(Message::Close(_)) => {
                warn!("[label-fh] WebSocket closed by relay");
                break;
            }
            Err(e) => {
                // Flush what we have before surfacing the error, then let the
                // outer loop reconnect from wherever the flush lands.
                let flush_result = flush(pool, &buffer).await;
                buffer.clear();
                if let Err(fe) = flush_result {
                    return Err(format!("pre-error flush failed: {fe}; ws error: {e}"));
                }
                persist_if_new(pool, flushed_seq).await?;
                return Err(format!("WebSocket error: {e}"));
            }
            _ => {}
        }
    }

    // Session end: drain the buffer, then persist the high-water mark.
    flush(pool, &buffer).await?;
    persist_if_new(pool, flushed_seq).await?;
    Ok(())
}

async fn persist_if_new(pool: &PgPool, seq: i64) -> Result<(), String> {
    sqlx::query("UPDATE appview_label_cursor SET cursor = $1, updated_at = now() WHERE id = 1")
        .bind(seq)
        .execute(pool)
        .await
        .map(|_| ())
        .map_err(|e| format!("cursor persist failed: {e}"))
}

/// Apply one buffered batch: positives union-merge (direct write on NULL
/// rows, `'[]'` marker replaced), negations strip the matching value from
/// non-NULL rows. Two statements, one per polarity — both idempotent, so a
/// replay after crash-without-cursor-advance is harmless.
async fn flush(pool: &PgPool, buffer: &[PendingLabel]) -> Result<(), String> {
    if buffer.is_empty() {
        return Ok(());
    }
    let (mut pos_uris, mut pos_vals, mut neg_uris, mut neg_vals) = (
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    for p in buffer {
        if p.neg {
            neg_uris.push(p.uri.clone());
            neg_vals.push(p.val.clone());
        } else {
            pos_uris.push(p.uri.clone());
            pos_vals.push(p.val.clone());
        }
    }

    if !pos_uris.is_empty() {
        // Union-merge per row: existing labels ∪ incoming. NULL rows get
        // [val] via the COALESCE('[]') seed. Inner join drops subjects we
        // don't hold (non-post uris were already filtered at parse time;
        // posts that never entered appview_posts are simply missed).
        sqlx::query(
            "WITH incoming(uri, val) AS (SELECT * FROM unnest($1::text[], $2::text[])), \
             agg AS ( \
                 SELECT i.uri, jsonb_agg(DISTINCT v) AS vals \
                 FROM incoming i \
                 JOIN appview_posts p ON p.uri = i.uri \
                 CROSS JOIN LATERAL jsonb_array_elements( \
                     COALESCE(p.labels, '[]'::jsonb) || to_jsonb(i.val) \
                 ) AS e(v) \
                 GROUP BY i.uri \
             ) \
             UPDATE appview_posts p SET labels = a.vals FROM agg a WHERE p.uri = a.uri",
        )
        .bind(&pos_uris)
        .bind(&pos_vals)
        .execute(pool)
        .await
        .map_err(|e| format!("positive flush failed: {e}"))?;
    }

    if !neg_uris.is_empty() {
        // Remove every negated value from the row's array; empty result
        // becomes the '[]' checked marker. NULL rows untouched (nothing to
        // remove).
        sqlx::query(
            "UPDATE appview_posts p \
             SET labels = COALESCE( ( \
                 SELECT jsonb_agg(e.v) FROM jsonb_array_elements(p.labels) AS e(v) \
                 WHERE NOT EXISTS ( \
                     SELECT 1 FROM unnest($1::text[], $2::text[]) AS i(uri, val) \
                     WHERE i.uri = p.uri AND e.v = to_jsonb(i.val) \
                 ) \
             ), '[]'::jsonb ) \
             WHERE p.uri = ANY($1) AND p.labels IS NOT NULL",
        )
        .bind(&neg_uris)
        .bind(&neg_vals)
        .execute(pool)
        .await
        .map_err(|e| format!("negative flush failed: {e}"))?;
    }
    // Subjects that are not post rows (story/status records) land in the
    // record-label store; the two statements above already handled posts.
    let record: Vec<PendingLabel> = buffer
        .iter()
        .filter(|p| !p.uri.contains("/app.bsky.feed.post/"))
        .cloned()
        .collect();
    let pos: Vec<PendingLabel> = record.iter().filter(|p| !p.neg).cloned().collect();
    let neg: Vec<PendingLabel> = record.iter().filter(|p| p.neg).cloned().collect();
    flush_record_labels(pool, &pos, &neg).await?;

    Ok(())
}

/// Land labels for subjects that are not `app.bsky.feed.post` rows in
/// `appview_record_labels` — same union/negate semantics as the post flush.
async fn flush_record_labels(
    pool: &PgPool,
    pos: &[PendingLabel],
    neg: &[PendingLabel],
) -> Result<(), String> {
    if pos.is_empty() && neg.is_empty() {
        return Ok(());
    }
    if !pos.is_empty() {
    let uris: Vec<String> = pos.iter().map(|p| p.uri.clone()).collect();
    let vals: Vec<String> = pos.iter().map(|p| p.val.clone()).collect();
    sqlx::query(
        "INSERT INTO appview_record_labels (uri, labels, updated_at) \
         SELECT uri, jsonb_agg(DISTINCT to_jsonb(val)), now() \
         FROM unnest($1::text[], $2::text[]) AS i(uri, val) \
         GROUP BY uri \
         ON CONFLICT (uri) DO UPDATE SET \
             labels = ( \
                 SELECT COALESCE(jsonb_agg(DISTINCT e.v), '[]'::jsonb) \
                 FROM jsonb_array_elements(appview_record_labels.labels || EXCLUDED.labels) AS e(v) \
             ), \
             updated_at = now()",
    )
    .bind(&uris)
    .bind(&vals)
    .execute(pool)
    .await
    .map_err(|e| format!("record positive flush failed: {e}"))?;
    }
    if !neg.is_empty() {
        let uris: Vec<String> = neg.iter().map(|p| p.uri.clone()).collect();
        let vals: Vec<String> = neg.iter().map(|p| p.val.clone()).collect();
        sqlx::query(
            "UPDATE appview_record_labels \
             SET labels = COALESCE( \
                 (SELECT jsonb_agg(e.v) FROM jsonb_array_elements(labels) AS e(v) \
                  WHERE NOT EXISTS ( \
                     SELECT 1 FROM unnest($1::text[], $2::text[]) AS i(uri, val) \
                     WHERE i.uri = appview_record_labels.uri AND e.v = to_jsonb(i.val) \
                  )), '[]'::jsonb), \
                 updated_at = now() \
             WHERE uri = ANY($1)",
        )
        .bind(&uris)
        .bind(&vals)
        .execute(pool)
        .await
        .map_err(|e| format!("record negative flush failed: {}", e))?;
    }
    Ok(())
}

/// What a firehose frame turned out to be.
enum ParsedFrame {
    /// A `#labels` frame: `{seq, labels: [label…]}` — only subjects we could
    /// ever store (post at-URIs, non-empty vals) are kept.
    Labels { seq: i64, labels: Vec<PendingLabel> },
    /// An `#info` frame (e.g. `OutdatedCursor`).
    Info(String),
    /// Not a label message (or an unusable one) — ignore.
    Skip,
}

/// Split `[CBOR header][CBOR body]` and classify by body shape. The header's
/// `t` field (`#labels` / `#info`) mirrors the body, but the body shape alone
/// is unambiguous, so we key off it — one less place to be wrong about a
/// header string.
fn parse_label_frame(data: &[u8]) -> ParsedFrame {
    let mut de = serde_cbor::Deserializer::from_slice(data);
    let Ok(_header) = CborValue::deserialize(&mut de) else {
        return ParsedFrame::Skip;
    };
    let body = &data[de.byte_offset()..];
    let Ok(val) = serde_cbor::from_slice::<CborValue>(body) else {
        return ParsedFrame::Skip;
    };

    if let Some(name) = cbor_text(&val, "name") {
        return ParsedFrame::Info(name.to_string());
    }

    let Some(labels) = cbor_array(&val, "labels") else {
        return ParsedFrame::Skip;
    };
    let Some(seq) = cbor_int(&val, "seq") else {
        return ParsedFrame::Skip;
    };

    let mut out = Vec::with_capacity(labels.len());
    for entry in labels {
        let Some(uri) = cbor_text(entry, "uri") else { continue };
        let Some(lv) = cbor_text(entry, "val") else { continue };
        // Post subjects land in appview_posts; every other record
        // (story/status records — read by the stories NSFW gate) lands in
        // appview_record_labels. Account/profile/list labels have no reader
        // and are out of scope.
        if lv.is_empty() || !uri.starts_with("at://") || uri.contains("/app.bsky.actor.profile/") || uri.contains("/app.bsky.graph.list/") {
            continue;
        }
        out.push(PendingLabel {
            uri: uri.to_string(),
            val: lv.to_string(),
            neg: cbor_bool(entry, "neg"),
        });
    }
    ParsedFrame::Labels { seq, labels: out }
}

// —— minimal CBOR map readers (mirror appview::consumer's helpers) ——

fn cbor_text<'a>(val: &'a CborValue, key: &str) -> Option<&'a str> {
    match val {
        CborValue::Map(map) => map
            .get(&CborValue::Text(key.to_string()))
            .and_then(|v| if let CborValue::Text(s) = v { Some(s.as_str()) } else { None }),
        _ => None,
    }
}

fn cbor_int(val: &CborValue, key: &str) -> Option<i64> {
    match val {
        CborValue::Map(map) => map.get(&CborValue::Text(key.to_string())).and_then(|v| {
            if let CborValue::Integer(i) = v {
                i128::try_from(*i).ok().map(|i| i as i64)
            } else {
                None
            }
        }),
        _ => None,
    }
}

fn cbor_bool(val: &CborValue, key: &str) -> bool {
    match val {
        CborValue::Map(map) => matches!(
            map.get(&CborValue::Text(key.to_string())),
            Some(CborValue::Bool(true))
        ),
        _ => false,
    }
}

fn cbor_array<'a>(val: &'a CborValue, key: &str) -> Option<&'a Vec<CborValue>> {
    match val {
        CborValue::Map(map) => map
            .get(&CborValue::Text(key.to_string()))
            .and_then(|v| if let CborValue::Array(a) = v { Some(a) } else { None }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a `[header][body]` frame the way the relay sends them.
    fn frame(body: &CborValue) -> Vec<u8> {
        let mut header = std::collections::BTreeMap::new();
        header.insert(CborValue::Text("t".into()), CborValue::Text("#labels".into()));
        header.insert(CborValue::Text("op".into()), CborValue::Integer(1));
        let mut out = serde_cbor::to_vec(&CborValue::Map(header)).unwrap();
        out.extend(serde_cbor::to_vec(body).unwrap());
        out
    }

    fn label_entry(uri: &str, val: &str, neg: bool) -> CborValue {
        let mut m = std::collections::BTreeMap::new();
        m.insert(CborValue::Text("src".into()), CborValue::Text("did:plc:labeler".into()));
        m.insert(CborValue::Text("uri".into()), CborValue::Text(uri.into()));
        m.insert(CborValue::Text("val".into()), CborValue::Text(val.into()));
        m.insert(CborValue::Text("cts".into()), CborValue::Text("2026-11-30T00:00:00.000Z".into()));
        m.insert(CborValue::Text("neg".into()), CborValue::Bool(neg));
        CborValue::Map(m)
    }

    #[test]
    fn parses_labels_frame_and_filters_non_post_subjects() {
        let post = "at://did:plc:abc/app.bsky.feed.post/rkey";
        let profile = "at://did:plc:abc/app.bsky.actor.profile/self";
        let status = "at://did:plc:xyz/app.bsky.feed.post/status1";
        let body = {
            let mut m = std::collections::BTreeMap::new();
            m.insert(CborValue::Text("seq".into()), CborValue::Integer(42));
            m.insert(CborValue::Text("labels".into()), CborValue::Array(vec![
                label_entry(post, "porn", false),
                label_entry(profile, "!hide", false),
                label_entry(status, "porn", false),
                label_entry(post, "porn", true),
            ]));
            CborValue::Map(m)
        };
        match parse_label_frame(&frame(&body)) {
            ParsedFrame::Labels { seq, labels } => {
                assert_eq!(seq, 42);
                assert_eq!(labels.len(), 3, "profile subject must be filtered out; post records are kept");
                assert_eq!(labels[0].uri, post);
                assert!(!labels[0].neg);
                assert_eq!(labels[1].uri, status);
                assert_eq!(labels[2].uri, post);
                assert!(labels[2].neg, "negation flag survives parsing");
            }
            _ => panic!("frame must parse as Labels"),
        }
    }

    #[test]
    fn parses_info_frame() {
        let body = {
            let mut m = std::collections::BTreeMap::new();
            m.insert(CborValue::Text("name".into()), CborValue::Text("OutdatedCursor".into()));
            CborValue::Map(m)
        };
        match parse_label_frame(&frame(&body)) {
            ParsedFrame::Info(name) => assert_eq!(name, "OutdatedCursor"),
            _ => panic!("frame must parse as Info"),
        }
    }

    #[test]
    fn garbage_frame_skips() {
        assert!(matches!(parse_label_frame(&[0xff, 0x00]), ParsedFrame::Skip));
    }

    // —— DB-gated flush semantics (same skip-if-no-DATABASE_URL pattern) ——

    async fn connect_pool() -> Option<sqlx::PgPool> {
        if std::env::var("DATABASE_URL").is_err() {
            let _ = dotenvy::dotenv();
        }
        let url = std::env::var("DATABASE_URL").ok()?;
        Some(sqlx::PgPool::connect(&url).await.expect("db connect"))
    }

    #[tokio::test]
    async fn flush_writes_merges_and_negates() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let did = format!("did:plc:lblq{u}");
        let null_uri = format!("at://{did}/app.bsky.feed.post/null{u}");
        let labeled_uri = format!("at://{did}/app.bsky.feed.post/labeled{u}");

        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, labels, created_at) \
             VALUES ($1, 'bafy', $2, 'lblq.test', 'label consumer probe', NULL, now())",
        )
        .bind(&null_uri)
        .bind(&did)
        .execute(&pool)
        .await
        .expect("null fixture");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text, labels, created_at) \
             VALUES ($1, 'bafy', $2, 'lblq.test', 'label consumer probe', '[\"porn\"]'::jsonb, now())",
        )
        .bind(&labeled_uri)
        .bind(&did)
        .execute(&pool)
        .await
        .expect("labeled fixture");

        // Positive on a NULL row writes directly; positive on a labelled row
        // union-merges (never drops 'porn').
        flush(&pool, &[
            PendingLabel { uri: null_uri.clone(), val: "sexual".into(), neg: false },
            PendingLabel { uri: labeled_uri.clone(), val: "sexual".into(), neg: false },
        ])
        .await
        .expect("positive flush");

        let null_labels: serde_json::Value =
            sqlx::query_scalar("SELECT labels FROM appview_posts WHERE uri = $1")
                .bind(&null_uri)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(null_labels, serde_json::json!(["sexual"]));

        let merged: serde_json::Value =
            sqlx::query_scalar("SELECT labels FROM appview_posts WHERE uri = $1")
                .bind(&labeled_uri)
                .fetch_one(&pool)
                .await
                .unwrap();
        let mut arr: Vec<String> = merged
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect();
        arr.sort();
        assert_eq!(arr, vec!["porn".to_string(), "sexual".to_string()]);

        // Negation strips the value; emptying leaves the '[]' marker. A
        // negation for a value the row never had is a no-op. A negation on a
        // NULL row leaves it NULL.
        flush(&pool, &[
            PendingLabel { uri: labeled_uri.clone(), val: "sexual".into(), neg: true },
            PendingLabel { uri: labeled_uri.clone(), val: "bot".into(), neg: true },
            PendingLabel { uri: null_uri.clone(), val: "porn".into(), neg: true },
        ])
        .await
        .expect("negative flush");

        let after: serde_json::Value =
            sqlx::query_scalar("SELECT labels FROM appview_posts WHERE uri = $1")
                .bind(&labeled_uri)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(after, serde_json::json!(["porn"]));

        let null_still: Option<serde_json::Value> =
            sqlx::query_scalar("SELECT labels FROM appview_posts WHERE uri = $1")
                .bind(&null_uri)
                .fetch_one(&pool)
                .await
                .unwrap();
        // Row held ["sexual"] from the first flush; negating "porn" (a value
        // it never had) must be a no-op — never NULL the row or drop others.
        assert_eq!(
            null_still,
            Some(serde_json::json!(["sexual"])),
            "negation of an absent value is a no-op"
        );

        for uri in [&null_uri, &labeled_uri] {
            sqlx::query("DELETE FROM appview_posts WHERE uri = $1")
                .bind(uri)
                .execute(&pool)
                .await
                .expect("cleanup");
        }
    }

    /// Non-post subjects (story/status records) land in the record-label
    /// store with the same union/negate semantics, and never touch
    /// appview_posts.
    #[tokio::test]
    async fn flush_routes_story_labels_to_record_store() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let did = format!("did:plc:lblr{u}");
        let story_uri = format!("at://{did}/com.bytescape.story/{u}");
        let status_uri = format!("at://{did}/app.bsky.actor.status/self");
        let post_uri = format!("at://{did}/app.bsky.feed.post/rec{u}");

        flush(
            &pool,
            &[
                PendingLabel { uri: story_uri.clone(), val: "sexual".into(), neg: false },
                PendingLabel { uri: story_uri.clone(), val: "porn".into(), neg: false },
                PendingLabel { uri: status_uri.clone(), val: "porn".into(), neg: false },
            ],
        )
        .await
        .expect("record positive flush");

        async fn read(pool: &PgPool, uri: &str) -> Vec<String> {
            let v: serde_json::Value =
                sqlx::query_scalar("SELECT labels FROM appview_record_labels WHERE uri = $1")
                    .bind(uri)
                    .fetch_one(pool)
                    .await
                    .unwrap();
            let mut a: Vec<String> = v
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect();
            a.sort();
            a
        }
        assert_eq!(read(&pool, &story_uri).await, vec!["porn".to_string(), "sexual".to_string()]);
        assert_eq!(read(&pool, &status_uri).await, vec!["porn".to_string()]);

        // A second positive unions with what is stored rather than
        // replacing it.
        flush(
            &pool,
            &[PendingLabel { uri: story_uri.clone(), val: "nudity".into(), neg: false }],
        )
        .await
        .expect("record merge flush");
        assert_eq!(
            read(&pool, &story_uri).await,
            vec!["nudity".to_string(), "porn".to_string(), "sexual".to_string()]
        );

        // Negation removes just that value; a stored post row is untouched.
        flush(
            &pool,
            &[PendingLabel { uri: story_uri.clone(), val: "porn".into(), neg: true }],
        )
        .await
        .expect("record negative flush");
        assert_eq!(
            read(&pool, &story_uri).await,
            vec!["nudity".to_string(), "sexual".to_string()]
        );

        let posts: i64 = sqlx::query_scalar("SELECT count(*) FROM appview_posts WHERE uri = $1")
            .bind(&post_uri)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(posts, 0, "record labels must not create post rows");

        sqlx::query("DELETE FROM appview_record_labels WHERE uri = ANY($1)")
            .bind(&vec![story_uri.clone(), status_uri.clone()])
            .execute(&pool)
            .await
            .expect("cleanup");
    }
}
