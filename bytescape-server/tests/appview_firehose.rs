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
    ] {
        sqlx::query(&format!("DELETE FROM {table} WHERE did = $1"))
            .bind(did)
            .execute(pool)
            .await
            .ok();
    }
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
    let handle = format!("{prefix}{ts}");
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
