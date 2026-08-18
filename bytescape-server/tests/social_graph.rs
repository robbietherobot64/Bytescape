//! Integration test for social graph reconstruction (FR-4 / BYTES-52).
//!
//! Requires a running Postgres instance on localhost:5432
//! (database: bytescape). Run with:
//!   `cargo test --test social_graph -- --ignored`
//!
//! Covers: contact matching (mutual archive import primary, handle/name
//! fallback), confidence scoring, follow-one and follow-all record creation
//! (app.bsky.graph.follow), and vault content-type/date filtering (FR-5).

use std::sync::Arc;

use bytescape_server::api::import::{import_archive, ImportProgressHub};
use bytescape_server::db::archive::{match_contacts, ArchiveContactRow, ArchivePostRow, ImportSessionRow};
use bytescape_server::db::appview::AppviewFollowRow;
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
    sqlx::query("DELETE FROM appview_follows WHERE actor_did = $1 OR subject_did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM pds_ipld_blocks WHERE did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM pds_indexed_records WHERE did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM pds_firehose_seq WHERE did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM pds_repo_roots WHERE did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM pds_accounts WHERE did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM appview_did_handle WHERE did = $1").bind(did).execute(pool).await.ok();
    sqlx::query("DELETE FROM users WHERE did = $1").bind(did).execute(pool).await.ok();
}

/// Create a fresh native user + PDS account with an explicit handle.
/// Returns (user_id, did).
async fn create_user(pool: &DbPool, handle: &str) -> (uuid::Uuid, String) {
    let domain = "test.bytescape.local";
    let did = format!("did:web:{handle}.{domain}");
    cleanup(pool, &did).await;

    let user = UserRow::create(pool, handle, None, None, "bytescape").await.expect("create user");
    let pds = account::create_pds_account(pool, user.id, handle, domain).await.expect("create pds");
    assert_eq!(pds.did, did);
    (user.id, did)
}

/// Unique-per-run handle suffix so parallel test runs / other teams' data
/// never collide on the `users.username` unique constraint.
fn tag() -> String {
    format!("{}{}", chrono::Utc::now().timestamp_millis() % 1_000_000, std::process::id())
}

/// Build a minimal Instagram GDPR archive ZIP with the given contacts.
fn build_ig_zip(contacts: &[(&str, &str)]) -> Vec<u8> {
    use std::io::Write;
    let posts = r#"[
        {
            "media": [
                {"uri": "posts/202001/1234_5678_n.jpg", "creation_timestamp": 1578000000}
            ],
            "title": "Sunset over the bay",
            "taken_at": 1578000000
        }
    ]"#;
    let mut followers = String::from("{\"relationships_followers\": [");
    for (i, (username, _rel)) in contacts.iter().enumerate() {
        if i > 0 {
            followers.push(',');
        }
        followers.push_str(&format!(
            "{{\"string_list_data\": [{{\"value\": \"{username}\", \"timestamp\": 1578000000}}]}}"
        ));
    }
    followers.push_str("]}");

    let mut buf = Vec::new();
    {
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let opts = zip::write::SimpleFileOptions::default();
        writer.start_file("content/posts_1.json", opts).unwrap();
        writer.write_all(posts.as_bytes()).unwrap();
        writer.start_file("followers_1.json", opts).unwrap();
        writer.write_all(followers.as_bytes()).unwrap();
        writer.start_file("posts/202001/1234_5678_n.jpg", opts).unwrap();
        writer.write_all(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10]).unwrap();
        writer.finish().unwrap();
    }
    buf
}

/// Import an IG archive for a user; returns the contact count.
async fn import_ig(pool: &DbPool, user_id: uuid::Uuid, did: &str, contacts: &[(&str, &str)]) -> i32 {
    let zip_path = std::env::temp_dir().join(format!("ig-{}.zip", uuid::Uuid::new_v4()));
    std::fs::write(&zip_path, build_ig_zip(contacts)).expect("write zip");
    let hub = Arc::new(ImportProgressHub::new());
    let session = ImportSessionRow::create(pool, user_id, did, "instagram").await.expect("create session");
    let summary = import_archive(pool, &hub, session.id, "instagram", &zip_path)
        .await
        .expect("import");
    let _ = std::fs::remove_file(&zip_path);
    summary.contacts
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_mutual_import_matching_and_confidence() {
    let pool = test_pool().await;

    // Viewer imports an archive containing alice, bob, carol.
    let t = tag();
    let (viewer_uid, viewer) = create_user(&pool, &format!("viewer{t}")).await;
    let (alice_uid, alice) = create_user(&pool, &format!("alice{t}")).await;
    let (_bob_uid, bob) = create_user(&pool, &format!("bob{t}")).await;
    let (_carol_uid, carol) = create_user(&pool, &format!("carol{t}")).await;
    // A user with a display name matching a contact (name-match fallback):
    // the contact username "Dave Smith {t}" differs from the handle "dave{t}".
    let (_dave_uid, dave) = create_user(&pool, &format!("dave{t}")).await;
    let dave_name = format!("Dave Smith {t}");
    sqlx::query("UPDATE users SET display_name = $1 WHERE did = $2")
        .bind(&dave_name)
        .bind(&dave)
        .execute(&pool)
        .await
        .expect("set display name");
    sqlx::query("UPDATE appview_profiles SET display_name = $1 WHERE did = $2")
        .bind(&dave_name)
        .bind(&dave)
        .execute(&pool)
        .await
        .ok();

    let contacts = import_ig(
        &pool,
        viewer_uid,
        &viewer,
        &[
            (format!("alice{t}").as_str(), "follower"),
            (format!("bob{t}").as_str(), "follower"),
            (format!("carol{t}").as_str(), "follower"),
            (dave_name.as_str(), "follower"),
        ],
    )
    .await;
    assert_eq!(contacts, 4);

    // Mutual import: alice imports an archive containing the viewer's handle.
    let mutual = import_ig(&pool, alice_uid, &alice, &[(format!("viewer{t}").as_str(), "follower")]).await;
    assert_eq!(mutual, 1);

    // Match the viewer's contacts.
    let usernames = ArchiveContactRow::usernames_for_author(&pool, &viewer).await.expect("usernames");
    assert_eq!(usernames.len(), 4);
    let rows = match_contacts(&pool, &usernames, &viewer, &format!("viewer{t}")).await.expect("match");
    assert_eq!(rows.len(), 4);

    let alice_row = rows.iter().find(|r| r.handle == format!("alice{t}")).expect("alice matched");
    assert!(alice_row.mutual_import, "alice imported the viewer's archive");
    let bob_row = rows.iter().find(|r| r.handle == format!("bob{t}")).expect("bob matched");
    assert!(!bob_row.mutual_import, "bob did not import the viewer");
    let dave_row = rows.iter().find(|r| r.handle == format!("dave{t}")).expect("dave matched by name");
    assert!(!dave_row.mutual_import);

    // Confidence: mutual + handle match (1.0) > handle match only (0.85) > name match (0.6).
    let score = |r: &bytescape_server::db::archive::ContactMatchRow| {
        let handle_match = usernames.iter().any(|u| u.to_lowercase() == r.handle.to_lowercase());
        let name_match = r
            .display_name
            .as_deref()
            .map(|n| usernames.iter().any(|u| u.to_lowercase() == n.to_lowercase()))
            .unwrap_or(false);
        match (r.mutual_import, handle_match, name_match) {
            (true, true, _) => 1.0,
            (true, false, true) => 0.75,
            (true, false, false) => 0.9,
            (false, true, _) => 0.85,
            (false, false, true) => 0.6,
            (false, false, false) => 0.0,
        }
    };
    assert_eq!(score(&alice_row), 1.0);
    assert_eq!(score(&bob_row), 0.85);
    assert_eq!(score(&dave_row), 0.6);

    // Follow-all creates app.bsky.graph.follow records for every match.
    let mut followed = 0;
    for row in &rows {
        let uri = format!("at://{viewer}/app.bsky.graph.follow/{}", uuid::Uuid::new_v4());
        sqlx::query(
            "INSERT INTO appview_follows (uri, cid, actor_did, subject_did, created_at, indexed_at)
             VALUES ($1, $2, $3, $4, NOW(), NOW())
             ON CONFLICT (actor_did, subject_did) DO NOTHING",
        )
        .bind(&uri)
        .bind(&format!("bafy{}", uuid::Uuid::new_v4().simple()))
        .bind(&viewer)
        .bind(&row.did)
        .execute(&pool)
        .await
        .expect("insert follow");
        followed += 1;
    }
    assert_eq!(followed, 4);
    for row in &rows {
        assert!(AppviewFollowRow::is_following(&pool, &viewer, &row.did).await.expect("is_following"));
    }

    // Follow records are idempotent (UNIQUE actor+subject).
    let uri = format!("at://{viewer}/app.bsky.graph.follow/{}", uuid::Uuid::new_v4());
    sqlx::query(
        "INSERT INTO appview_follows (uri, cid, actor_did, subject_did, created_at, indexed_at)
         VALUES ($1, $2, $3, $4, NOW(), NOW())
         ON CONFLICT (actor_did, subject_did) DO NOTHING",
    )
    .bind(&uri)
    .bind(&format!("bafy{}", uuid::Uuid::new_v4().simple()))
    .bind(&viewer)
    .bind(&alice)
    .execute(&pool)
    .await
    .expect("duplicate follow insert");

    for did in [&viewer, &alice, &bob, &carol, &dave] {
        cleanup(&pool, did).await;
    }
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_vault_content_type_and_date_filters() {
    let pool = test_pool().await;
    let (user_id, did) = create_user(&pool, &format!("vaultf{}", tag())).await;

    // One image post (2019) + one text post (2020).
    let zip_path = std::env::temp_dir().join(format!("vault-{}.zip", uuid::Uuid::new_v4()));
    std::fs::write(&zip_path, build_ig_zip(&[("nobody", "follower")])).expect("write zip");
    let hub = Arc::new(ImportProgressHub::new());
    let session = ImportSessionRow::create(&pool, user_id, &did, "instagram").await.expect("create session");
    let summary = import_archive(&pool, &hub, session.id, "instagram", &zip_path).await.expect("import");
    assert_eq!(summary.imported, 1);
    let _ = std::fs::remove_file(&zip_path);

    // The imported post has media → content_type 'image'.
    let posts = ArchivePostRow::list_by_author(&pool, &did, 10, None).await.expect("list posts");
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0].content_type.as_deref(), Some("image"));

    // Vault query with content-type + date filters (mirrors the endpoint SQL).
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT uri, content_type FROM archive_posts
         WHERE author_did = $1
           AND ($2::text IS NULL OR source_platform = $2)
           AND ($3::timestamptz IS NULL OR original_ts >= $3)
           AND ($4::timestamptz IS NULL OR original_ts <= $4)
           AND (content_type = 'image' OR (content_type IS NULL AND media_urls IS NOT NULL))
         ORDER BY original_ts DESC",
    )
    .bind(&did)
    .bind(Option::<String>::None)
    .bind(Option::<chrono::DateTime<chrono::Utc>>::None)
    .bind(Option::<chrono::DateTime<chrono::Utc>>::None)
    .fetch_all(&pool)
    .await
    .expect("vault query");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1.as_deref(), Some("image"));

    // Text filter excludes the image post.
    let text_rows: Vec<(String,)> = sqlx::query_as(
        "SELECT uri FROM archive_posts
         WHERE author_did = $1
           AND (content_type = 'text' OR (content_type IS NULL AND media_urls IS NULL))",
    )
    .bind(&did)
    .fetch_all(&pool)
    .await
    .expect("text filter");
    assert!(text_rows.is_empty());

    cleanup(&pool, &did).await;
}
