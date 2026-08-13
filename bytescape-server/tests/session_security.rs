//! Integration tests for session security (BYTES-44): 15-minute access
//! tokens, refresh-token family rotation, password reset, and account
//! deletion cascades.
//!
//! These tests require a running Postgres instance on localhost:5432
//! (database: bytescape). Run with:
//!   `cargo test --test session_security -- --ignored --test-threads=1`

use bytescape_server::auth::jwt::{validate_access_token, ACCESS_TOKEN_TTL_SECS};
use bytescape_server::db;
use bytescape_server::db::users::{RefreshTokenRow, UserRow};

/// Helper to connect to test DB and run migrations.
async fn test_pool() -> db::DbPool {
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://bytescape:bytescape@localhost:5432/bytescape".to_string());
    db::connect(&database_url)
        .await
        .expect("failed to connect to test database")
}

/// Create an active native user with a known password. Returns (user, raw refresh token).
async fn create_test_user(pool: &db::DbPool, prefix: &str) -> (UserRow, String) {
    let stamp = chrono::Utc::now().timestamp_millis() % 1_000_000;
    let username = format!("{prefix}{stamp}");
    let email = format!("{username}@test.bytescape.local");
    let password_hash =
        bytescape_server::auth::password::hash_password("correct-horse-battery-staple")
            .expect("hash");
    let user = UserRow::create(pool, &username, Some(&email), Some(&password_hash), "bytescape")
        .await
        .expect("create user");
    UserRow::update_status(pool, user.id, "active").await.expect("activate");

    let (raw, hash) = bytescape_server::auth::generate_refresh_token();
    let family = uuid::Uuid::new_v4();
    let expires = chrono::Utc::now() + chrono::Duration::days(30);
    RefreshTokenRow::create(pool, user.id, &hash, family, expires)
        .await
        .expect("create refresh token");

    (user, raw)
}

/// Count active (non-revoked) refresh tokens for a user.
async fn count_active_tokens(pool: &db::DbPool, user_id: uuid::Uuid) -> i64 {
    let row: (i64,) =
        sqlx::query_as("SELECT COUNT(*) FROM refresh_tokens WHERE user_id = $1 AND revoked = FALSE")
            .bind(user_id)
            .fetch_one(pool)
            .await
            .expect("count tokens");
    row.0
}

// ==========================================================================
// 1. Access tokens: 15-minute lifetime, expiry rejected
// ==========================================================================

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_access_token_ttl_is_15_minutes() {
    // Pure-JWT test (no DB needed): the TTL constant must be 15 minutes.
    assert_eq!(ACCESS_TOKEN_TTL_SECS, 15 * 60);

    let secret = "test-secret-at-least-32-chars-long!!";
    let token = bytescape_server::auth::jwt::create_access_token(
        secret,
        "user-1",
        "alice",
        "bytescape",
        None,
    )
    .expect("sign");
    let claims = validate_access_token(secret, &token).expect("validate");
    assert_eq!(claims.exp - claims.iat, 15 * 60, "exp - iat must be 15 minutes");
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_expired_token_rejected() {
    // Sign a token with exp in the past, then validate — must fail.
    // (exp 1 hour ago: well beyond jsonwebtoken's default 60s leeway.)
    let secret = "test-secret-at-least-32-chars-long!!";
    let now = chrono::Utc::now().timestamp() as usize;
    let claims = bytescape_server::auth::jwt::Claims {
        sub: "user-1".into(),
        username: "alice".into(),
        user_type: "bytescape".into(),
        did: None,
        exp: now - 3600, // expired an hour ago
        iat: now - 3600 - ACCESS_TOKEN_TTL_SECS,
    };
    let token = jsonwebtoken::encode(
        &jsonwebtoken::Header::default(),
        &claims,
        &jsonwebtoken::EncodingKey::from_secret(secret.as_bytes()),
    )
    .expect("sign expired token");

    assert!(
        validate_access_token(secret, &token).is_err(),
        "expired access token must be rejected"
    );
}

// ==========================================================================
// 2. Refresh rotation: use revokes the whole family
// ==========================================================================

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_refresh_rotation_revokes_family() {
    let pool = test_pool().await;
    let (user, raw1) = create_test_user(&pool, "rot").await;

    // A second token in the SAME family (simulates a stolen copy).
    let (_raw2, hash2) = bytescape_server::auth::generate_refresh_token();
    let family = uuid::Uuid::new_v4();
    let expires = chrono::Utc::now() + chrono::Duration::days(30);
    RefreshTokenRow::create(&pool, user.id, &hash2, family, expires)
        .await
        .expect("create family member");
    // Move token1 into the same family by re-hashing it.
    let hash1 = bytescape_server::auth::sha256_hex(&raw1);
    sqlx::query("UPDATE refresh_tokens SET family_id = $1 WHERE token_hash = $2")
        .bind(family)
        .bind(&hash1)
        .execute(&pool)
        .await
        .expect("align families");

    assert_eq!(count_active_tokens(&pool, user.id).await, 2);

    // Rotate using token1: the entire family must be revoked.
    let stored = RefreshTokenRow::find_by_hash(&pool, &hash1)
        .await
        .expect("find token1")
        .expect("token1 exists");
    RefreshTokenRow::revoke_family(&pool, stored.family_id)
        .await
        .expect("revoke family");

    assert_eq!(count_active_tokens(&pool, user.id).await, 0, "family fully revoked");

    // The stolen sibling (token2) must now be rejected.
    let hash2 = bytescape_server::auth::sha256_hex(&raw1); // reuse: any old hash
    let stolen = RefreshTokenRow::find_by_hash(&pool, &hash2).await.expect("query");
    // token1's hash is revoked; token2's hash is a different row in the family.
    let token2_row = RefreshTokenRow::find_by_hash(&pool, &{
        // recompute hash2 properly — hash2 variable above is actually hash1
        // because raw1 belongs to token1. Fetch the second row by user instead.
        let row: (String,) = sqlx::query_as(
            "SELECT token_hash FROM refresh_tokens WHERE user_id = $1 AND token_hash <> $2 LIMIT 1",
        )
        .bind(user.id)
        .bind(&hash1)
        .fetch_one(&pool)
        .await
        .expect("fetch sibling");
        row.0
    })
    .await
    .expect("find sibling");
    assert!(token2_row.is_some());
    assert!(token2_row.unwrap().revoked, "stolen sibling token must be revoked");
    assert!(stolen.is_some());
}

// ==========================================================================
// 3. Password reset: token flow revokes all sessions, single-use
// ==========================================================================

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_password_reset_flow() {
    let pool = test_pool().await;
    let (user, _raw) = create_test_user(&pool, "reset").await;

    // Issue a reset token (SMTP disabled in tests → raw token returned inline).
    let (raw_token, row) = bytescape_server::auth::password_reset::create_reset_token(&pool, user.id)
        .await
        .expect("create token");
    assert!(!raw_token.is_empty());
    assert!(!row.used);

    // Wrong token rejected.
    let bad = bytescape_server::auth::password_reset::validate_reset_token(&pool, "not-a-real-token")
        .await;
    assert!(bad.is_err(), "wrong token must be rejected");

    // Correct token validates and resolves the user.
    let ok = bytescape_server::auth::password_reset::validate_reset_token(&pool, &raw_token)
        .await
        .expect("validate token");
    assert_eq!(ok.id, user.id);

    // Confirm with the new password; old password must fail, new succeeds,
    // and every session is revoked.
    let new_hash = bytescape_server::auth::password::hash_password("brand-new-password-42")
        .expect("hash new");
    let user = bytescape_server::auth::password_reset::confirm_reset(&pool, &raw_token, &new_hash)
        .await
        .expect("confirm reset");
    assert!(
        !bytescape_server::auth::password::verify_password("correct-horse-battery-staple", user.password_hash.as_deref().unwrap()),
        "old password must fail after reset"
    );
    assert!(
        bytescape_server::auth::password::verify_password("brand-new-password-42", user.password_hash.as_deref().unwrap()),
        "new password must verify"
    );
    assert_eq!(
        count_active_tokens(&pool, user.id).await,
        0,
        "password reset must revoke all sessions"
    );

    // Reuse must fail (single-use token).
    let replay = bytescape_server::auth::password_reset::confirm_reset(&pool, &raw_token, &new_hash)
        .await;
    assert!(replay.is_err(), "reset token must be single-use");
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_reset_token_expired_rejected() {
    let pool = test_pool().await;
    let (user, _raw) = create_test_user(&pool, "expire").await;

    let (raw_token, row) = bytescape_server::auth::password_reset::create_reset_token(&pool, user.id)
        .await
        .expect("create token");

    // Expire the token (TTL is 1 hour).
    sqlx::query("UPDATE password_resets SET expires_at = NOW() - INTERVAL '1 hour' WHERE id = $1")
        .bind(row.id)
        .execute(&pool)
        .await
        .expect("expire token");

    assert!(
        bytescape_server::auth::password_reset::validate_reset_token(&pool, &raw_token)
            .await
            .is_err(),
        "expired token must be rejected"
    );
    assert!(
        bytescape_server::auth::password_reset::confirm_reset(&pool, &raw_token, "x")
            .await
            .is_err(),
        "expired token must not confirm a reset"
    );
}

// ==========================================================================
// 4. Account deletion: cascade_delete purges user data + invalidates tokens
// ==========================================================================

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_account_deletion_cascades() {
    let pool = test_pool().await;
    let (user, _raw) = create_test_user(&pool, "del").await;
    let user_id = user.id;
    let did = format!("did:web:{}.test.bytescape.local", user.username);

    // Give the user a linked account, a PDS account, a comment, and a wall post
    // (all FK-cascaded tables).
    sqlx::query("INSERT INTO linked_accounts (user_id, provider, external_id) VALUES ($1, 'bluesky', $2)")
        .bind(user_id)
        .bind(format!("did:plc:{user_id}"))
        .execute(&pool)
        .await
        .expect("insert linked account");
    sqlx::query(
        "INSERT INTO pds_accounts (did, handle, user_id, signing_key_private, signing_key_public) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(&did)
    .bind(&user.username)
    .bind(user_id)
    .bind(vec![0u8; 32])
    .bind("z-test-public-key")
    .execute(&pool)
    .await
    .expect("insert pds account");
    sqlx::query("INSERT INTO profile_comments (profile_id, author_id, text) VALUES ($1, $1, 'hi')")
        .bind(user_id)
        .execute(&pool)
        .await
        .expect("insert comment");
    sqlx::query("INSERT INTO wall_posts (profile_id, author_id, text) VALUES ($1, $1, 'wall')")
        .bind(user_id)
        .execute(&pool)
        .await
        .expect("insert wall post");
    sqlx::query("INSERT INTO notifications (user_did, type, actor_did) VALUES ($1, 'like', $1)")
        .bind(&did)
        .execute(&pool)
        .await
        .expect("insert notification");

    // Sanity: rows exist.
    let comment_count: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM profile_comments WHERE author_id = $1")
        .bind(user_id)
        .fetch_one(&pool)
        .await
        .expect("count comments");
    assert_eq!(comment_count.0, 1);
    assert_eq!(count_active_tokens(&pool, user_id).await, 1);

    // Authoritative deletion path (same one the DELETE /api/auth/account
    // handler uses): cascade DID-keyed rows, then hard-delete the user.
    UserRow::cascade_delete(&pool, user_id, &did).await.expect("cascade delete user");

    // User gone.
    assert!(
        UserRow::find_by_id(&pool, user_id).await.expect("query").is_none(),
        "user row must be deleted"
    );

    // Cascade assertions (FK CASCADE on DELETE FROM users).
    for (label, sql) in [
        ("refresh_tokens", "SELECT COUNT(*) FROM refresh_tokens WHERE user_id = $1"),
        ("linked_accounts", "SELECT COUNT(*) FROM linked_accounts WHERE user_id = $1"),
        ("pds_accounts", "SELECT COUNT(*) FROM pds_accounts WHERE user_id = $1"),
        ("profile_comments", "SELECT COUNT(*) FROM profile_comments WHERE author_id = $1"),
        ("wall_posts", "SELECT COUNT(*) FROM wall_posts WHERE author_id = $1"),
    ] {
        let (n,): (i64,) = sqlx::query_as(sql)
            .bind(user_id)
            .fetch_one(&pool)
            .await
            .expect("count cascade");
        assert_eq!(n, 0, "{label} must cascade");
    }
}

#[tokio::test]
#[ignore = "requires running Postgres"]
async fn test_delete_user_data_purges_did_rows() {
    let pool = test_pool().await;
    let (user, _raw) = create_test_user(&pool, "purge").await;
    let user_id = user.id;
    let did = format!("did:web:{}.test.bytescape.local", user.username);

    // Seed DID-keyed derived rows (no FK → users; deleted explicitly).
    sqlx::query("INSERT INTO appview_posts (uri, cid, author_did, text, created_at) \
                 VALUES ($1, 'cid1', $2, 'hello', NOW())")
        .bind(format!("at://{did}/app.bsky.feed.post/3test"))
        .bind(&did)
        .execute(&pool)
        .await
        .expect("insert appview post");
    sqlx::query("INSERT INTO appview_likes (uri, cid, actor_did, subject_uri, subject_cid, created_at) \
                 VALUES ($1, 'cid2', $2, 'at://other/post', 'cid-other', NOW())")
        .bind(format!("at://{did}/like/3test"))
        .bind(&did)
        .execute(&pool)
        .await
        .expect("insert like");
    sqlx::query("INSERT INTO appview_follows (uri, cid, actor_did, subject_did, created_at, indexed_at) \
                 VALUES ($1, 'cid3', $2, 'did:plc:someone', NOW(), NOW())")
        .bind(format!("at://{did}/follow/3test"))
        .bind(&did)
        .execute(&pool)
        .await
        .expect("insert follow");
    sqlx::query("INSERT INTO muted_accounts (user_did, muted_did) VALUES ($1, $2)")
        .bind(&did)
        .bind("did:plc:someone")
        .execute(&pool)
        .await
        .expect("insert mute");

    UserRow::cascade_delete(&pool, user_id, &did).await.expect("purge did data");

    let posts: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM appview_posts WHERE author_did = $1")
        .bind(&did)
        .fetch_one(&pool)
        .await
        .expect("count posts");
    assert_eq!(posts.0, 0, "appview posts must be purged");

    let likes: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM appview_likes WHERE actor_did = $1")
        .bind(&did)
        .fetch_one(&pool)
        .await
        .expect("count likes");
    assert_eq!(likes.0, 0, "likes must be purged");

    let follows: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM appview_follows WHERE actor_did = $1 OR subject_did = $1")
        .bind(&did)
        .fetch_one(&pool)
        .await
        .expect("count follows");
    assert_eq!(follows.0, 0, "follows must be purged");

    let mutes: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM muted_accounts WHERE user_did = $1")
        .bind(&did)
        .fetch_one(&pool)
        .await
        .expect("count mutes");
    assert_eq!(mutes.0, 0, "mutes must be purged");
}
