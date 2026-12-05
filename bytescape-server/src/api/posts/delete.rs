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
            // DID-document-derived — refuse private/unreachable targets.
            if crate::ap::remote::guard_url_with_policy(&endpoint, true).is_err() {
                tracing::warn!("[bluesky_delete] refusing unusable PDS for {}", did);
                fallback_pds.to_string()
            } else {
                endpoint
            }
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
pub(crate) async fn find_local_post(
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

/// Resolve a derived-index-only row (an "artifact post") for deletion.
///
/// Some posts live ONLY in the derived index (`appview_posts`) — e.g. the
/// leftovers of a dual-identity account's superseded identity teardown
/// (identity-model-amendment) and the PDS→AP bridge's self-indexed twins:
/// rows keyed by the AP object URL (`{actor}/objects/{collection}/{rkey}`)
/// with no `posts` row, no `cross_posts` rows and no repo record behind them.
/// The wall still renders them (`identity_appview_posts` merges the derived
/// index) with `id` = that URI — the delete id reaches the handler in this
/// shape and 404'd because only `posts`-backed ids resolved.
///
/// Resolved by the exact URI or the record-key tail (the same twin rule as
/// `find_local_post`), scoped to rows authored by the CALLER's identity set
/// ([`crate::api::profile::identity_forms`] — there is no `posts` row to
/// own-check, so the authorship check IS the authorization). Foreign rows
/// never resolve, so a foreign id falls through to the 404 below without
/// leaking whether it exists.
async fn find_artifact_index_row(
    db: &sqlx::PgPool,
    user_id: Uuid,
    post_id: &str,
) -> Result<Option<(String, Option<String>, Option<String>)>, sqlx::Error> {
    let Some(user) = db::users::UserRow::find_by_id(db, user_id).await? else {
        return Ok(None);
    };
    let identities = crate::api::profile::identity_forms(db, user_id, &user.username).await?;
    if identities.is_empty() {
        return Ok(None);
    }
    let idents: Vec<String> = identities.into_iter().collect();
    let tail = post_id.rsplit('/').next().unwrap_or("");
    sqlx::query_as::<_, (String, Option<String>, Option<String>)>(
        "SELECT uri, author_did, author_handle FROM appview_posts
          WHERE (author_did = ANY($3) OR author_handle = ANY($3))
            AND (uri = $1 OR substring(uri from '[^/]+$') = $2)
          ORDER BY (uri = $1) DESC
          LIMIT 1",
    )
    .bind(post_id)
    .bind(tail)
    .bind(&idents)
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

/// Resolve which repo record a local `posts` delete must remove, plus any
/// derived-index twins worth purging alongside it.
///
/// The record key can live in several places (board chain): `posts.ap_object_id`
/// first, then the derived index ([`find_artifact_index_row`] — the
/// `appview_posts` twin), then the bridge's stored original
/// (`ap_activities.local_uri`, scoped to this user's rows). The first
/// candidate that is an `at://` URI yields BOTH the DID and the key: the
/// record's actual repo, which is not necessarily the caller's PDS account
/// (dual-identity teardowns park `ap_object_id` on the other repo). When no
/// candidate names a repo (legacy `https://` mirrors or nothing at all) the
/// key falls back to the legacy chain (first candidate's tail, else the post
/// UUID) under the caller's PDS account — the behavior this endpoint had
/// before the chain existed.
///
/// Returns `(did, rkey, extra_purge_uris)`: `extra_purge_uris` are the
/// resolved candidates besides `ap_object_id` (the caller already purges
/// that one) plus — for legacy rows without `ap_object_id` — the synthetic
/// `at://{did}/app.bsky.feed.post/{uuid}` twin. `None` when no candidate
/// resolves and the caller has no PDS account: nothing to attempt, and the
/// local delete proceeds regardless.
async fn resolve_record_target(
    db: &sqlx::PgPool,
    user_id: Uuid,
    post_id: &str,
    ap_object_id: Option<&str>,
    post_uuid: Uuid,
) -> Result<Option<(String, String, Vec<String>)>, sqlx::Error> {
    // Ordered per the board: ap_object_id, derived index, stored original.
    let mut candidates: Vec<String> = Vec::new();
    if let Some(a) = ap_object_id.filter(|a| !a.is_empty()) {
        candidates.push(a.to_string());
    }
    if let Some((uri, _, _)) = find_artifact_index_row(db, user_id, post_id).await? {
        if !uri.is_empty() && !candidates.contains(&uri) {
            candidates.push(uri);
        }
    }
    // The bridge stores its record as `ap_activities.local_uri`; rows are
    // stamped with the owning user (`store::insert_activity` derives
    // `user_id` from the actor), and only feed-post Creates are candidates
    // (this endpoint deletes nothing else). Match the exact URI or the
    // record-key tail — the same twin rule as `find_local_post`.
    let tail = post_id.rsplit('/').next().unwrap_or("");
    let stored: Option<String> = sqlx::query_scalar(
        "SELECT local_uri FROM ap_activities
          WHERE activity_type = 'Create'
            AND user_id = $3
            AND local_uri LIKE 'at://%/app.bsky.feed.post/%'
            AND (local_uri = $1 OR substring(local_uri from '[^/]+$') = $2)
          ORDER BY (local_uri = $1) DESC, created_at DESC
          LIMIT 1",
    )
    .bind(post_id)
    .bind(tail)
    .bind(user_id)
    .fetch_optional(db)
    .await?;
    if let Some(s) = stored.filter(|s| !s.is_empty() && !candidates.contains(s)) {
        candidates.push(s);
    }

    // Purge candidates: every resolved source except `ap_object_id` (the
    // caller already added it) — they are this post's derived-index twins.
    let extras_of = |candidates: &[String]| -> Vec<String> {
        candidates
            .iter()
            .filter(|c| ap_object_id != Some(c.as_str()))
            .cloned()
            .collect()
    };

    // First candidate naming a repo wins both halves: an `at://` URI is
    // self-consistent (DID + key of the record's actual repo), unlike a
    // legacy `https://` mirror.
    if let Some((did, rkey)) = candidates.iter().find_map(|c| {
        let mut segs = c.strip_prefix("at://")?.splitn(3, '/');
        let did = segs.next()?;
        let _coll = segs.next()?;
        let rkey = segs.next()?;
        if did.is_empty() || rkey.is_empty() {
            None
        } else {
            Some((did.to_string(), rkey.to_string()))
        }
    }) {
        let mut extras = extras_of(&candidates);
        // Legacy rows predate `ap_object_id` — their index twin is keyed by
        // the post UUID as the record key.
        if ap_object_id.is_none() {
            let synthetic = format!("at://{did}/app.bsky.feed.post/{post_uuid}");
            if !extras.contains(&synthetic) {
                extras.push(synthetic);
            }
        }
        return Ok(Some((did, rkey, extras)));
    }

    // No candidate names a repo: the caller's PDS account, legacy key chain.
    let Some(did) = sqlx::query_scalar::<_, String>(
        "SELECT did FROM pds_accounts WHERE user_id = $1",
    )
    .bind(user_id)
    .fetch_optional(db)
    .await?
    else {
        return Ok(None);
    };
    let rkey = candidates
        .first()
        .and_then(|c| c.rsplit('/').next())
        .filter(|k| !k.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| post_uuid.to_string());
    let mut extras = extras_of(&candidates);
    if ap_object_id.is_none() {
        extras.push(format!("at://{did}/app.bsky.feed.post/{post_uuid}"));
    }
    Ok(Some((did, rkey, extras)))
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
        // never have been written, e.g. non-public posts). The DID/key
        // resolve from the board chain (`ap_object_id`, then the derived
        // index, then the bridge's stored original): the record's actual
        // repo, not this user's PDS account — a dual-identity user's record
        // can live under a DID their `pds_accounts` row doesn't carry, and
        // the legacy UUID fallback silently missed it (record survives →
        // card survives → "delete fails").
        if let Some((did, rkey, extra_purges)) = resolve_record_target(
            &state.db,
            user_id,
            &post_id,
            post.ap_object_id.as_deref(),
            uuid,
        )
        .await
        .map_err(AppError::Database)?
        {
            for u in &extra_purges {
                index_purge_candidate(&mut idx_uris, &mut idx_dids, &mut idx_keys, u);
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
            // Branch-2 local-repo fallback: imported/bridged Bluesky-style
            // records may live in an `at://` URI whose DID is one of THIS
            // requester's own `pds_accounts` DIDs (Bytescape is a monolith
            // PDS — no external linked account is involved). Resolve the
            // URI's own (did, rkey) and delete locally. Hard authorization
            // gate: the URI's DID must be one of the requester's
            // pds_accounts DIDs — a foreign DID must never reach
            // `delete_record_internal` (it keeps the not-found fall-through
            // to the 404 below). Log-and-continue on Err: the same posture
            // as branch 1.
            let parsed = post_id.strip_prefix("at://").and_then(|rest| {
                let mut segs = rest.splitn(3, '/');
                let did = segs.next()?;
                let _coll = segs.next()?;
                let rkey = segs.next()?;
                if did.is_empty() || rkey.is_empty() {
                    None
                } else {
                    Some((did.to_string(), rkey.to_string()))
                }
            });
            if let Some((did, rkey)) = parsed {
                let owns: bool = sqlx::query_scalar::<_, String>(
                    "SELECT did FROM pds_accounts WHERE user_id = $1",
                )
                .bind(user_id)
                .fetch_all(&state.db)
                .await
                .map(|dids| dids.iter().any(|d| d == &did))
                .unwrap_or(false);
                if owns {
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
                    purge_derived_index(
                        &state.db,
                        user_id,
                        &[post_id.clone()],
                        &[did.clone()],
                        &[rkey.clone()],
                    )
                    .await;
                    return Ok(Json(serde_json::json!({"deleted": true, "id": post_id})));
                }
            }
        }
    }

    // Lemmy cached post delete removed — Sprint 1 (Lemmy deletion)

    // ── 3. Derived-index artifact (index-only row, no local posts row) ──
    // The row is the whole post (see `find_artifact_index_row`). Delete
    // mirrors the local-post path for whatever is left behind it: the
    // wrapped AT record (repo delete, native-first-then-linked like every
    // established record delete), the bridged AP original (bridge
    // `after_delete` → `Undo`; no-op when it was already retracted) and the
    // derived-index rows themselves. Record/bridge cleanup is best-effort
    // and log-only — the record may already be gone (a torn-down identity's
    // leftovers) — exactly the branch-1 posture ("the local delete proceeds
    // regardless").
    if let Some((uri, author_did, _author_handle)) =
        find_artifact_index_row(&state.db, user_id, &post_id).await.map_err(AppError::Database)?
    {
        let key = uri.rsplit('/').next().unwrap_or("").to_string();
        // The wrapped record's collection is the URI's penultimate segment
        // when it is an NSID (`at://…/{collection}/{rkey}` and the bridge's
        // `{actor}/objects/{collection}/{rkey}` both carry it); this endpoint
        // only ever deletes feed posts.
        let collection = match uri.split('/').rev().nth(1) {
            Some(seg) if seg.contains('.') => seg.to_string(),
            _ => "app.bsky.feed.post".to_string(),
        };

        // The wrapped AT record's repo: the stored bridged original names it
        // (`ap_activities.local_uri` = `at://{did}/{collection}/{rkey}`),
        // else the row's own DID, else the user's posting identity.
        let mut record_did: Option<String> = sqlx::query_as::<_, (String,)>(
            "SELECT local_uri FROM ap_activities \
              WHERE object_id = $1 AND local_uri LIKE 'at://%' LIMIT 1",
        )
        .bind(&uri)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten()
        .and_then(|(local_uri,)| {
            local_uri
                .strip_prefix("at://")
                .and_then(|r| r.split('/').next())
                .map(|d| d.to_string())
        })
        .or_else(|| {
            author_did
                .as_deref()
                .filter(|d| d.starts_with("did:"))
                .map(str::to_string)
        });
        if record_did.is_none()
            && let Ok(Some(at)) = crate::api::stories::at_identity_for(&state.db, user_id).await
        {
            record_did = Some(match at {
                crate::api::stories::AtId::Native(d) => d,
                crate::api::stories::AtId::Linked(a) => {
                    a.metadata["did"].as_str().map(str::to_string).unwrap_or(a.external_id)
                }
            });
        }
        if let Some(did) = &record_did {
            if !crate::api::stories::delete_author_record(&state.db, did, &collection, &key).await
            {
                tracing::info!(
                    "[delete] artifact record {did}/{collection}/{key} not deleted (already gone?) — purging the index anyway"
                );
            }
            // AP side: retract any standing bridged original (`Undo` of the
            // stored Create — the same hook the native repo delete fires).
            // The bridge's exactly-once `undone_at` mark makes the repeat
            // from `delete_author_record`'s native path a no-op, and a fully
            // torn-down artifact has nothing left to retract.
            let domain =
                std::env::var("DOMAIN").unwrap_or_else(|_| "bytescape.social".to_string());
            crate::ap::bridge::after_delete(&state.db, &domain, did, &collection, &key).await;
        }

        // Derived index: the addressed row plus twins by record key scoped to
        // the user's DIDs/actor (the same sweep as the local-post path).
        let mut idx_dids: Vec<String> = crate::api::stories::own_dids(&state.db, user_id).await;
        if let Some(d) = author_did {
            idx_dids.push(d);
        }
        purge_derived_index(&state.db, user_id, &[uri], &idx_dids, &[key]).await;

        return Ok(Json(serde_json::json!({ "deleted": true, "id": post_id })));
    }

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

    /// Derived-index-only rows ("artifact posts" — e.g. what a dual-identity
    /// account's superseded-identity teardown leaves behind: AP-object-URL
    /// rows in `appview_posts` with no `posts` row, no cross-posts, no repo
    /// record) must resolve for the AUTHOR and nobody else, in both id shapes
    /// the surfaces render: the exact AP object URL and any URI carrying the
    /// record key (the same twin rule as `find_local_post`). Regular
    /// `posts`-backed ids keep resolving to their canonical row first
    /// (regression: branch 1 still owns them).
    #[tokio::test]
    async fn find_artifact_index_row_resolves_author_rows_only() {
        let Some(pool) = connect_pool().await else { return };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("arttest_{suffix}");
        let key = format!("3nartifact{suffix}");
        let actor = format!("https://art.test/@{username}");
        let object_uri = format!("{actor}/objects/app.bsky.feed.post/{key}");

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

        // A foreign artifact with its own record key (and a foreign user to
        // ask about ours).
        let foreign_user = crate::db::users::UserRow::create_active(
            &pool, &format!("artforeign_{suffix}"), "", &pw, "pk",
        ).await.expect("create foreign user");
        let foreign_actor = format!("https://art.test/@artforeign_{suffix}");
        sqlx::query("UPDATE users SET ap_actor_id = $1 WHERE id = $2")
            .bind(&foreign_actor)
            .bind(foreign_user.id)
            .execute(&pool)
            .await
            .expect("set foreign actor");
        let foreign_key = format!("3nforeign{suffix}");
        let foreign_uri = format!("{foreign_actor}/objects/app.bsky.feed.post/{foreign_key}");

        for (uri, author, handle) in [
            (&object_uri, &actor, format!("@{username}@art.test")),
            (&foreign_uri, &foreign_actor, format!("@artforeign_{suffix}@art.test")),
        ] {
            sqlx::query(
                "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text) \
                 VALUES ($1, $2, $3, $4, 'artifact test')",
            )
            .bind(uri)
            .bind(format!("cid_{suffix}"))
            .bind(author)
            .bind(handle)
            .execute(&pool)
            .await
            .expect("insert artifact row");
        }

        // Regular post (regression): the posts row keeps resolving through
        // `find_local_post` — branch 1 runs before the artifact branch.
        let now = chrono::Utc::now();
        let regular = crate::db::posts::PostRow::create(
            &pool, user.id, "bluesky", None, Some(&format!("at://did:plc:test_{suffix}/app.bsky.feed.post/3nregular{suffix}")),
            &serde_json::json!("regular post"), "short", None, None, None, now, false, None, "public",
        ).await.expect("insert regular row");

        let find = |uid: Uuid, id: String| {
            let pool = pool.clone();
            async move { find_artifact_index_row(&pool, uid, &id).await.expect("query") }
        };

        // Exact AP object URL → the author's own row.
        assert_eq!(find(user.id, object_uri.clone()).await.map(|r| r.0), Some(object_uri.clone()));
        // Any URI carrying the record key (bsky-style twin) → the same row.
        let bsky_style = format!("https://bsky.app/profile/did:plc:x/post/{key}");
        assert_eq!(find(user.id, bsky_style).await.map(|r| r.0), Some(object_uri.clone()));
        // A foreign artifact never resolves for the author (falls to 404).
        assert!(find(user.id, foreign_uri.clone()).await.is_none());
        // …and ours never resolves for the foreign user.
        assert!(find(foreign_user.id, object_uri.clone()).await.is_none());

        // Regression: the regular post still resolves via the canonical path.
        assert_eq!(
            find_local_post(&pool, &regular.id.to_string()).await.expect("find regular").map(|p| p.id),
            Some(regular.id),
        );

        // Cleanup (best-effort).
        let _ = sqlx::query("DELETE FROM posts WHERE id = $1").bind(regular.id).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = ANY($1)")
            .bind(&[object_uri, foreign_uri][..])
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = ANY($1)")
            .bind(&[user.id, foreign_user.id][..])
            .execute(&pool)
            .await;
    }

    /// Seed the email-native PDS binding a real signup leaves behind
    /// (`pds_accounts.user_id`, migration 052). Key bytes are inert fixtures.
    async fn seed_pds_account(pool: &sqlx::PgPool, user_id: Uuid, suffix: &str) -> String {
        let did = format!("did:plc:own_{suffix}");
        sqlx::query(
            "INSERT INTO pds_accounts \
             (did, handle, signing_key_private, signing_key_public, user_id) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(&did)
        .bind(format!("native_{suffix}"))
        .bind(vec![0u8; 8])
        .bind("test-public-key")
        .bind(user_id)
        .execute(pool)
        .await
        .expect("seed pds account");
        did
    }

    /// Insert a derived-index row attributed to `handle` (the wall renders
    /// these through `identity_forms` — the bare username always matches).
    async fn insert_index_twin(
        pool: &sqlx::PgPool,
        uri: &str,
        author_did: &str,
        handle: &str,
        suffix: &str,
    ) {
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text) \
             VALUES ($1, $2, $3, $4, 'delete regression twin')",
        )
        .bind(uri)
        .bind(format!("cid_{suffix}"))
        .bind(author_did)
        .bind(handle)
        .execute(pool)
        .await
        .expect("insert index twin");
    }

    /// Handler-level regression for b6cbb3e's wrong-(did, rkey) divergence:
    /// a legacy `posts` row (no `ap_object_id`) whose derived-index twin
    /// lives under ANOTHER repo's DID — the dual-identity/bridged shape the
    /// live test instance hit (`PDS record delete failed …/uuid` WARNs, yet
    /// HTTP 200 and the card stays). The pre-chain code deleted under the
    /// caller's own PDS DID with the UUID key (record never found) and
    /// purged only `at://{own_did}/…/{uuid}`, so the twin survived and kept
    /// rendering. The board chain resolves the record's actual repo from the
    /// index twin, and the twin becomes an exact-URI purge candidate.
    #[tokio::test]
    async fn delete_resolves_record_repo_and_purges_foreign_index_twin() {
        let Some(pool) = connect_pool().await else { return };
        let Some(state) = crate::ap::testutil::test_state(&pool) else { return };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("delrepo_{suffix}");
        let pw = crate::auth::hash_password("x").expect("hash");
        let user = crate::db::users::UserRow::create_active(&pool, &username, "", &pw, "pk")
            .await
            .expect("create user");
        // The caller's own PDS binding exists — the pre-chain code used THIS
        // DID with the UUID key, which is exactly the wrong-(did, rkey) pair.
        seed_pds_account(&pool, user.id, &suffix).await;

        // Legacy row: no ap_object_id (the class b6cbb3e's uuid fallback
        // got wrong), so the record key can only come from the chain.
        let post = crate::db::posts::PostRow::create(
            &pool, user.id, "bluesky", None, None,
            &serde_json::json!("repo twin post"), "short", None, None, None,
            chrono::Utc::now(), false, None, "public",
        )
        .await
        .expect("insert post");

        // The index twin: a record parked under a DIFFERENT repo, attributed
        // to this user by handle — exactly what the profile wall renders.
        let other_did = format!("did:plc:other_{suffix}");
        let twin_uri = format!("at://{other_did}/app.bsky.feed.post/{}", post.id);
        insert_index_twin(&pool, &twin_uri, &other_did, &username, &suffix).await;

        // Delete through the real router.
        let jwt = crate::auth::create_token(user.id, &username, &state.config.jwt_secret)
            .expect("jwt");
        let app = crate::api::routes().with_state(state.clone());
        let req = axum::http::Request::builder()
            .method("DELETE")
            .uri(format!("/api/posts/{}", post.id))
            .header("authorization", format!("Bearer {jwt}"))
            .body(axum::body::Body::empty())
            .expect("delete request");
        let resp = tower::ServiceExt::oneshot(app, req).await.expect("oneshot");
        assert_eq!(resp.status().as_u16(), 200, "the local delete reports success");
        let bytes = axum::body::to_bytes(resp.into_body(), 64 * 1024).await.expect("body");
        let doc: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
        assert_eq!(doc["deleted"], serde_json::json!(true));

        // Sanity (true before AND after the fix): the local row goes.
        let posts_left = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM posts WHERE id = $1")
            .bind(post.id)
            .fetch_one(&pool)
            .await
            .expect("count posts");
        assert_eq!(posts_left, 0, "the local row is deleted");
        // THE regression: the twin under the other repo must be purged with
        // the post. Pre-chain it survived (purged only own-DID synthetic),
        // leaving the card on the wall despite HTTP 200.
        let twin_left = sqlx::query_scalar::<_, i64>("SELECT count(*) FROM appview_posts WHERE uri = $1")
            .bind(&twin_uri)
            .fetch_one(&pool)
            .await
            .expect("count twin");
        assert_eq!(
            twin_left,
            0,
            "the record's index twin under the other repo must be purged",
        );

        // Cleanup (best-effort).
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = $1").bind(&twin_uri).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM posts WHERE id = $1").bind(post.id).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM pds_accounts WHERE user_id = $1").bind(user.id).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
    }

    /// Source precedence of the board chain (`ap_object_id`, derived index,
    /// bridge's stored original, then the caller's PDS account) and the
    /// extra-purge set handed to the caller: an `at://` candidate yields
    /// BOTH halves — DID and key of the record's actual repo.
    #[tokio::test]
    async fn resolve_record_target_follows_board_chain() {
        let Some(pool) = connect_pool().await else { return };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("resolvetest_{suffix}");
        let pw = crate::auth::hash_password("x").expect("hash");
        let user = crate::db::users::UserRow::create_active(&pool, &username, "", &pw, "pk")
            .await
            .expect("create user");
        let own_did = seed_pds_account(&pool, user.id, &suffix).await;
        let now = chrono::Utc::now();

        // (1) ap_object_id first: its at:// wins DID AND key, even with a
        // derived-index twin pointing at another repo for the same record.
        let ap_key = format!("3napof{suffix}");
        let ap_uri = format!("at://did:plc:apof_{suffix}/app.bsky.feed.post/{ap_key}");
        let post_ap = crate::db::posts::PostRow::create(
            &pool, user.id, "bluesky", None, Some(&ap_uri),
            &serde_json::json!("ap-first"), "short", None, None, None, now, false, None, "public",
        )
        .await
        .expect("insert ap row");
        let art_uri = format!("at://did:plc:art_{suffix}/app.bsky.feed.post/{}", post_ap.id);
        insert_index_twin(&pool, &art_uri, &format!("did:plc:art_{suffix}"), &username, &suffix).await;

        let resolve = |id: String, ap: Option<String>, u: Uuid| {
            let pool = pool.clone();
            async move {
                resolve_record_target(&pool, user.id, &id, ap.as_deref(), u)
                    .await
                    .expect("query")
                    .expect("target")
            }
        };
        let (did, rkey, extras) =
            resolve(post_ap.id.to_string(), Some(ap_uri.clone()), post_ap.id).await;
        assert_eq!(did, format!("did:plc:apof_{suffix}"), "ap_object_id's repo wins");
        assert_eq!(rkey, ap_key, "ap_object_id's key wins");
        assert_eq!(extras, vec![art_uri.clone()], "caller purges ap_object_id; only the twin is extra");

        // (2) No ap_object_id: the derived index names the repo — DID and
        // key from its at:// URI (the pre-chain code used own DID + UUID).
        let post_art = crate::db::posts::PostRow::create(
            &pool, user.id, "bluesky", None, None,
            &serde_json::json!("index source"), "short", None, None, None, now, false, None, "public",
        )
        .await
        .expect("insert index row post");
        let art2_did = format!("did:plc:art2_{suffix}");
        let art2_uri = format!("at://{art2_did}/app.bsky.feed.post/{}", post_art.id);
        insert_index_twin(&pool, &art2_uri, &art2_did, &username, &suffix).await;

        let (did, rkey, extras) = resolve(post_art.id.to_string(), None, post_art.id).await;
        assert_eq!(did, art2_did, "the twin's repo, not the caller's PDS DID");
        assert_eq!(rkey, post_art.id.to_string(), "the twin's key");
        assert_eq!(extras, vec![art2_uri.clone()], "the twin purges by exact URI; synthetic dedups onto it");

        // (3) No ap_object_id, no index row: the bridge's stored original
        // (`ap_activities.local_uri`, scoped to this user's Creates).
        let post_act = crate::db::posts::PostRow::create(
            &pool, user.id, "bluesky", None, None,
            &serde_json::json!("bridge source"), "short", None, None, None, now, false, None, "public",
        )
        .await
        .expect("insert activity post");
        let br_did = format!("did:plc:br_{suffix}");
        let local_uri = format!("at://{br_did}/app.bsky.feed.post/{}", post_act.id);
        sqlx::query(
            "INSERT INTO ap_activities \
             (id, actor_id, activity_type, object_id, local_uri, direction, payload, user_id) \
             VALUES ($1, 'https://bridge.test/@br', 'Create', 'https://bridge.test/o', $2, 'out', '{}', $3)",
        )
        .bind(format!("https://bridge.test/acts/{suffix}"))
        .bind(&local_uri)
        .bind(user.id)
        .execute(&pool)
        .await
        .expect("seed activity");

        let (did, rkey, extras) = resolve(post_act.id.to_string(), None, post_act.id).await;
        assert_eq!(did, br_did, "the stored original's repo");
        assert_eq!(rkey, post_act.id.to_string(), "the stored original's key");
        assert_eq!(extras, vec![local_uri.clone()], "the stored original purges; synthetic dedups onto it");

        // (4) No candidate names a repo (legacy https mirror): the legacy
        // chain — mirror key tail under the caller's own PDS account.
        let legacy_key = format!("legacy{suffix}");
        let mirror_uri = format!("https://legacy.test/users/x/statuses/{legacy_key}");
        let post_leg = crate::db::posts::PostRow::create(
            &pool, user.id, "bluesky", None, Some(&mirror_uri),
            &serde_json::json!("mirror"), "short", None, None, None, now, false, None, "public",
        )
        .await
        .expect("insert mirror row");

        let (did, rkey, extras) =
            resolve(post_leg.id.to_string(), Some(mirror_uri.clone()), post_leg.id).await;
        assert_eq!(did, own_did, "falls back to the caller's PDS account");
        assert_eq!(rkey, legacy_key, "mirror key tail");
        assert!(extras.is_empty(), "ap_object_id is caller-purged; ap present → no synthetic");

        // (5) Nothing resolves and no PDS account: no target at all.
        let lonely_name = format!("resolvenone_{suffix}");
        let lonely = crate::db::users::UserRow::create_active(&pool, &lonely_name, "", &pw, "pk")
            .await
            .expect("create lonely user");
        let none = resolve_record_target(&pool, lonely.id, "unknown-id", None, Uuid::new_v4())
            .await
            .expect("query");
        assert!(none.is_none(), "no candidate + no PDS account → no target");

        // Cleanup (best-effort).
        let _ = sqlx::query("DELETE FROM posts WHERE id = ANY($1)")
            .bind(&[post_ap.id, post_art.id, post_act.id, post_leg.id][..])
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = ANY($1)")
            .bind(&[art_uri, art2_uri][..])
            .execute(&pool)
            .await;
        let _ = sqlx::query("DELETE FROM pds_accounts WHERE user_id = $1").bind(user.id).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM users WHERE id = ANY($1)")
            .bind(&[user.id, lonely.id][..])
            .execute(&pool)
            .await;
    }

    /// A PDS account seeded with a VALID secp256k1 key (the existing
    /// `seed_pds_account` uses inert bytes) so `create_record_internal` /
    /// `delete_record_internal` can actually sign commits. Public column
    /// format is irrelevant to signing (`PdsAccount::load` reads only the
    /// private bytes).
    async fn seed_pds_account_keypair(pool: &sqlx::PgPool, user_id: Uuid, suffix: &str) -> String {
        let did = format!("did:plc:b2own_{suffix}");
        let mut secret = [0x11u8; 32];
        secret[0] = u8::from_str_radix(&suffix[..2], 16).unwrap_or(0x42).max(0x01);
        sqlx::query(
            "INSERT INTO pds_accounts (did, handle, signing_key_private, signing_key_public, status, user_id) \
             VALUES ($1, $2, $3, 'test-pub', 'active', $4)",
        )
        .bind(&did)
        .bind(format!("b2_{suffix}"))
        .bind(&secret[..])
        .bind(user_id)
        .execute(pool)
        .await
        .expect("seed pds account");
        did
    }

    /// The user has no ap_actor_id, so the PDS→AP bridge skips — but the
    /// background appview consumer may index the fresh firehose op; any
    /// index row carrying this tail would let branch 3 resolve and mask
    /// the fallback under test.
    async fn drop_index_tail(pool: &sqlx::PgPool, rkey: &str) {
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri LIKE '%' || $1")
            .bind(rkey)
            .execute(pool)
            .await;
    }

    /// Seed a real feed-post record in the user's native repo.
    async fn seed_repo_record(pool: &sqlx::PgPool, did: &str, rkey: &str, text: &str) {
        let record = serde_json::json!({
            "$type": "app.bsky.feed.post",
            "text": text,
            "createdAt": "2026-11-21T12:00:00Z",
        });
        crate::pds::create_record_internal(pool, did, "app.bsky.feed.post", Some(rkey), &record, Some("bytescape.test"), true)
            .await
            .expect("seed record");
        drop_index_tail(pool, rkey).await;
    }

    async fn count_ops(pool: &sqlx::PgPool, did: &str, action: &str, path: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM pds_firehose_seq \
             WHERE did = $1 AND ops @> jsonb_build_array(jsonb_build_object('action', $2, 'path', $3))",
        )
        .bind(did)
        .bind(action)
        .bind(path)
        .fetch_one(pool)
        .await
        .expect("count firehose ops")
    }

    /// Branch-2 regression (the real profile-wall failure class): a native
    /// user with NO bluesky linked account deletes an `at://`-keyed post
    /// whose record lives in their OWN repo. Old code logged
    /// `No Bluesky linked account found`, fell through to the artifact
    /// branch, found nothing (no index row) and 404'd — the card stayed.
    /// The local-repo fallback must resolve (did, rkey) from the URI itself,
    /// gated on the requester owning the URI's DID, delete the record, purge
    /// the index and answer 200.
    #[tokio::test]
    async fn branch2_local_repo_fallback_deletes_own_at_record() {
        let Some(pool) = connect_pool().await else { return };
        let Some(state) = crate::ap::testutil::test_state(&pool) else { return };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("b2own_{suffix}");
        let pw = crate::auth::hash_password("x").expect("hash");
        let user = crate::db::users::UserRow::create_active(&pool, &username, "", &pw, "pk")
            .await
            .expect("create user");
        let own_did = seed_pds_account_keypair(&pool, user.id, &suffix).await;
        let rkey = format!("3nb2{suffix}");
        seed_repo_record(&pool, &own_did, &rkey, "branch 2 local fallback").await;
        let at_uri = format!("at://{own_did}/app.bsky.feed.post/{rkey}");
        let path = format!("app.bsky.feed.post/{rkey}");
        // Re-purge right before the request: the consumer may have indexed
        // the fresh create op by now; branch 3 must not find it.
        drop_index_tail(&pool, &rkey).await;

        let jwt = crate::auth::create_token(user.id, &username, &state.config.jwt_secret).expect("jwt");
        let app = crate::api::routes().with_state(state.clone());
        let req = axum::http::Request::builder()
            .method("DELETE")
            .uri(format!("/api/posts/{at_uri}"))
            .header("authorization", format!("Bearer {jwt}"))
            .body(axum::body::Body::empty())
            .expect("delete request");
        let resp = tower::ServiceExt::oneshot(app, req).await.expect("oneshot");

        // Pre-fix this is 404 (branch 2 falls through, branch 3 finds no
        // index row); post-fix the fallback answers 200 with deleted:true.
        assert_eq!(resp.status().as_u16(), 200, "the local-repo delete reports success");
        let bytes = axum::body::to_bytes(resp.into_body(), 64 * 1024).await.expect("body");
        let doc: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
        assert_eq!(doc["deleted"], serde_json::json!(true));

        // The repo record is really gone: the delete commit landed.
        assert_eq!(
            count_ops(&pool, &own_did, "delete", &path).await,
            1,
            "the record is deleted from the repo",
        );
        // Sanity: the seeded create op is still in the log (nothing was
        // purged beyond this record).
        assert_eq!(
            count_ops(&pool, &own_did, "create", &path).await,
            1,
            "the record was seeded",
        );

        // Cleanup (best-effort).
        for table in ["pds_firehose_seq", "pds_indexed_records", "pds_repo_roots"] {
            let _ = sqlx::query(&format!("DELETE FROM {table} WHERE did = $1"))
                .bind(&own_did)
                .execute(&pool)
                .await;
        }
        let _ = sqlx::query("DELETE FROM pds_accounts WHERE user_id = $1").bind(user.id).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
    }

    /// Authorization guard on the same fallback: the URI names a FOREIGN DID
    /// (same rkey, worst case for an ungated fallback — the user owns a
    /// record under their own DID with that exact key). The fallback must
    /// NOT fire: no delete op, no 200 — the request keeps the not-found
    /// fall-through (404), and the user's own record survives.
    #[tokio::test]
    async fn branch2_local_repo_fallback_refuses_foreign_did() {
        let Some(pool) = connect_pool().await else { return };
        let Some(state) = crate::ap::testutil::test_state(&pool) else { return };

        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("b2for_{suffix}");
        let pw = crate::auth::hash_password("x").expect("hash");
        let user = crate::db::users::UserRow::create_active(&pool, &username, "", &pw, "pk")
            .await
            .expect("create user");
        let own_did = seed_pds_account_keypair(&pool, user.id, &suffix).await;
        let rkey = format!("3nb2f{suffix}");
        seed_repo_record(&pool, &own_did, &rkey, "own record, same key").await;
        let foreign_uri = format!("at://did:plc:b2foreign_{suffix}/app.bsky.feed.post/{rkey}");
        drop_index_tail(&pool, &rkey).await;

        let jwt = crate::auth::create_token(user.id, &username, &state.config.jwt_secret).expect("jwt");
        let app = crate::api::routes().with_state(state.clone());
        let req = axum::http::Request::builder()
            .method("DELETE")
            .uri(format!("/api/posts/{foreign_uri}"))
            .header("authorization", format!("Bearer {jwt}"))
            .body(axum::body::Body::empty())
            .expect("delete request");
        let resp = tower::ServiceExt::oneshot(app, req).await.expect("oneshot");

        // Ungated impl: an own-DID fallback would delete the same-key record.
        assert_eq!(resp.status().as_u16(), 404, "foreign DID keeps not-found semantics");
        let path = format!("app.bsky.feed.post/{rkey}");
        assert_eq!(
            count_ops(&pool, &own_did, "delete", &path).await,
            0,
            "the own-DID record with the same key must not be deleted",
        );
        assert_eq!(
            count_ops(&pool, &own_did, "create", &path).await,
            1,
            "the seeded own record still exists",
        );

        // Cleanup (best-effort).
        for table in ["pds_firehose_seq", "pds_indexed_records", "pds_repo_roots"] {
            let _ = sqlx::query(&format!("DELETE FROM {table} WHERE did = $1"))
                .bind(&own_did)
                .execute(&pool)
                .await;
        }
        let _ = sqlx::query("DELETE FROM pds_accounts WHERE user_id = $1").bind(user.id).execute(&pool).await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1").bind(user.id).execute(&pool).await;
    }
}
