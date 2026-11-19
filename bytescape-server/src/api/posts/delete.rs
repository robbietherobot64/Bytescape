use axum::{extract::{Path, State}, http::HeaderMap, Json};
use uuid::Uuid;

use crate::db;
use crate::error::AppError;
use crate::oauth;
use crate::AppState;

use super::extract_user_id;

/// Resolve the PDS URL from a DID by querying the PLC directory or did:web document.
/// Falls back to `fallback_pds` if resolution fails.
async fn resolve_pds_from_did(http: &reqwest::Client, did: &str, fallback_pds: &str) -> String {
    match crate::oauth::bluesky::resolve_pds_endpoint(http, did).await {
        Ok(endpoint) => {
            tracing::info!("[bluesky_delete] Resolved PDS for {}: {}", did, endpoint);
            endpoint
        }
        Err(e) => {
            tracing::warn!("[bluesky_delete] Failed to resolve PDS for {}: {}, falling back to {}", did, e, fallback_pds);
            fallback_pds.to_string()
        }
    }
}

// ---------------------------------------------------------------------------
// DELETE /api/posts/{id} — delete own post
//
// `id` is the post's canonical id in either of its two forms: the posts-table
// UUID, or the post's record/object URI (the `id` shape feed items carry —
// `at://…` twins, bridged `https://…` twins, cross-post copies). The handler
// resolves both to the same local `posts` row, so every surface that renders
// a post — even the derived-index twins — deletes the one canonical post.
// ---------------------------------------------------------------------------

/// Resolve a local `posts` row from either canonical id form.
///
/// URI-shaped ids are matched by the record key (the URI tail) — the same
/// twin-dedupe rule the profile merge uses (see `identity_appview_posts`
/// step 4): the posts row seeds its repo record key (`ap_object_id` tail),
/// legacy rows wrote the post UUID as the record key (`posts.id::text`),
/// and cross-post copies carry their key in `cross_posts.external_id` /
/// `external_url`. An exact `ap_object_id` match wins over tail matches.
async fn find_local_post(
    db: &sqlx::PgPool,
    post_id: &str,
) -> Result<Option<db::posts::PostRow>, sqlx::Error> {
    if let Ok(uuid) = Uuid::parse_str(post_id) {
        return sqlx::query_as::<_, db::posts::PostRow>("SELECT * FROM posts WHERE id = $1")
            .bind(uuid)
            .fetch_optional(db)
            .await;
    }
    let tail = post_id.rsplit('/').next().unwrap_or("");
    sqlx::query_as::<_, db::posts::PostRow>(
        "SELECT p.* FROM posts p
         WHERE p.ap_object_id = $1
            OR p.id::text = $2
            OR substring(p.ap_object_id from '[^/]+$') = $2
            OR EXISTS (SELECT 1 FROM cross_posts cp
                         WHERE cp.post_id = p.id
                           AND (cp.external_id = $1
                                OR substring(cp.external_id from '[^/]+$') = $2
                                OR substring(cp.external_url from '[^/]+$') = $2))
         ORDER BY (p.ap_object_id = $1) DESC, (p.id::text = $2) DESC
         LIMIT 1",
    )
    .bind(post_id)
    .bind(tail)
    .fetch_optional(db)
    .await
}

pub(super) async fn delete_post_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(post_id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let http = reqwest::Client::new();

    // ── 1. Local Bytescape post (UUID id or its record URI) ─────────────
    if let Some(post) = find_local_post(&state.db, &post_id).await.map_err(AppError::Database)? {
        let uuid = post.id;
        if post.user_id != user_id {
            return Err(AppError::Auth("Cannot delete another user's post".into()));
        }

        // ── Load posting identities (A4-T13) ──
        let posting_identities = db::posting_identities::PostingIdentityRow::find_by_user(&state.db, user_id)
            .await
            .unwrap_or_default();
        let _at_identity = posting_identities.iter().find(|pi| pi.protocol == "atproto");

        let cross_posts = db::cross_posts::CrossPostRow::find_by_post(&state.db, uuid).await.unwrap_or_default();
        let accounts = db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await.unwrap_or_default();
        let mut errors: Vec<String> = Vec::new();

        // Federate delete to each external platform
        // A4-T13: Match cross_posts to the correct linked account by platform + external_handle
        for cp in &cross_posts {
            match cp.platform.as_str() {
                "bluesky" => {
                    // Match by provider + external_handle (e.g., @username)
                    let acct = accounts.iter().find(|a| {
                        if a.provider != "bluesky" { return false; }
                        let expected_handle = format!("@{}", a.external_username);
                        cp.external_handle.as_deref() == Some(&expected_handle)
                    }).or_else(|| accounts.iter().find(|a| a.provider == "bluesky")); // fallback to first bluesky account
                    if let Some(acct) = acct {
                        let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);
                        let rkey = cp.external_id.as_deref()
                            .or_else(|| cp.external_url.rsplit('/').next())
                            .unwrap_or("")
                            .trim_start_matches("at://")
                            .split('/')
                            .last()
                            .unwrap_or("");

                        // Resolve PDS from DID
                        let pds_url = match oauth::bluesky::resolve_pds_from_did(&http, did).await {
                            Ok(pds) => pds,
                            Err(e) => {
                                tracing::warn!("[delete] Cross-post PDS resolution failed: {}", e);
                                crate::oauth::bluesky::get_pds_url(&acct.metadata)
                            }
                        };

                        if !rkey.is_empty() {
                            if let Err(e) = oauth::bluesky::delete_record(&state.db, acct, "app.bsky.feed.post", rkey).await {
                                tracing::error!("Failed to delete Bluesky post {}: {}", cp.external_url, e);
                                errors.push(format!("Bluesky: {}", e));
                            }
                        }
                    }
                }
                "mastodon" => {
                    // Cascade-delete the federated copy on the home instance
                    // (M-linked users' statuses live on their instance).
                    if let Some(acct) = accounts.iter().find(|a| a.provider == "mastodon") {
                        match super::mastodon_home_instance(acct) {
                            Ok(instance) => {
                                let status_id = cp.external_id.as_deref()
                                    .or_else(|| cp.external_url.rsplit('/').next())
                                    .unwrap_or("");
                                if !status_id.is_empty() {
                                    if let Err(e) = oauth::mastodon::delete_status(
                                        &http, &instance, &acct.access_token, status_id,
                                    ).await {
                                        tracing::error!("[delete] Mastodon delete failed for {}: {}", cp.external_url, e);
                                        errors.push(format!("Mastodon: {}", e));
                                    }
                                }
                            }
                            Err(e) => {
                                tracing::error!("[delete] Mastodon home instance unresolved: {}", e);
                                errors.push(format!("Mastodon: {}", e));
                            }
                        }
                    }
                }
                // Lemmy cross-post delete removed — Sprint 1 (Lemmy deletion)
                _ => {}
            }
        }

        if !errors.is_empty() {
            return Ok(Json(serde_json::json!({
                "deleted": false,
                "errors": errors,
            })));
        }

        // AP Delete delivery (Phase C): delete the native PDS record so
        // the bridge emits an Undo of the stored AP original. Log and
        // continue — the local delete proceeds regardless (the record may
        // never have been written, e.g. non-public posts).
        if let Some((did,)) = sqlx::query_as::<_, (String,)>(
            "SELECT did FROM pds_accounts WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
        {
            // The repo record key is the TID recorded in
            // `posts.ap_object_id`; legacy rows wrote the post UUID as
            // the key (pre-TID fix), so fall back to it.
            let rkey: String = match sqlx::query_as::<_, (Option<String>,)>(
                "SELECT ap_object_id FROM posts WHERE id = $1",
            )
            .bind(uuid)
            .fetch_optional(&state.db)
            .await
            {
                Ok(Some((Some(uri),))) => uri
                    .rsplit('/')
                    .next()
                    .map(|k| k.to_string())
                    .unwrap_or_else(|| uuid.to_string()),
                _ => uuid.to_string(),
            };
            if let Err(e) = crate::pds::delete_record_internal(
                &state.db,
                &did,
                "app.bsky.feed.post",
                &rkey,
            )
            .await
            {
                tracing::warn!("[delete] PDS record delete failed for {did}/{rkey}: {e}");
            }
        }

        let _ = db::cross_posts::CrossPostRow::delete_by_post(&state.db, uuid).await;

        sqlx::query("DELETE FROM posts WHERE id = $1")
            .bind(uuid)
            .execute(&state.db)
            .await
            .map_err(AppError::Database)?;

        return Ok(Json(serde_json::json!({"deleted": true, "id": uuid.to_string()})));
    }

    // ── 2. Bluesky post with NO local row (at:// URI) ────────────────────
    // Local rows were already resolved above by UUID or record URI. What's
    // left is a post living only under the requester's linked Bluesky
    // account — delete the record there and drop the cached copy.
    if post_id.starts_with("at://") {
        tracing::info!("[delete] Attempting Bluesky cached post delete: {}", post_id);
        let accounts = db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await.unwrap_or_default();
        if let Some(acct) = accounts.iter().find(|a| a.provider == "bluesky") {
            let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);
            let rkey = post_id.rsplit('/').next().unwrap_or("");
            tracing::info!("[delete] Bluesky DID={}, rkey={}", did, rkey);

            // Resolve PDS from DID instead of relying on stored instance
            let pds_url = match oauth::bluesky::resolve_pds_from_did(&http, did).await {
                Ok(pds) => {
                    tracing::info!("[delete] Resolved PDS from DID: {}", pds);
                    pds
                }
                Err(e) => {
                    tracing::warn!("[delete] PDS resolution failed ({}), falling back to stored PDS URL", e);
                    crate::oauth::bluesky::get_pds_url(&acct.metadata)
                }
            };

            if !rkey.is_empty() && !did.is_empty() {
                if let Err(e) = oauth::bluesky::delete_record(&state.db, acct, "app.bsky.feed.post", rkey).await {
                    tracing::error!("[delete] Bluesky deleteRecord failed for {}: {}", post_id, e);
                    return Ok(Json(serde_json::json!({
                        "deleted": false,
                        "errors": [format!("Bluesky: {}", e)],
                    })));
                }
                tracing::info!("[delete] Bluesky deleteRecord succeeded for {}", post_id);
                // Delete from cached_posts
                let _ = sqlx::query("DELETE FROM cached_posts WHERE user_id = $1 AND source = 'bluesky' AND external_id = $2")
                    .bind(user_id)
                    .bind(&post_id)
                    .execute(&state.db)
                    .await;
                return Ok(Json(serde_json::json!({"deleted": true, "id": post_id})));
            }
            tracing::error!("[delete] Bluesky delete skipped: rkey={} did={}", rkey, did);
        } else {
            tracing::error!("[delete] No Bluesky linked account found for user {}", user_id);
        }
    }

    // Lemmy cached post delete removed — Sprint 1 (Lemmy deletion)

    Err(AppError::NotFound("Post not found".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn connect_pool() -> Option<sqlx::PgPool> {
        if std::env::var("DATABASE_URL").is_err() {
            let _ = dotenvy::dotenv();
            let _ = dotenvy::from_filename("bytescape-server/.env");
        }
        match std::env::var("DATABASE_URL") {
            Ok(url) => {
                let pool = sqlx::PgPool::connect(&url).await.expect("db connect");
                let _ = sqlx::query("SET statement_timeout = '20s'").execute(&pool).await;
                Some(pool)
            }
            Err(_) => {
                eprintln!("DATABASE_URL unset — skipping DB integration test");
                None
            }
        }
    }

    /// The delete id reaches the handler in either canonical form — the
    /// posts-table UUID (local-row renders) or the post's record URI (feed
    /// items carry `id` = the URI: `at://` twins, bridged `https://` twins,
    /// cross-post copies). All of them must resolve to the same local row:
    /// exact `ap_object_id`, the record-key tail (`ap_object_id` tail /
    /// `posts.id::text` for legacy UUID-rkey rows), or the tail of a
    /// cross-post's external URI. This is the resolution the profile merge's
    /// twin dedupe assumes (profile.rs step 4).
    #[tokio::test]
    async fn find_local_post_resolves_both_canonical_id_forms() {
        let Some(pool) = connect_pool().await else { return };

        // Distinctive markers so the test is isolated and idempotent.
        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("delpostest_{suffix}");
        let pw = crate::auth::hash_password("x").expect("hash");
        let user = crate::db::users::UserRow::create_active(&pool, &username, "", &pw, "pk")
            .await
            .expect("create user");
        let now = chrono::Utc::now();

        // (a) TID-keyed row (post-b6cbb3e shape): ap_object_id = record URI.
        let tid_uri = format!("at://did:plc:test_{suffix}/app.bsky.feed.post/3n2kk77limp{suffix}");
        let tid_row = crate::db::posts::PostRow::create(
            &pool, user.id, "bluesky", None, Some(&tid_uri),
            &serde_json::json!("tid post"), "short", None, None, None, now, false, None, "public",
        ).await.expect("insert tid row");

        // (b) Legacy row (pre-b6cbb3e): record key WAS the post UUID; no
        // ap_object_id was persisted.
        let legacy_row = crate::db::posts::PostRow::create(
            &pool, user.id, "bluesky", None, None,
            &serde_json::json!("legacy post"), "short", None, None, None, now, false, None, "public",
        ).await.expect("insert legacy row");
        let legacy_uri = format!("at://did:plc:test_{suffix}/app.bsky.feed.post/{}", legacy_row.id);

        // (c) Cross-posted row: its own record URI AND a copy under another
        // repo with its own record key.
        let own_uri = format!("at://did:plc:test_{suffix}/app.bsky.feed.post/crossown{suffix}");
        let xpost_uri = format!("at://did:plc:linked_{suffix}/app.bsky.feed.post/xpostkey{suffix}");
        let xpost_row = crate::db::posts::PostRow::create(
            &pool, user.id, "bluesky", None, Some(&own_uri),
            &serde_json::json!("cross post"), "short", None, None, None, now, false, None, "public",
        ).await.expect("insert cross row");
        crate::db::cross_posts::CrossPostRow::create(
            &pool, xpost_row.id, user.id, "bluesky", &xpost_uri, Some(&xpost_uri), Some("@linked"),
        ).await.expect("insert cross_post");

        let find = |id: String| {
            let pool = pool.clone();
            async move { find_local_post(&pool, &id).await.expect("query") }
        };

        // UUID id → the row itself.
        assert_eq!(find(tid_row.id.to_string()).await.map(|p| p.id), Some(tid_row.id));
        // Record URI (the feed's id shape) → the same row.
        assert_eq!(find(tid_uri.clone()).await.map(|p| p.id), Some(tid_row.id));
        // Bridged https:// twin of the same record (same key tail) → the row.
        let bridged = format!("https://bsky.app/profile/did:plc:test_{suffix}/post/3n2kk77limp{suffix}");
        assert_eq!(find(bridged).await.map(|p| p.id), Some(tid_row.id));
        // Legacy twin: tail = the post UUID.
        assert_eq!(find(legacy_uri).await.map(|p| p.id), Some(legacy_row.id));
        // Cross-post copy URI → the local row it was posted from.
        assert_eq!(find(xpost_uri).await.map(|p| p.id), Some(xpost_row.id));
        // Unknown record → no row (falls through to the linked-account path).
        assert!(find(format!("at://did:plc:other/app.bsky.feed.post/nope{suffix}")).await.is_none());

        // Cleanup (best-effort).
        let _ = sqlx::query("DELETE FROM cross_posts WHERE post_id = $1").bind(xpost_row.id).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM posts WHERE id = ANY($1)")
            .bind(&[tid_row.id, legacy_row.id, xpost_row.id][..])
            .execute(&pool).await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
    }
}
