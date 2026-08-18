//! Integration test for the archive import pipeline (FR-1 / BYTES-50,
//! FR-2 / FR-3 / BYTES-51).
//!
//! Requires a running Postgres instance on localhost:5432
//! (database: bytescape). Run with:
//!   `cargo test --test import_pipeline -- --ignored`
//!
//! Covers: server-side ZIP parsing (Facebook, Instagram, Threads — both
//! Threads format cases), PDS record writes, media blobs, content-hash
//! dedupe, contact extraction, and import-session tracking.

use std::sync::Arc;

use bytescape_server::api::import::{import_archive, ImportProgressHub};
use bytescape_server::db::archive::{ArchiveContactRow, ArchivePostRow, ImportSessionRow};
use bytescape_server::db::pds::PdsIpldBlockRow;
use bytescape_server::db::users::UserRow;
use bytescape_server::db::DbPool;
use bytescape_server::pds::account;
use uuid::Uuid;

async fn test_pool() -> DbPool {
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://bytescape:bytescape@localhost:5432/bytescape".to_string());
    bytescape_server::db::connect(&database_url)
        .await
        .expect("failed to connect to test database")
}

async fn cleanup(pool: &DbPool, did: &str) {
    sqlx::query("DELETE FROM archive_posts WHERE author_did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM archive_contacts WHERE author_did = $1").bind(did).execute(pool).await.ok();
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

/// Build a minimal Instagram GDPR archive ZIP: one photo post with a caption,
/// one video post, plus followers/following contact files.
fn build_ig_zip() -> Vec<u8> {
    let posts = r#"[
        {
            "media": [
                {"uri": "posts/202001/1234_5678_n.jpg", "creation_timestamp": 1578000000}
            ],
            "title": "Sunset over the bay",
            "taken_at": 1578000000
        },
        {
            "media": [
                {"uri": "videos/202001/1234_5678_n.mp4", "creation_timestamp": 1578086400}
            ],
            "title": "Check this out"
        }
    ]"#;
    let followers = r#"{
        "relationships_followers": [
            {"string_list_data": [{"value": "alice", "timestamp": 1578000000}]},
            {"string_list_data": [{"value": "bob"}]}
        ]
    }"#;
    let following = r#"{
        "relationships_following": [
            {"string_list_data": [{"value": "carol", "timestamp": 1578000000}]}
        ]
    }"#;

    let mut buf = Vec::new();
    {
        use std::io::Write;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default();
        writer.start_file("content/posts_1.json", opts).unwrap();
        writer.write_all(posts.as_bytes()).unwrap();
        writer.start_file("followers_1.json", opts).unwrap();
        writer.write_all(followers.as_bytes()).unwrap();
        writer.start_file("following.json", opts).unwrap();
        writer.write_all(following.as_bytes()).unwrap();
        writer.start_file("posts/202001/1234_5678_n.jpg", opts).unwrap();
        writer.write_all(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10]).unwrap();
        writer.start_file("videos/202001/1234_5678_n.mp4", opts).unwrap();
        // Minimal MP4 magic bytes (ftyp box).
        writer.write_all(&[0x00, 0x00, 0x00, 0x18, b'f', b't', b'y', b'p', b'i', b's', b'o', b'm']).unwrap();
        writer.finish().unwrap();
    }
    buf
}

/// Build a minimal Threads GDPR archive ZIP using the Facebook-style
/// `your_threads_*.json` layout (format case 1).
fn build_threads_fb_style_zip() -> Vec<u8> {
    let json = r#"{
        "data": [
            {
                "timestamp": 1700000000,
                "data": [{"post": "Threads post"}],
                "attachments": [
                    {"data": [{"media": {"uri": "your_threads/media/a.jpg"}}]}
                ]
            }
        ]
    }"#;

    let mut buf = Vec::new();
    {
        use std::io::Write;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default();
        writer.start_file("your_threads_1.json", opts).unwrap();
        writer.write_all(json.as_bytes()).unwrap();
        writer.start_file("your_threads/media/a.jpg", opts).unwrap();
        writer.write_all(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10]).unwrap();
        writer.finish().unwrap();
    }
    buf
}

/// Build a minimal Threads GDPR archive ZIP using the Instagram-style
/// `content/posts_*.json` layout (format case 2).
fn build_threads_ig_style_zip() -> Vec<u8> {
    let posts = r#"[
        {
            "media": [
                {"uri": "posts/202401/1234_5678_n.jpg", "creation_timestamp": 1700000000}
            ],
            "title": "Threads photo",
            "taken_at": 1700000000
        }
    ]"#;

    let mut buf = Vec::new();
    {
        use std::io::Write;
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default();
        writer.start_file("content/posts_1.json", opts).unwrap();
        writer.write_all(posts.as_bytes()).unwrap();
        writer.start_file("posts/202401/1234_5678_n.jpg", opts).unwrap();
        writer.write_all(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10]).unwrap();
        writer.finish().unwrap();
    }
    buf
}

/// Create a fresh native user + PDS account for an import test.
/// Returns (user_id, did).
async fn create_user(pool: &DbPool, tag: &str) -> (Uuid, String) {
    let handle = format!("{tag}{}p{}", chrono::Utc::now().timestamp_millis() % 1_000_000, std::process::id());
    let domain = "test.bytescape.local";
    let did = format!("did:web:{handle}.{domain}");
    cleanup(pool, &did).await;

    let user = UserRow::create(pool, &handle, None, None, "bytescape").await.expect("create user");
    let pds = account::create_pds_account(pool, user.id, &handle, domain).await.expect("create pds");
    assert_eq!(pds.did, did);
    (user.id, did)
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_facebook_import_end_to_end_and_dedupe() {
    let pool = test_pool().await;
    let (user_id, did) = create_user(&pool, "fbimp").await;

    let zip_path = std::env::temp_dir().join(format!("fb-import-{}.zip", uuid::Uuid::new_v4()));
    std::fs::write(&zip_path, build_fb_zip()).expect("write zip");

    let hub = Arc::new(ImportProgressHub::new());
    let session = ImportSessionRow::create(&pool, user_id, &did, "facebook").await.expect("create session");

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
    let session2 = ImportSessionRow::create(&pool, user_id, &did, "facebook").await.expect("create session 2");
    let summary2 = import_archive(&pool, &hub, session2.id, "facebook", &zip_path).await.expect("reimport");
    assert_eq!(summary2.imported, 0);
    assert_eq!(summary2.skipped, 2);

    let _ = std::fs::remove_file(&zip_path);
    cleanup(&pool, &did).await;
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_instagram_import_end_to_end_with_contacts() {
    let pool = test_pool().await;
    let (user_id, did) = create_user(&pool, "igimp").await;

    let zip_path = std::env::temp_dir().join(format!("ig-import-{}.zip", uuid::Uuid::new_v4()));
    std::fs::write(&zip_path, build_ig_zip()).expect("write zip");

    let hub = Arc::new(ImportProgressHub::new());
    let session = ImportSessionRow::create(&pool, user_id, &did, "instagram").await.expect("create session");

    let summary = import_archive(&pool, &hub, session.id, "instagram", &zip_path).await.expect("import");
    assert_eq!(summary.total, 2);
    assert_eq!(summary.imported, 2);
    assert_eq!(summary.skipped, 0);
    assert_eq!(summary.media, 2);
    assert_eq!(summary.contacts, 3);
    assert_eq!(summary.error_count, 0);

    // Posts indexed with the instagram platform tag.
    let posts = ArchivePostRow::list_by_author(&pool, &did, 10, None).await.expect("list posts");
    assert_eq!(posts.len(), 2);
    assert!(posts.iter().all(|p| p.source_platform == "instagram"));

    // Both media blobs stored (image + video).
    for post in &posts {
        if let Some(media) = &post.media_urls {
            for cid in media {
                assert!(PdsIpldBlockRow::exists(&pool, cid).await.expect("blob exists"));
            }
        }
    }

    // Contacts persisted for social graph reconstruction (FR-4).
    let contacts: Vec<ArchiveContactRow> = sqlx::query_as(
        "SELECT * FROM archive_contacts WHERE author_did = $1 ORDER BY username",
    )
    .bind(&did)
    .fetch_all(&pool)
    .await
    .expect("list contacts");
    assert_eq!(contacts.len(), 3);
    let usernames: Vec<&str> = contacts.iter().map(|c| c.username.as_str()).collect();
    assert!(usernames.contains(&"alice"));
    assert!(usernames.contains(&"bob"));
    assert!(usernames.contains(&"carol"));
    let alice = contacts.iter().find(|c| c.username == "alice").unwrap();
    assert_eq!(alice.relationship, "follower");
    let carol = contacts.iter().find(|c| c.username == "carol").unwrap();
    assert_eq!(carol.relationship, "following");

    // Session stats include the contact count.
    let session_row = ImportSessionRow::find(&pool, session.id).await.expect("find session").expect("session");
    assert_eq!(session_row.contacts_count, 3);

    // Re-import skips duplicate posts but keeps contacts (upsert).
    let session2 = ImportSessionRow::create(&pool, user_id, &did, "instagram").await.expect("create session 2");
    let summary2 = import_archive(&pool, &hub, session2.id, "instagram", &zip_path).await.expect("reimport");
    assert_eq!(summary2.imported, 0);
    assert_eq!(summary2.skipped, 2);
    assert_eq!(summary2.contacts, 3);

    let _ = std::fs::remove_file(&zip_path);
    cleanup(&pool, &did).await;
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_threads_import_both_formats() {
    let pool = test_pool().await;

    // Format case 1: Facebook-style `your_threads_*.json` layout.
    let (user_id1, did1) = create_user(&pool, "thfb").await;
    let zip1 = std::env::temp_dir().join(format!("threads-fb-{}.zip", uuid::Uuid::new_v4()));
    std::fs::write(&zip1, build_threads_fb_style_zip()).expect("write zip");
    let hub = Arc::new(ImportProgressHub::new());
    let session1 = ImportSessionRow::create(&pool, user_id1, &did1, "threads").await.expect("create session");
    let summary1 = import_archive(&pool, &hub, session1.id, "threads", &zip1).await.expect("import fb-style");
    assert_eq!(summary1.total, 1);
    assert_eq!(summary1.imported, 1);
    assert_eq!(summary1.media, 1);
    assert_eq!(summary1.error_count, 0);
    let posts1 = ArchivePostRow::list_by_author(&pool, &did1, 10, None).await.expect("list posts");
    assert_eq!(posts1.len(), 1);
    assert_eq!(posts1[0].source_platform, "threads");
    assert_eq!(posts1[0].content_text.as_deref(), Some("Threads post"));
    let _ = std::fs::remove_file(&zip1);
    cleanup(&pool, &did1).await;

    // Format case 2: Instagram-style `content/posts_*.json` layout.
    let (user_id2, did2) = create_user(&pool, "thig").await;
    let zip2 = std::env::temp_dir().join(format!("threads-ig-{}.zip", uuid::Uuid::new_v4()));
    std::fs::write(&zip2, build_threads_ig_style_zip()).expect("write zip");
    let session2 = ImportSessionRow::create(&pool, user_id2, &did2, "threads").await.expect("create session");
    let summary2 = import_archive(&pool, &hub, session2.id, "threads", &zip2).await.expect("import ig-style");
    assert_eq!(summary2.total, 1);
    assert_eq!(summary2.imported, 1);
    assert_eq!(summary2.media, 1);
    assert_eq!(summary2.error_count, 0);
    let posts2 = ArchivePostRow::list_by_author(&pool, &did2, 10, None).await.expect("list posts");
    assert_eq!(posts2.len(), 1);
    assert_eq!(posts2[0].source_platform, "threads");
    assert_eq!(posts2[0].content_text.as_deref(), Some("Threads photo"));
    let _ = std::fs::remove_file(&zip2);
    cleanup(&pool, &did2).await;
}
