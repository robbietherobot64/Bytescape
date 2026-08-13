//! Integration test for the Facebook archive import pipeline (FR-1 / BYTES-50).
//!
//! Requires a running Postgres instance on localhost:5432
//! (database: bytescape). Run with:
//!   `cargo test --test import_pipeline -- --ignored`
//!
//! Covers: server-side ZIP parsing, PDS record writes, media blobs,
//! content-hash dedupe, and import-session tracking.

use std::sync::Arc;

use bytescape_server::api::import::{import_archive, ImportProgressHub};
use bytescape_server::db::archive::{ArchivePostRow, ImportSessionRow};
use bytescape_server::db::pds::PdsIpldBlockRow;
use bytescape_server::db::users::UserRow;
use bytescape_server::db::DbPool;
use bytescape_server::pds::account;

async fn test_pool() -> DbPool {
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://bytescape:bytescape@localhost:5432/bytescape".to_string());
    bytescape_server::db::connect(&database_url)
        .await
        .expect("failed to connect to test database")
}

async fn cleanup(pool: &DbPool, did: &str) {
    sqlx::query("DELETE FROM archive_posts WHERE author_did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM import_sessions WHERE user_did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM pds_ipld_blocks WHERE did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM pds_indexed_records WHERE did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM pds_firehose_seq WHERE did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM pds_repo_roots WHERE did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM pds_accounts WHERE did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM users WHERE did = $1").bind(did).execute(pool).await.ok();
}

/// Build a minimal Facebook GDPR archive ZIP in memory: one post with a media
/// attachment, one text-only post.
fn build_fb_zip() -> Vec<u8> {
    let json = r#"{
        "data": [
            {
                "timestamp": 1548950400,
                "data": [{"post": "Hello world"}],
                "attachments": [
                    {"data": [{"media": {"uri": "posts/media/a.jpg", "creation_timestamp": 1548950000}}]}
                ]
            },
            {
                "timestamp": 1549036800,
                "data": [{"post": "Second post, no media"}]
            }
        ]
    }"#;

    let mut buf = Vec::new();
    {
        use std::io::Write;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default();
        writer.start_file("posts/your_posts_1.json", opts).unwrap();
        writer.write_all(json.as_bytes()).unwrap();
        writer.start_file("posts/media/a.jpg", opts).unwrap();
        // Minimal JPEG magic bytes.
        writer.write_all(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10]).unwrap();
        writer.finish().unwrap();
    }
    buf
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_facebook_import_end_to_end_and_dedupe() {
    let pool = test_pool().await;
    let handle = format!("fbimp{}p{}", chrono::Utc::now().timestamp_millis() % 1_000_000, std::process::id());
    let domain = "test.bytescape.local";
    let did = format!("did:web:{handle}.{domain}");
    cleanup(&pool, &did).await;

    let user = UserRow::create(&pool, &handle, None, None, "bytescape").await.expect("create user");
    let pds = account::create_pds_account(&pool, user.id, &handle, domain).await.expect("create pds");
    assert_eq!(pds.did, did);

    let zip_path = std::env::temp_dir().join(format!("fb-import-{}.zip", uuid::Uuid::new_v4()));
    std::fs::write(&zip_path, build_fb_zip()).expect("write zip");

    let hub = Arc::new(ImportProgressHub::new());
    let session = ImportSessionRow::create(&pool, &did, "facebook").await.expect("create session");

    let summary = import_archive(&pool, &hub, session.id, "facebook", &zip_path).await.expect("import");
    assert_eq!(summary.total, 2);
    assert_eq!(summary.imported, 2);
    assert_eq!(summary.skipped, 0);
    assert_eq!(summary.media, 1);
    assert_eq!(summary.error_count, 0);

    // Posts appear in the vault index (archive_posts).
    let posts = ArchivePostRow::list_by_author(&pool, &did, 10, None).await.expect("list posts");
    assert_eq!(posts.len(), 2);
    assert!(posts.iter().all(|p| p.content_hash.is_some()));
    assert!(posts.iter().all(|p| p.original_ts.is_some()));

    // Media blob is stored content-addressed.
    let with_media = posts
        .iter()
        .find(|p| p.media_urls.as_deref().map_or(false, |m| !m.is_empty()))
        .expect("media post");
    let cid = with_media.media_urls.as_ref().unwrap()[0].clone();
    assert!(PdsIpldBlockRow::exists(&pool, &cid).await.expect("blob exists"));

    // PDS records were written (fast-path index populated).
    let indexed: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM pds_indexed_records WHERE did = $1 AND collection = 'com.bytescape.archive.post'",
    )
    .bind(&did)
    .fetch_one(&pool)
    .await
    .expect("count indexed");
    assert_eq!(indexed.0, 2);

    // Session stats persisted.
    let session_row = ImportSessionRow::find(&pool, session.id).await.expect("find session").expect("session");
    assert_eq!(session_row.imported_posts, 2);
    assert_eq!(session_row.total_posts, 2);
    assert_eq!(session_row.media_count, 1);

    // Re-importing the same archive skips all duplicates.
    let session2 = ImportSessionRow::create(&pool, &did, "facebook").await.expect("create session 2");
    let summary2 = import_archive(&pool, &hub, session2.id, "facebook", &zip_path).await.expect("reimport");
    assert_eq!(summary2.imported, 0);
    assert_eq!(summary2.skipped, 2);

    let _ = std::fs::remove_file(&zip_path);
    cleanup(&pool, &did).await;
}
