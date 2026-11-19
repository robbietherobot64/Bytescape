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

/// Record one deleted-record URI as a derived-index purge candidate.
fn index_purge_candidate(
    uris: &mut Vec<String>,
    dids: &mut Vec<String>,
    keys: &mut Vec<String>,
    uri: &str,
) {
    if uri.is_empty() {
        return;
    }
    if let Some(k) = uri.rsplit('/').next()
        && !k.is_empty()
    {
        keys.push(k.to_string());
    }
    if let Some(d) = uri.strip_prefix("at://").and_then(|r| r.split('/').next()) {
        dids.push(d.to_string());
    }
    uris.push(uri.to_string());
}

/// Drop the derived-index (`appview_posts`) rows for deleted records.
///
/// `create.rs` self-indexes own PDS writes (`upsert_appview_post`) because
/// they never loop back through the network firehose — so the index consumer
/// never sees the matching delete either, and the row would keep the deleted
/// post rendering in feeds and on the profile (the wall merges the derived
/// index). Match by the exact record URI (the PK) plus — scoped to the
/// author's DID (indexed) — the record key (URI tail), the same twin rule as
/// the profile dedupe (profile.rs step 4).
///
/// The PDS→AP bridge also leaves a `https://` twin per record,
/// `{actor}/objects/{collection}/{rkey}` with the AP actor URL as
/// `author_did` (ap/bridge.rs) — a different author key than the AT DID.
/// The sweep therefore also runs scoped to the user's `users.ap_actor_id`
/// and addresses each twin by its constructed URI (the same shape the
/// account-retirement sweep uses in ap/bridge.rs).
async fn purge_derived_index(
    db: &sqlx::PgPool,
    user_id: Uuid,
    uris: &[String],
    dids: &[String],
    keys: &[String],
) {
    let mut uris = uris.to_vec();
    let mut dids = dids.to_vec();
    let actor = sqlx::query_scalar::<_, String>(
        "SELECT ap_actor_id FROM users WHERE id = $1 AND ap_actor_id IS NOT NULL",
    )
    .bind(user_id)
    .fetch_optional(db)
    .await
    .ok()
    .flatten();
    if let Some(actor) = actor {
        let base = actor.trim_end_matches('/').to_string();
        for k in keys {
            uris.push(format!("{base}/objects/app.bsky.feed.post/{k}"));
        }
        dids.push(actor);
    }
    if uris.is_empty() && keys.is_empty() {
        return;
    }
    if let Err(e) = sqlx::query(
        "DELETE FROM appview_posts
          WHERE uri = ANY($1)
             OR (author_did = ANY($2) AND substring(uri from '[^/]+$') = ANY($3))",
    )
    .bind(&uris)
    .bind(&dids)
    .bind(keys)
    .execute(db)
    .await
    {
        tracing::warn!("[delete] derived-index purge failed: {e}");
    }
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

        // Collect the deleted records' derived-index purge candidates BEFORE
        // the cross-post rows go away (their external URIs identify the
        // federated copies' index twins).
        let mut idx_uris: Vec<String> = Vec::new();
        let mut idx_dids: Vec<String> = Vec::new();
        let mut idx_keys: Vec<String> = Vec::new();
        if let Some(uri) = post.ap_object_id.as_deref() {
            index_purge_candidate(&mut idx_uris, &mut idx_dids, &mut idx_keys, uri);
        }
        for cp in &cross_posts {
            if let Some(u) = cp.external_id.as_deref() {
                index_purge_candidate(&mut idx_uris, &mut idx_dids, &mut idx_keys, u);
            }
            index_purge_candidate(&mut idx_uris, &mut idx_dids, &mut idx_keys, &cp.external_url);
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
            // Legacy rows predate `ap_object_id` — their index twin is keyed
            // by the post UUID as the record key.
            if post.ap_object_id.is_none() {
                index_purge_candidate(
                    &mut idx_uris,
                    &mut idx_dids,
                    &mut idx_keys,
                    &format!("at://{did}/app.bsky.feed.post/{uuid}"),
                );
            }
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

        purge_derived_index(&state.db, user_id, &idx_uris, &idx_dids, &idx_keys).await;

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
                // And the derived index — the mirror copy of the
                // create-path self-index (see purge_derived_index).
                purge_derived_index(
                    &state.db,
                    user_id,
                    &[post_id.clone()],
                    &[did.to_string()],
                    &[rkey.to_string()],
                )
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

    /// The derived index must forget a deleted record: create.rs self-indexes
    /// (`upsert_appview_post`) because own PDS writes never loop back through
    /// the network firehose, so the index consumer never sees the matching
    /// delete either — without this purge the deleted post keeps rendering on
    /// the profile (the wall merges the derived index). Swept by record key
    /// (URI tail) scoped to the author: the exact `at://` row and a bridged
    /// `https://` twin of the same record, while a different record by the
    /// same author stays. The PDS→AP bridge twin
    /// (`{actor}/objects/{collection}/{rkey}`, `author_did` = the AP actor
    /// URL) carries a different author key and must go as well.
    #[tokio::test]
    async fn purge_derived_index_sweeps_twins_by_key() {
        let Some(pool) = connect_pool().await else { return };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("purgetest_{suffix}");
        let did = format!("did:plc:purgetest_{suffix}");
        let actor = format!("https://purge.test/@{username}");
        let key = format!("3npurge{suffix}");
        let at_uri = format!("at://{did}/app.bsky.feed.post/{key}");
        let https_uri = format!("https://bsky.app/profile/{did}/post/{key}");
        let bridge_uri = format!("{actor}/objects/app.bsky.feed.post/{key}");
        let other_uri = format!("at://{did}/app.bsky.feed.post/3nkeep{suffix}");

        // The purge derives the bridge-twin author key from the user row.
        let pw = crate::auth::hash_password("x").expect("hash");
        let user = crate::db::users::UserRow::create_active(&pool, &username, "", &pw, "pk")
            .await
            .expect("create user");
        sqlx::query("UPDATE users SET ap_actor_id = $1 WHERE id = $2")
            .bind(&actor)
            .bind(user.id)
            .execute(&pool)
            .await
            .expect("set actor");

        for (uri, author) in [
            (&at_uri, &did),
            (&https_uri, &did),
            (&bridge_uri, &actor),
            (&other_uri, &did),
        ] {
            sqlx::query(
                "INSERT INTO appview_posts (uri, cid, author_did, text) VALUES ($1, $2, $3, 'purge test')",
            )
            .bind(uri)
            .bind(format!("cid_{suffix}"))
            .bind(author)
            .execute(&pool)
            .await
            .expect("insert index row");
        }

        purge_derived_index(&pool, user.id, &[at_uri.clone()], &[did.clone()], &[key.clone()])
            .await;

        let count = |uri: String| {
            let pool = pool.clone();
            async move {
                sqlx::query_scalar::<_, i64>("SELECT count(*) FROM appview_posts WHERE uri = $1")
                    .bind(&uri)
                    .fetch_one(&pool)
                    .await
                    .expect("count")
            }
        };
        assert_eq!(count(at_uri).await, 0, "the record's own index row must go");
        assert_eq!(count(https_uri).await, 0, "the bridged https:// twin must go");
        assert_eq!(count(bridge_uri).await, 0, "the AP bridge twin must go");
        assert_eq!(count(other_uri.clone()).await, 1, "a different record must stay");

        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1").bind(&other_uri).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
    }
}
