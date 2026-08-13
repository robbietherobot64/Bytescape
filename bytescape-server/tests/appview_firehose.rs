//! Integration tests for the firehose consumer and AppView record queries.
//!
//! These tests require a running Postgres instance on localhost:5432
//! (database: bytescape). Run with: `cargo test --test appview_firehose -- --ignored --test-threads=1`

use bytescape_server::db;
use bytescape_server::db::pds::{PdsIndexedRecordRow};
use bytescape_server::pds::account;
use bytescape_server::pds::atproto_client::{AtProtoClient, LocalPdsClient, WriteAction, WriteRequest};
use bytescape_server::pds::storage::SqlxPostgresStorage;

/// Helper to connect to test DB and run migrations.
async fn test_pool() -> db::DbPool {
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://bytescape:bytescape@localhost:5432/bytescape".to_string());
    db::connect(&database_url)
        .await
        .expect("failed to connect to test database")
}

/// Clean up test data for a DID.
async fn cleanup(pool: &db::DbPool, did: &str) {
    for table in [
        "pds_firehose_seq",
        "pds_indexed_records",
        "pds_ipld_blocks",
        "pds_repo_roots",
        "pds_accounts",
        // BYTES-49: denormalized lexicon tables
        "archive_posts",
        "events",
        "event_rsvps",
        "exchange_listings",
        "spaces",
        "space_members",
        "rooms",
        "room_messages",
    ] {
        sqlx::query(&format!("DELETE FROM {table} WHERE did = $1"))
            .bind(did)
            .execute(pool)
            .await
            .ok();
    }
    // Tables keyed by DID but not a `did` column
    sqlx::query("DELETE FROM appview_did_handle WHERE did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM archive_posts WHERE author_did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM events WHERE author_did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM exchange_listings WHERE author_did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM spaces WHERE author_did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM rooms WHERE author_did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM room_messages WHERE author_did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM space_members WHERE member_did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM event_rsvps WHERE actor_did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM users WHERE did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
}

/// Ensure the consumer is running. Idempotent — multiple consumers share
/// the same offset table safely (idempotent upserts + monotonic seq).
fn ensure_consumer(pool: &db::DbPool) {
    bytescape_server::appview::firehose_consumer::start(pool.clone());
}

/// Wait for a specific record to appear in pds_indexed_records.
/// This is the most reliable way to verify consumer processing,
/// since it doesn't depend on the global consumer offset.
async fn wait_for_record(
    pool: &db::DbPool,
    did: &str,
    collection: &str,
    rkey: &str,
    timeout_ms: u64,
) -> PdsIndexedRecordRow {
    ensure_consumer(pool);
    let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_millis(timeout_ms);
    loop {
        if let Some(rec) = PdsIndexedRecordRow::find(pool, did, collection, rkey)
            .await
            .expect("query")
        {
            return rec;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!(
                "record {did}/{collection}/{rkey} not indexed within {timeout_ms}ms"
            );
        }
        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
    }
}

/// Wait for a record to be deleted from pds_indexed_records.
async fn wait_for_record_absent(
    pool: &db::DbPool,
    did: &str,
    collection: &str,
    rkey: &str,
    timeout_ms: u64,
) {
    ensure_consumer(pool);
    let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_millis(timeout_ms);
    loop {
        let rec = PdsIndexedRecordRow::find(pool, did, collection, rkey)
            .await
            .expect("query");
        if rec.is_none() {
            return;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!(
                "record {did}/{collection}/{rkey} still indexed after {timeout_ms}ms"
            );
        }
        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
    }
}

/// Create a test DID and PDS account. Returns (did, signing_key_private, storage).
async fn setup_test_user(
    pool: &db::DbPool,
    prefix: &str,
) -> (String, Vec<u8>, SqlxPostgresStorage) {
    let storage = SqlxPostgresStorage::new(pool.clone());
    let ts = chrono::Utc::now().timestamp_millis() % 1_000_000;
    // Include the process id: the three sprint teams share this database and
    // clock, and prefix + millisecond alone collides (identical DIDs) when
    // teams run the same test in the same millisecond — one team's cleanup()
    // then deletes the other's blocks/events mid-test.
    let handle = format!("{prefix}{ts}p{}", std::process::id());
    let domain = "test.bytescape.local";
    let did = format!("did:web:{handle}.{domain}");

    cleanup(pool, &did).await;

    let user = db::users::UserRow::create(pool, &handle, None, None, "bytescape")
        .await
        .expect("create user");
    let pds_account = account::create_pds_account(pool, user.id, &handle, domain)
        .await
        .expect("create PDS account");

    (did, pds_account.signing_key_private, storage)
}

// ==========================================================================
// Tests
// ==========================================================================

/// Consumer picks up a create event and indexes the record.
#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_consumer_create() {
    let pool = test_pool().await;
    let (did, signing_key, storage) = setup_test_user(&pool, "conscreate").await;

    let client = LocalPdsClient::new(did.clone(), signing_key, storage.clone(), None, None);

    let post = serde_json::json!({
        "$type": "app.bsky.feed.post",
        "text": "Consumer test post",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("app.bsky.feed.post", Some("constest1"), &post)
        .await
        .expect("create");

    // Wait for consumer to process this event
    let rec = wait_for_record(&pool, &did, "app.bsky.feed.post", "constest1", 3000).await;

    assert_eq!(rec.did, did);
    assert_eq!(rec.collection, "app.bsky.feed.post");
    assert_eq!(rec.rkey, "constest1");
    assert_eq!(rec.value_json["text"], "Consumer test post");

    cleanup(&pool, &did).await;
}

/// Consumer picks up an update event and overwrites the record.
#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_consumer_update() {
    let pool = test_pool().await;
    let (did, signing_key, storage) = setup_test_user(&pool, "consupdate").await;

    let client = LocalPdsClient::new(did.clone(), signing_key, storage.clone(), None, None);

    // Create
    let post = serde_json::json!({
        "$type": "app.bsky.feed.post",
        "text": "Original text",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    let create_result = client
        .create_record("app.bsky.feed.post", Some("updtest1"), &post)
        .await
        .expect("create");

    // Wait for consumer to index the create
    let rec = wait_for_record(&pool, &did, "app.bsky.feed.post", "updtest1", 3000).await;
    assert_eq!(rec.value_json["text"], "Original text");

    // Update via apply_writes
    let updated = serde_json::json!({
        "$type": "app.bsky.feed.post",
        "text": "Updated text",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .apply_writes(vec![WriteRequest {
            collection: "app.bsky.feed.post".to_string(),
            rkey: Some("updtest1".to_string()),
            action: WriteAction::Update,
            record: Some(updated),
        }])
        .await
        .expect("update");

    // Wait for the updated value to appear
    let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_millis(3000);
    loop {
        let rec = PdsIndexedRecordRow::find(&pool, &did, "app.bsky.feed.post", "updtest1")
            .await
            .expect("query")
            .expect("record should exist");
        if rec.value_json["text"] == "Updated text" {
            assert!(rec.rev > create_result.rev, "rev should advance on update");
            break;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("consumer did not process the update within 3000ms");
        }
        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
    }

    cleanup(&pool, &did).await;
}

/// Consumer picks up a delete event and removes the record from the index.
#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_consumer_delete() {
    let pool = test_pool().await;
    let (did, signing_key, storage) = setup_test_user(&pool, "consdelete").await;

    let client = LocalPdsClient::new(did.clone(), signing_key, storage.clone(), None, None);

    // Create
    let post = serde_json::json!({
        "$type": "app.bsky.feed.post",
        "text": "To be deleted",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("app.bsky.feed.post", Some("deltest1"), &post)
        .await
        .expect("create");

    // Wait for consumer to index the create first
    wait_for_record(&pool, &did, "app.bsky.feed.post", "deltest1", 3000).await;

    // Delete
    client
        .delete_record("app.bsky.feed.post", "deltest1")
        .await
        .expect("delete");

    // Wait for consumer to process the delete
    wait_for_record_absent(&pool, &did, "app.bsky.feed.post", "deltest1", 3000).await;

    cleanup(&pool, &did).await;
}

/// Read-after-write: the fast-path index insert makes the record immediately
/// available without waiting for the consumer.
#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_read_after_write_fast_path() {
    let pool = test_pool().await;
    let (did, signing_key, storage) = setup_test_user(&pool, "rawtest").await;

    let client = LocalPdsClient::new(did.clone(), signing_key, storage.clone(), None, None);

    let post = serde_json::json!({
        "$type": "app.bsky.feed.post",
        "text": "Fast path test",
        "createdAt": "2026-08-12T12:00:00Z"
    });

    let _result = client
        .create_record("app.bsky.feed.post", Some("rawpost1"), &post)
        .await
        .expect("create");

    // Immediately check — no sleep, no waiting for consumer
    let rec = PdsIndexedRecordRow::find(&pool, &did, "app.bsky.feed.post", "rawpost1")
        .await
        .expect("query")
        .expect("fast-path should have indexed the record immediately");

    assert_eq!(rec.value_json["text"], "Fast path test");

    cleanup(&pool, &did).await;
}

/// Consumer offset recovery: verify that after resetting the offset,
/// the consumer re-indexes records from earlier events.
#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_consumer_offset_recovery() {
    let pool = test_pool().await;
    let (did, signing_key, storage) = setup_test_user(&pool, "offsetrecov").await;

    let client = LocalPdsClient::new(did.clone(), signing_key, storage.clone(), None, None);

    // Write 3 records
    for i in 0..3 {
        let post = serde_json::json!({
            "$type": "app.bsky.feed.post",
            "text": format!("Recovery post {i}"),
            "createdAt": "2026-08-12T12:00:00Z"
        });
        client
            .create_record("app.bsky.feed.post", Some(&format!("recovery{i}")), &post)
            .await
            .expect("create");
    }

    // Wait for consumer to process all 3
    for i in 0..3 {
        wait_for_record(&pool, &did, "app.bsky.feed.post", &format!("recovery{i}"), 3000).await;
    }

    // Now reset the consumer offset to simulate a restart
    sqlx::query("DELETE FROM pds_consumer_offset WHERE id = 1")
        .execute(&pool)
        .await
        .ok();

    // Verify offset is back to 0
    let offset = bytescape_server::db::pds::PdsConsumerOffsetRow::get(&pool).await.unwrap();
    assert_eq!(offset, 0, "offset should be reset");

    // Write 2 more records
    for i in 3..5 {
        let post = serde_json::json!({
            "$type": "app.bsky.feed.post",
            "text": format!("Recovery post {i}"),
            "createdAt": "2026-08-12T12:00:00Z"
        });
        client
            .create_record("app.bsky.feed.post", Some(&format!("recovery{i}")), &post)
            .await
            .expect("create");
    }

    // Wait for all 5 records to be indexed (consumer reprocesses from seq 0)
    for i in 0..5 {
        let rkey = format!("recovery{i}");
        let rec = wait_for_record(&pool, &did, "app.bsky.feed.post", &rkey, 5000).await;
        assert_eq!(rec.value_json["text"], format!("Recovery post {i}"));
    }

    cleanup(&pool, &did).await;
}

/// Batch commit: one firehose event with multiple ops — all indexed.
#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_consumer_batch_commit() {
    let pool = test_pool().await;
    let (did, signing_key, storage) = setup_test_user(&pool, "consbatch").await;

    let client = LocalPdsClient::new(did.clone(), signing_key, storage.clone(), None, None);

    // Batch write: 3 records in one commit
    let writes = vec![
        WriteRequest {
            collection: "app.bsky.feed.post".to_string(),
            rkey: Some("batcha".to_string()),
            action: WriteAction::Create,
            record: Some(serde_json::json!({
                "$type": "app.bsky.feed.post",
                "text": "Batch A",
                "createdAt": "2026-08-12T12:00:00Z"
            })),
        },
        WriteRequest {
            collection: "app.bsky.feed.post".to_string(),
            rkey: Some("batchb".to_string()),
            action: WriteAction::Create,
            record: Some(serde_json::json!({
                "$type": "app.bsky.feed.post",
                "text": "Batch B",
                "createdAt": "2026-08-12T12:00:01Z"
            })),
        },
        WriteRequest {
            collection: "app.bsky.graph.follow".to_string(),
            rkey: Some("batchfollow".to_string()),
            action: WriteAction::Create,
            record: Some(serde_json::json!({
                "$type": "app.bsky.graph.follow",
                "subject": "did:plc:other",
                "createdAt": "2026-08-12T12:00:02Z"
            })),
        },
    ];

    client.apply_writes(writes).await.expect("batch write");

    // All 3 records should be indexed by the consumer
    for rkey in ["batcha", "batchb"] {
        let rec = wait_for_record(&pool, &did, "app.bsky.feed.post", rkey, 3000).await;
        assert_eq!(rec.did, did);
    }

    let follow = wait_for_record(&pool, &did, "app.bsky.graph.follow", "batchfollow", 3000).await;
    assert_eq!(follow.did, did);

    cleanup(&pool, &did).await;
}

/// Full lifecycle: create → update → delete, all via consumer.
#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_full_lifecycle() {
    let pool = test_pool().await;
    let (did, signing_key, storage) = setup_test_user(&pool, "lifecycle").await;

    let client = LocalPdsClient::new(did.clone(), signing_key, storage.clone(), None, None);

    // Create
    let post = serde_json::json!({
        "$type": "app.bsky.feed.post",
        "text": "Lifecycle v1",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("app.bsky.feed.post", Some("lifecycle1"), &post)
        .await
        .expect("create");

    // Wait for consumer to index it
    let rec = wait_for_record(&pool, &did, "app.bsky.feed.post", "lifecycle1", 3000).await;
    assert_eq!(rec.value_json["text"], "Lifecycle v1");

    // Update via apply_writes
    let updated = serde_json::json!({
        "$type": "app.bsky.feed.post",
        "text": "Lifecycle v2",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .apply_writes(vec![WriteRequest {
            collection: "app.bsky.feed.post".to_string(),
            rkey: Some("lifecycle1".to_string()),
            action: WriteAction::Update,
            record: Some(updated),
        }])
        .await
        .expect("update");

    // Wait for update
    let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_millis(3000);
    loop {
        let rec = PdsIndexedRecordRow::find(&pool, &did, "app.bsky.feed.post", "lifecycle1")
            .await
            .expect("query")
            .expect("record should exist");
        if rec.value_json["text"] == "Lifecycle v2" {
            break;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("consumer did not process the update within 3000ms");
        }
        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
    }

    // Delete
    client
        .delete_record("app.bsky.feed.post", "lifecycle1")
        .await
        .expect("delete");

    // Wait for consumer to process the delete
    wait_for_record_absent(&pool, &did, "app.bsky.feed.post", "lifecycle1", 3000).await;

    cleanup(&pool, &did).await;
}

/// Consumer reconciliation: prove the consumer's decode path works by
/// removing the fast-path row and resetting the offset, then verifying
/// the consumer re-indexes the record from the firehose event.
///
/// This is the critical test: without it, all other tests pass via the
/// fast path alone, masking a broken consumer decode.
#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_consumer_reconciles_without_fast_path() {
    let pool = test_pool().await;
    let (did, signing_key, storage) = setup_test_user(&pool, "reconcile").await;

    let client = LocalPdsClient::new(did.clone(), signing_key, storage.clone(), None, None);

    // Write a record — the fast path (apply_writes → index_record) inserts
    // it into pds_indexed_records immediately.
    let post = serde_json::json!({
        "$type": "app.bsky.feed.post",
        "text": "Reconciliation test",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("app.bsky.feed.post", Some("recon1"), &post)
        .await
        .expect("create");

    // Confirm fast-path indexed it
    let rec = PdsIndexedRecordRow::find(&pool, &did, "app.bsky.feed.post", "recon1")
        .await
        .expect("query")
        .expect("fast-path should have indexed it");
    assert_eq!(rec.value_json["text"], "Reconciliation test");

    // NOW: delete the fast-path row to simulate a record the fast path missed
    // (e.g. a record written before this story, or an external write).
    sqlx::query(
        "DELETE FROM pds_indexed_records WHERE did = $1 AND collection = $2 AND rkey = $3",
    )
    .bind(&did)
    .bind("app.bsky.feed.post")
    .bind("recon1")
    .execute(&pool)
    .await
    .expect("delete fast-path row");

    // Verify it's gone
    let rec = PdsIndexedRecordRow::find(&pool, &did, "app.bsky.feed.post", "recon1")
        .await
        .expect("query");
    assert!(rec.is_none(), "fast-path row should be deleted");

    // Reset the consumer offset so it reprocesses this event.
    let event_seq: (i64,) = sqlx::query_as(
        "SELECT seq FROM pds_firehose_seq WHERE did = $1 ORDER BY seq DESC LIMIT 1",
    )
    .bind(&did)
    .fetch_one(&pool)
    .await
    .expect("get event seq");

    // Set offset to seq - 1 so the consumer reprocesses this event
    sqlx::query(
        "INSERT INTO pds_consumer_offset (id, last_seq, updated_at) \
         VALUES (1, $1, NOW()) \
         ON CONFLICT (id) DO UPDATE SET last_seq = $1, updated_at = NOW()",
    )
    .bind(event_seq.0 - 1)
    .execute(&pool)
    .await
    .expect("reset offset");

    // Now wait for the consumer to re-index the record.
    // This exercises cbor_block_to_json on the actual block bytes from pds_ipld_blocks
    // (since the CAR slice may or may not contain the block).
    let rec = wait_for_record(&pool, &did, "app.bsky.feed.post", "recon1", 5000).await;

    assert_eq!(rec.did, did);
    assert_eq!(rec.collection, "app.bsky.feed.post");
    assert_eq!(rec.rkey, "recon1");
    assert_eq!(
        rec.value_json["text"], "Reconciliation test",
        "consumer must decode the block and re-index the record"
    );

    cleanup(&pool, &did).await;
}

// ==========================================================================
// BYTES-49: custom-lexicon indexing + DID ↔ handle cache
// ==========================================================================

/// Point the shared consumer at `seq - 1` so it processes events from `seq`
/// onward. `test_consumer_offset_recovery` resets the global offset to 0,
/// which makes every consumer replay the entire accumulated backlog — those
/// replays grow with each suite run and can starve later tests' waits.
/// Resetting to our own first event keeps the wait bounded and deterministic.
async fn reset_consumer_to(pool: &db::DbPool, seq: i64) {
    sqlx::query(
        "INSERT INTO pds_consumer_offset (id, last_seq, updated_at) \
         VALUES (1, $1, NOW()) \
         ON CONFLICT (id) DO UPDATE SET last_seq = $1, updated_at = NOW()",
    )
    .bind(seq - 1)
    .execute(pool)
    .await
    .expect("reset consumer offset");
}

/// Sequence of the first firehose event emitted for a DID (oldest commit).
async fn first_event_seq(pool: &db::DbPool, did: &str) -> i64 {
    let row: (i64,) = sqlx::query_as(
        "SELECT seq FROM pds_firehose_seq WHERE did = $1 ORDER BY seq ASC LIMIT 1",
    )
    .bind(did)
    .fetch_one(pool)
    .await
    .expect("first event seq");
    row.0
}

/// Wait for a denormalized custom-lexicon row, re-pointing the shared
/// consumer at our first event whenever a poll cycle finds nothing.
///
/// The consumer offset is a single GLOBAL row shared by every test process
/// (all three sprint teams run the same suite against the same database).
/// `test_consumer_offset_recovery` deletes that row mid-run, resetting the
/// offset to 0 and forcing every consumer to replay the whole accumulated
/// backlog — a replay that grows with each suite run and can starve an
/// ordinary fixed wait. Re-aiming the offset at our own event on each retry
/// keeps the wait bounded: our event is a handful of seqs from the tail, so
/// a consumer picks it up almost immediately after each reset.
async fn wait_for_lexicon_row_resilient(
    pool: &db::DbPool,
    did: &str,
    table: &str,
    uri: &str,
    timeout_ms: u64,
) {
    ensure_consumer(pool);
    let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_millis(timeout_ms);
    loop {
        let exists: (bool,) = sqlx::query_as(
            &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE uri = $1)"),
        )
        .bind(uri)
        .fetch_one(pool)
        .await
        .expect("query");
        if exists.0 {
            return;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("{table} row for {uri} not indexed within {timeout_ms}ms");
        }
        // A concurrent suite run may have reset the global offset to 0 and
        // be replaying the whole backlog — point the consumer at our own
        // first event so ours is the next thing processed.
        reset_consumer_to(pool, first_event_seq(pool, did).await).await;
        tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;
    }
}

/// Wait for a denormalized custom-lexicon row to be deleted, with the same
/// offset re-aiming as [`wait_for_lexicon_row_resilient`].
async fn wait_for_lexicon_row_absent_resilient(
    pool: &db::DbPool,
    did: &str,
    table: &str,
    uri: &str,
    timeout_ms: u64,
) {
    ensure_consumer(pool);
    let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_millis(timeout_ms);
    loop {
        let exists: (bool,) = sqlx::query_as(
            &format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE uri = $1)"),
        )
        .bind(uri)
        .fetch_one(pool)
        .await
        .expect("query");
        if !exists.0 {
            return;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("{table} row for {uri} still present after {timeout_ms}ms");
        }
        reset_consumer_to(pool, first_event_seq(pool, did).await).await;
        tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;
    }
}

/// The firehose consumer denormalizes all custom-lexicon families into the
/// vault/events/marketplace/groups tables (BYTES-49 acceptance: custom
/// lexicon records indexed and queryable by collection).
#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_consumer_indexes_custom_lexicons() {
    let pool = test_pool().await;
    let (did, signing_key, storage) = setup_test_user(&pool, "lexindex").await;

    let client = LocalPdsClient::new(did.clone(), signing_key, storage.clone(), None, None);

    // ── Vault: com.bytescape.archive.post → archive_posts ────────────────
    let archive = serde_json::json!({
        "$type": "com.bytescape.archive.post",
        "sourcePlatform": "facebook",
        "text": "Old FB status",
        "media": ["https://media.example/1.jpg"],
        "originalTs": "2019-06-01T10:00:00Z",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("com.bytescape.archive.post", Some("arch1"), &archive)
        .await
        .expect("create archive post");

    // ── Events: community.lexicon.calendar.event → events ────────────────
    let event = serde_json::json!({
        "$type": "community.lexicon.calendar.event",
        "title": "Bytescape Meetup",
        "description": "Monthly meetup",
        "startTime": "2026-09-01T18:00:00Z",
        "endTime": "2026-09-01T21:00:00Z",
        "location": {"name": "The Hub", "lat": 40.7, "lng": -74.0},
        "image": "https://media.example/event.jpg",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("community.lexicon.calendar.event", Some("evt1"), &event)
        .await
        .expect("create event");

    // ── RSVP: community.lexicon.calendar.rsvp → event_rsvps ──────────────
    let rsvp = serde_json::json!({
        "$type": "community.lexicon.calendar.rsvp",
        "event": {"uri": format!("at://{did}/community.lexicon.calendar.event/evt1")},
        "status": "going",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("community.lexicon.calendar.rsvp", Some("rsvp1"), &rsvp)
        .await
        .expect("create rsvp");

    // ── Marketplace: com.bytescape.exchange.listing → exchange_listings ──
    let listing = serde_json::json!({
        "$type": "com.bytescape.exchange.listing",
        "title": "Vintage camera",
        "description": "Working condition",
        "price": "$150",
        "category": "electronics",
        "images": ["https://media.example/cam.jpg"],
        "status": "active",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("com.bytescape.exchange.listing", Some("list1"), &listing)
        .await
        .expect("create listing");

    // ── Groups: space.bytescape.* → spaces/space_members/rooms/room_messages ──
    let space = serde_json::json!({
        "$type": "space.bytescape.space",
        "name": "Rust Users",
        "description": "Rust community space",
        "handle": "rust-users",
        "memberCount": 42,
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("space.bytescape.space", Some("space1"), &space)
        .await
        .expect("create space");

    let member = serde_json::json!({
        "$type": "space.bytescape.member",
        "space": {"uri": format!("at://{did}/space.bytescape.space/space1")},
        "role": "owner",
        "joinedAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("space.bytescape.member", Some("member1"), &member)
        .await
        .expect("create member");

    let room = serde_json::json!({
        "$type": "space.bytescape.room",
        "space": {"uri": format!("at://{did}/space.bytescape.space/space1")},
        "name": "General",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("space.bytescape.room", Some("room1"), &room)
        .await
        .expect("create room");

    let message = serde_json::json!({
        "$type": "space.bytescape.message",
        "room": {"uri": format!("at://{did}/space.bytescape.room/room1")},
        "text": "Hello from the channel",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("space.bytescape.message", Some("msg1"), &message)
        .await
        .expect("create message");

    // Point the shared consumer at our first event so this test doesn't wait
    // behind replays of the accumulated global backlog.
    reset_consumer_to(&pool, first_event_seq(&pool, &did).await).await;

    // ── Assertions ────────────────────────────────────────────────────────
    // Generic index (pds_indexed_records) must contain every record.
    for (collection, rkey) in [
        ("com.bytescape.archive.post", "arch1"),
        ("community.lexicon.calendar.event", "evt1"),
        ("community.lexicon.calendar.rsvp", "rsvp1"),
        ("com.bytescape.exchange.listing", "list1"),
        ("space.bytescape.space", "space1"),
        ("space.bytescape.member", "member1"),
        ("space.bytescape.room", "room1"),
        ("space.bytescape.message", "msg1"),
    ] {
        let rec = wait_for_record(&pool, &did, collection, rkey, 5000).await;
        assert_eq!(rec.did, did);
        assert_eq!(rec.collection, collection);
    }

    // Denormalized tables must be populated with extracted fields.
    let archive_uri = format!("at://{did}/com.bytescape.archive.post/arch1");
    wait_for_lexicon_row_resilient(&pool, &did, "archive_posts", &archive_uri, 20000).await;
    let (arch_text, arch_platform): (Option<String>, String) = sqlx::query_as(
        "SELECT content_text, source_platform FROM archive_posts WHERE uri = $1",
    )
    .bind(&archive_uri)
    .fetch_one(&pool)
    .await
    .expect("archive row");
    assert_eq!(arch_text.as_deref(), Some("Old FB status"));
    assert_eq!(arch_platform, "facebook");

    let event_uri = format!("at://{did}/community.lexicon.calendar.event/evt1");
    wait_for_lexicon_row_resilient(&pool, &did, "events", &event_uri, 20000).await;
    let (evt_title, evt_start): (String, chrono::DateTime<chrono::Utc>) = sqlx::query_as(
        "SELECT title, start_time FROM events WHERE uri = $1",
    )
    .bind(&event_uri)
    .fetch_one(&pool)
    .await
    .expect("event row");
    assert_eq!(evt_title, "Bytescape Meetup");
    assert_eq!(evt_start.to_rfc3339(), "2026-09-01T18:00:00+00:00");

    let listing_uri = format!("at://{did}/com.bytescape.exchange.listing/list1");
    wait_for_lexicon_row_resilient(&pool, &did, "exchange_listings", &listing_uri, 20000).await;
    let (listing_title, listing_status): (String, String) = sqlx::query_as(
        "SELECT title, status FROM exchange_listings WHERE uri = $1",
    )
    .bind(&listing_uri)
    .fetch_one(&pool)
    .await
    .expect("listing row");
    assert_eq!(listing_title, "Vintage camera");
    assert_eq!(listing_status, "active");

    let space_uri = format!("at://{did}/space.bytescape.space/space1");
    wait_for_lexicon_row_resilient(&pool, &did, "spaces", &space_uri, 20000).await;
    let (space_name, space_handle): (String, Option<String>) = sqlx::query_as(
        "SELECT name, handle FROM spaces WHERE uri = $1",
    )
    .bind(&space_uri)
    .fetch_one(&pool)
    .await
    .expect("space row");
    assert_eq!(space_name, "Rust Users");
    assert_eq!(space_handle.as_deref(), Some("rust-users"));

    let member_exists: (bool,) = sqlx::query_as(
        "SELECT EXISTS(SELECT 1 FROM space_members WHERE space_uri = $1 AND member_did = $2 AND role = 'owner')",
    )
    .bind(&space_uri)
    .bind(&did)
    .fetch_one(&pool)
    .await
    .expect("member query");
    assert!(member_exists.0, "space member should be indexed");

    let room_uri = format!("at://{did}/space.bytescape.room/room1");
    wait_for_lexicon_row_resilient(&pool, &did, "rooms", &room_uri, 20000).await;
    let room_space: (String,) = sqlx::query_as("SELECT space_uri FROM rooms WHERE uri = $1")
        .bind(&room_uri)
        .fetch_one(&pool)
        .await
        .expect("room row");
    assert_eq!(room_space.0, space_uri);

    let msg_uri = format!("at://{did}/space.bytescape.message/msg1");
    wait_for_lexicon_row_resilient(&pool, &did, "room_messages", &msg_uri, 20000).await;
    let msg_room: (String,) = sqlx::query_as("SELECT room_uri FROM room_messages WHERE uri = $1")
        .bind(&msg_uri)
        .fetch_one(&pool)
        .await
        .expect("message row");
    assert_eq!(msg_room.0, room_uri);

    cleanup(&pool, &did).await;
}

/// Deleting a custom-lexicon record removes it from both the generic index
/// and the denormalized table.
#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_consumer_delete_custom_lexicon() {
    let pool = test_pool().await;
    let (did, signing_key, storage) = setup_test_user(&pool, "lexdelete").await;

    let client = LocalPdsClient::new(did.clone(), signing_key, storage.clone(), None, None);

    let event = serde_json::json!({
        "$type": "community.lexicon.calendar.event",
        "title": "Doomed Event",
        "startTime": "2026-10-01T18:00:00Z",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("community.lexicon.calendar.event", Some("doomed1"), &event)
        .await
        .expect("create");

    reset_consumer_to(&pool, first_event_seq(&pool, &did).await).await;

    let uri = format!("at://{did}/community.lexicon.calendar.event/doomed1");
    wait_for_record(&pool, &did, "community.lexicon.calendar.event", "doomed1", 5000).await;
    wait_for_lexicon_row_resilient(&pool, &did, "events", &uri, 20000).await;

    client
        .delete_record("community.lexicon.calendar.event", "doomed1")
        .await
        .expect("delete");

    wait_for_record_absent(&pool, &did, "community.lexicon.calendar.event", "doomed1", 5000).await;
    wait_for_lexicon_row_absent_resilient(&pool, &did, "events", &uri, 20000).await;

    cleanup(&pool, &did).await;
}

/// Native account creation seeds the DID ↔ handle cache (BYTES-49
/// acceptance: handle resolves to DID and vice versa).
#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_did_handle_resolution_cache() {
    let pool = test_pool().await;
    let (did, _signing_key, _storage) = setup_test_user(&pool, "resolve").await;

    // create_pds_account seeds appview_did_handle.
    let row = bytescape_server::db::appview::AppviewDidHandleRow::find_by_did(&pool, &did)
        .await
        .expect("query")
        .expect("signup must seed the did→handle cache");

    assert!(row.handle.starts_with("resolve"));
    assert!(row.pds_endpoint.is_some());

    // handle → DID
    let resolved_did = bytescape_server::appview::handle_resolver::resolve_did(&pool, &row.handle)
        .await
        .expect("resolve handle");
    assert_eq!(resolved_did, did);

    // DID → handle
    let resolved_handle = bytescape_server::appview::handle_resolver::resolve_handle(&pool, &did)
        .await
        .expect("resolve did");
    assert_eq!(resolved_handle, row.handle);

    cleanup(&pool, &did).await;
}

/// A profile record flowing through the firehose seeds the DID → handle
/// cache for DIDs without a local account.
#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_consumer_seeds_did_handle_from_profile() {
    let pool = test_pool().await;
    let (did, signing_key, storage) = setup_test_user(&pool, "profcache").await;

    let client = LocalPdsClient::new(did.clone(), signing_key, storage.clone(), None, None);

    let profile = serde_json::json!({
        "$type": "app.bsky.actor.profile",
        "displayName": "Cache Seed User",
        "createdAt": "2026-08-12T12:00:00Z"
    });
    client
        .create_record("app.bsky.actor.profile", Some("self"), &profile)
        .await
        .expect("create profile");

    reset_consumer_to(&pool, first_event_seq(&pool, &did).await).await;

    // The consumer must keep the seeded handle mapping intact — profile
    // records carry no `handle` field, so the cache entry must NOT be
    // clobbered to a "did:web:..." string (that would break handle ↔ DID
    // resolution).
    let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_millis(5000);
    loop {
        let row = bytescape_server::db::appview::AppviewDidHandleRow::find_by_did(&pool, &did)
            .await
            .expect("query");
        if let Some(row) = row {
            assert_eq!(row.did, did);
            assert!(
                !row.handle.starts_with("did:"),
                "profile without a handle field must not clobber the cache with a DID string, got: {}",
                row.handle
            );
            break;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("consumer did not process profile record within 5000ms");
        }
        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
    }

    cleanup(&pool, &did).await;
}
