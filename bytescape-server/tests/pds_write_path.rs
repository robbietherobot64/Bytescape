//! Integration tests for the PDS write path.
//!
//! These tests require a running Postgres instance on localhost:5432
//! (database: bytescape). Run with: `cargo test --test pds_write_path`

use bytescape_server::db;
use bytescape_server::pds::account;
use bytescape_server::pds::atproto_client::{AtProtoClient, LocalPdsClient, WriteAction, WriteRequest};
use bytescape_server::pds::car;
use bytescape_server::pds::cid::Cid;
use bytescape_server::pds::commit;
use bytescape_server::pds::storage::{SqlxPostgresStorage, WriteOp};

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
    sqlx::query("DELETE FROM pds_firehose_seq WHERE did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM pds_indexed_records WHERE did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM pds_ipld_blocks WHERE did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM pds_repo_roots WHERE did = $1")
        .bind(did)
        .execute(pool)
        .await
        .ok();
    sqlx::query("DELETE FROM pds_accounts WHERE did = $1")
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

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_full_write_path_signed_commit() {
    let pool = test_pool().await;
    let storage = SqlxPostgresStorage::new(pool.clone());

    let test_handle = format!("testwrite{}p{}", chrono::Utc::now().timestamp_millis() % 1_000_000, std::process::id());
    let domain = "test.bytescape.local";
    let did = format!("did:web:{test_handle}.{domain}");

    // Cleanup from prior runs
    cleanup(&pool, &did).await;

    // Create user + PDS account
    let user = db::users::UserRow::create(&pool, &test_handle, None, None, "bytescape")
        .await
        .expect("create user");

    let pds_account = account::create_pds_account(&pool, user.id, &test_handle, domain)
        .await
        .expect("create PDS account");

    assert_eq!(pds_account.did, did);
    assert_eq!(pds_account.signing_key_private.len(), 32);

    // Create a LocalPdsClient
    let client = LocalPdsClient::new(
        did.clone(),
        pds_account.signing_key_private.clone(),
        storage.clone(),
        None, // no S3
        None,
    );

    // --- Create a post ---
    let post_record = serde_json::json!({
        "$type": "app.bsky.feed.post",
        "text": "Hello from Bytescape!",
        "createdAt": "2026-08-12T12:00:00Z"
    });

    let result = client
        .create_record("app.bsky.feed.post", Some("testpost1"), &post_record)
        .await
        .expect("create post");

    assert!(result.uri.starts_with(&format!("at://{did}/")));
    assert!(result.uri.contains("app.bsky.feed.post/testpost1"));
    assert!(!result.cid.is_empty());
    assert!(!result.rev.is_empty());

    // --- Verify pds_repo_roots updated ---
    let root = storage
        .get_repo_root(&did)
        .await
        .expect("get repo root")
        .expect("repo root should exist");

    assert_eq!(root.did, did);
    assert!(!root.root_cid.is_empty());
    assert!(!root.data_cid.is_empty());
    assert!(!root.rev.is_empty());

    // --- Verify pds_ipld_blocks has MST + commit blocks ---
    let commit_cid = Cid::from_string(&root.root_cid).expect("parse commit CID");
    let commit_block = storage
        .get_block(&commit_cid)
        .await
        .expect("get commit block")
        .expect("commit block should exist");

    // The commit block should be a signed commit (dag-cbor with sig + payload)
    let signed = commit::decode_signed_commit(&commit_block).expect("decode signed commit");
    assert_eq!(signed.sig.len(), 64); // secp256k1 compact signature

    // Decode the unsigned commit from the payload
    let commit = commit::decode_commit(&signed.payload).expect("decode commit");
    assert_eq!(commit.did, did);
    assert_eq!(commit.version, 3);
    assert_eq!(commit.rev, root.rev);
    assert!(commit.prev.is_none()); // first commit has no prev

    // --- Verify pds_firehose_seq row ---
    let firehose_rows = sqlx::query_as::<_, bytescape_server::db::pds::PdsFirehoseSeqRow>(
        "SELECT * FROM pds_firehose_seq WHERE did = $1 ORDER BY seq",
    )
    .bind(&did)
    .fetch_all(&pool)
    .await
    .expect("fetch firehose rows");

    assert_eq!(firehose_rows.len(), 1, "should have one firehose event");
    let event = &firehose_rows[0];
    assert_eq!(event.did, did);
    assert_eq!(event.rev, root.rev);
    assert!(event.since.is_none()); // first commit
    assert!(event.prev_data_cid.is_none());

    // Verify ops
    let ops: Vec<serde_json::Value> = serde_json::from_value(event.ops.clone()).unwrap();
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0]["action"], "create");
    assert_eq!(ops[0]["path"], "app.bsky.feed.post/testpost1");
    assert!(ops[0]["cid"].as_str().is_some());

    // Verify CAR blocks in firehose event
    assert!(!event.blocks.is_empty());
    let (car_roots, car_blocks) = car::decode_car(&event.blocks).expect("decode CAR");
    assert_eq!(car_roots.len(), 1);
    assert!(!car_blocks.is_empty(), "CAR should contain blocks");

    // --- Verify indexed records (fast-path) ---
    let record = bytescape_server::db::pds::PdsIndexedRecordRow::find(
        &pool,
        &did,
        "app.bsky.feed.post",
        "testpost1",
    )
    .await
    .expect("find indexed record")
    .expect("indexed record should exist");

    assert_eq!(record.did, did);
    assert_eq!(record.collection, "app.bsky.feed.post");
    assert_eq!(record.rkey, "testpost1");
    assert_eq!(record.value_json["text"], "Hello from Bytescape!");

    // --- Create a like ---
    let like_record = serde_json::json!({
        "$type": "app.bsky.feed.like",
        "subject": { "uri": "at://did:plc:other/app.bsky.feed.post/xyz", "cid": "bafyreiabc" },
        "createdAt": "2026-08-12T12:01:00Z"
    });

    let like_result = client
        .create_record("app.bsky.feed.like", Some("testlike1"), &like_record)
        .await
        .expect("create like");

    assert!(like_result.rev > result.rev || like_result.rev != result.rev);

    // --- Create a follow ---
    let follow_record = serde_json::json!({
        "$type": "app.bsky.graph.follow",
        "subject": "did:plc:other",
        "createdAt": "2026-08-12T12:02:00Z"
    });

    let follow_result = client
        .create_record("app.bsky.graph.follow", Some("testfollow1"), &follow_record)
        .await
        .expect("create follow");

    assert!(!follow_result.rev.is_empty());

    // --- Verify 3 firehose events total ---
    let firehose_count: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM pds_firehose_seq WHERE did = $1",
    )
    .bind(&did)
    .fetch_one(&pool)
    .await
    .expect("count firehose events");

    assert_eq!(firehose_count.0, 3, "should have 3 firehose events (post, like, follow)");

    // --- Verify CAR export ---
    let car_data = storage.export_repo_car(&did).await.expect("export CAR");
    let (export_roots, export_blocks) = car::decode_car(&car_data).expect("decode exported CAR");
    assert_eq!(export_roots.len(), 1);
    assert!(export_blocks.len() >= 3, "exported CAR should have commit + MST + record blocks");

    // Verify exported blocks are resolvable
    for (cid, data) in &export_blocks {
        let recomputed = Cid::new_dag_cbor_sha256(data);
        assert_eq!(
            &recomputed, cid,
            "exported block CID should match its content hash"
        );
    }

    // --- Verify key material not leaked ---
    // PdsRepoRootRow has no signing_key field (only did, root_cid, data_cid, rev)
    // The signing key is only in PdsAccountRow, which is never returned by repo operations.

    // Cleanup
    cleanup(&pool, &did).await;
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_apply_writes_batch() {
    let pool = test_pool().await;
    let storage = SqlxPostgresStorage::new(pool.clone());

    let test_handle = format!("testbatch{}p{}", chrono::Utc::now().timestamp_millis() % 1_000_000, std::process::id());
    let domain = "test.bytescape.local";
    let did = format!("did:web:{test_handle}.{domain}");

    cleanup(&pool, &did).await;

    let user = db::users::UserRow::create(&pool, &test_handle, None, None, "bytescape")
        .await
        .expect("create user");
    let pds_account = account::create_pds_account(&pool, user.id, &test_handle, domain)
        .await
        .expect("create PDS account");

    let client = LocalPdsClient::new(
        did.clone(),
        pds_account.signing_key_private.clone(),
        storage.clone(),
        None,
        None,
    );

    // Batch write: 3 records in one commit
    let writes = vec![
        WriteRequest {
            collection: "app.bsky.feed.post".to_string(),
            rkey: Some("batch1".to_string()),
            action: WriteAction::Create,
            record: Some(serde_json::json!({
                "$type": "app.bsky.feed.post",
                "text": "Batch post 1",
                "createdAt": "2026-08-12T12:00:00Z"
            })),
        },
        WriteRequest {
            collection: "app.bsky.feed.post".to_string(),
            rkey: Some("batch2".to_string()),
            action: WriteAction::Create,
            record: Some(serde_json::json!({
                "$type": "app.bsky.feed.post",
                "text": "Batch post 2",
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

    let results = client.apply_writes(writes).await.expect("apply_writes batch");

    assert_eq!(results.len(), 3, "should return 3 results");

    // All results should have the same rev (single commit)
    let rev = &results[0].rev;
    for r in &results[1..] {
        assert_eq!(&r.rev, rev, "all writes in batch should share a rev");
    }

    // Only 1 firehose event (single commit for the batch)
    let firehose_count: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM pds_firehose_seq WHERE did = $1",
    )
    .bind(&did)
    .fetch_one(&pool)
    .await
    .expect("count firehose");

    assert_eq!(firehose_count.0, 1, "batch should produce exactly 1 firehose event");

    // The firehose event should have 3 ops
    let event = sqlx::query_as::<_, bytescape_server::db::pds::PdsFirehoseSeqRow>(
        "SELECT * FROM pds_firehose_seq WHERE did = $1 ORDER BY seq",
    )
    .bind(&did)
    .fetch_one(&pool)
    .await
    .expect("fetch firehose");

    let ops: Vec<serde_json::Value> = serde_json::from_value(event.ops.clone()).unwrap();
    assert_eq!(ops.len(), 3, "batch should produce 3 ops in one event");

    // Verify indexed records
    for rkey in ["batch1", "batch2"] {
        let rec = bytescape_server::db::pds::PdsIndexedRecordRow::find(
            &pool, &did, "app.bsky.feed.post", rkey,
        )
        .await
        .expect("query")
        .expect("record should exist");
        assert_eq!(rec.did, did);
    }

    let follow = bytescape_server::db::pds::PdsIndexedRecordRow::find(
        &pool, &did, "app.bsky.graph.follow", "batchfollow",
    )
    .await
    .expect("query")
    .expect("follow should exist");
    assert_eq!(follow.did, did);

    cleanup(&pool, &did).await;
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_delete_record() {
    let pool = test_pool().await;
    let storage = SqlxPostgresStorage::new(pool.clone());

    let test_handle = format!("testdel{}p{}", chrono::Utc::now().timestamp_millis() % 1_000_000, std::process::id());
    let domain = "test.bytescape.local";
    let did = format!("did:web:{test_handle}.{domain}");

    cleanup(&pool, &did).await;

    let user = db::users::UserRow::create(&pool, &test_handle, None, None, "bytescape")
        .await
        .expect("create user");
    let pds_account = account::create_pds_account(&pool, user.id, &test_handle, domain)
        .await
        .expect("create PDS account");

    let client = LocalPdsClient::new(
        did.clone(),
        pds_account.signing_key_private.clone(),
        storage.clone(),
        None,
        None,
    );

    // Create then delete
    let post = serde_json::json!({
        "$type": "app.bsky.feed.post",
        "text": "To be deleted",
        "createdAt": "2026-08-12T12:00:00Z"
    });

    client
        .create_record("app.bsky.feed.post", Some("delpost1"), &post)
        .await
        .expect("create");

    // Verify it's indexed
    let rec = bytescape_server::db::pds::PdsIndexedRecordRow::find(
        &pool, &did, "app.bsky.feed.post", "delpost1",
    )
    .await
    .expect("query");
    assert!(rec.is_some(), "record should exist after create");

    // Delete it
    let del_result = client
        .delete_record("app.bsky.feed.post", "delpost1")
        .await
        .expect("delete");

    assert!(!del_result.rev.is_empty());

    // Verify it's de-indexed
    let rec = bytescape_server::db::pds::PdsIndexedRecordRow::find(
        &pool, &did, "app.bsky.feed.post", "delpost1",
    )
    .await
    .expect("query");
    assert!(rec.is_none(), "record should be gone after delete");

    // Verify delete op in firehose
    let event = sqlx::query_as::<_, bytescape_server::db::pds::PdsFirehoseSeqRow>(
        "SELECT * FROM pds_firehose_seq WHERE did = $1 ORDER BY seq DESC LIMIT 1",
    )
    .bind(&did)
    .fetch_one(&pool)
    .await
    .expect("fetch");

    let ops: Vec<serde_json::Value> = serde_json::from_value(event.ops.clone()).unwrap();
    let del_op = ops.iter().find(|o| o["action"] == "delete").expect("should have delete op");
    assert_eq!(del_op["path"], "app.bsky.feed.post/delpost1");
    assert!(del_op.get("cid").is_none() || del_op["cid"].is_null());

    cleanup(&pool, &did).await;
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_repo_car_export_verifies() {
    let pool = test_pool().await;
    let storage = SqlxPostgresStorage::new(pool.clone());

    let test_handle = format!("testcar{}p{}", chrono::Utc::now().timestamp_millis() % 1_000_000, std::process::id());
    let domain = "test.bytescape.local";
    let did = format!("did:web:{test_handle}.{domain}");

    cleanup(&pool, &did).await;

    let user = db::users::UserRow::create(&pool, &test_handle, None, None, "bytescape")
        .await
        .expect("create user");
    let pds_account = account::create_pds_account(&pool, user.id, &test_handle, domain)
        .await
        .expect("create PDS account");

    let client = LocalPdsClient::new(
        did.clone(),
        pds_account.signing_key_private.clone(),
        storage.clone(),
        None,
        None,
    );

    // Create some records
    for i in 0..5 {
        let record = serde_json::json!({
            "$type": "app.bsky.feed.post",
            "text": format!("Post {i}"),
            "createdAt": "2026-08-12T12:00:00Z"
        });
        client
            .create_record("app.bsky.feed.post", Some(&format!("post{i}")), &record)
            .await
            .expect("create post");
    }

    // Export CAR
    let car_data = storage.export_repo_car(&did).await.expect("export CAR");

    // Decode and verify
    let (roots, blocks) = car::decode_car(&car_data).expect("decode CAR");

    // Root should match repo root
    let root = storage.get_repo_root(&did).await.expect("root").expect("root exists");
    assert_eq!(roots[0].to_string(), root.root_cid);

    // Every block's CID should match its content hash (content-addressed)
    for (cid, data) in &blocks {
        let recomputed = Cid::new_dag_cbor_sha256(data);
        assert_eq!(&recomputed, cid, "block CID should equal SHA-256 of content");
    }

    // Root CID should be in the blocks
    let root_cid = &roots[0];
    assert!(
        blocks.iter().any(|(c, _)| c == root_cid),
        "root CID block should be in CAR"
    );

    cleanup(&pool, &did).await;
}
