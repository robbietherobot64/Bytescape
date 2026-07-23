use axum::{extract::{Path, State}, http::HeaderMap, Json};
use uuid::Uuid;

use crate::db;
use crate::error::AppError;
use crate::oauth;
use crate::AppState;
use crate::activitypub::activities;

use super::extract_user_id;

/// Resolve the PDS URL from a DID by querying the PLC directory or did:web document.
/// Falls back to `fallback_pds` if resolution fails.
async fn resolve_pds_from_did(http: &reqwest::Client, did: &str, fallback_pds: &str) -> String {
    if did.starts_with("did:plc:") {
        let url = format!("https://plc.directory/{}", did);
        match http.get(&url).send().await {
            Ok(resp) => {
                if let Ok(doc) = resp.json::<serde_json::Value>().await {
                    if let Some(services) = doc["service"].as_array() {
                        for svc in services {
                            if let Some(id) = svc["id"].as_str() {
                                if id.contains("#atproto_pds") {
                                    if let Some(endpoint) = svc["serviceEndpoint"].as_str() {
                                        tracing::info!("[bluesky_delete] Resolved PDS from PLC directory: {}", endpoint);
                                        return endpoint.to_string();
                                    }
                                }
                            }
                        }
                    }
                }
                tracing::warn!("[bluesky_delete] PLC directory returned no PDS for {}, falling back to {}", did, fallback_pds);
            }
            Err(e) => {
                tracing::warn!("[bluesky_delete] Failed to fetch PLC directory for {}: {}, falling back to {}", did, e, fallback_pds);
            }
        }
    } else if did.starts_with("did:web:") {
        let domain = did.strip_prefix("did:web:").unwrap_or("");
        let url = format!("https://{}/.well-known/did.json", domain);
        match http.get(&url).send().await {
            Ok(resp) => {
                if let Ok(doc) = resp.json::<serde_json::Value>().await {
                    if let Some(services) = doc["service"].as_array() {
                        for svc in services {
                            if let Some(id) = svc["id"].as_str() {
                                if id.contains("#atproto_pds") {
                                    if let Some(endpoint) = svc["serviceEndpoint"].as_str() {
                                        tracing::info!("[bluesky_delete] Resolved PDS from did:web: {}", endpoint);
                                        return endpoint.to_string();
                                    }
                                }
                            }
                        }
                    }
                }
                tracing::warn!("[bluesky_delete] did:web: document returned no PDS for {}, falling back to {}", did, fallback_pds);
            }
            Err(e) => {
                tracing::warn!("[bluesky_delete] Failed to fetch did:web: document for {}: {}, falling back to {}", did, e, fallback_pds);
            }
        }
    }
    fallback_pds.to_string()
}

// ---------------------------------------------------------------------------
// DELETE /api/posts/{id} — delete own post
// ---------------------------------------------------------------------------

pub(super) async fn delete_post_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(post_id): Path<String>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let http = reqwest::Client::new();

    // ── 1. Local Bytescape post (UUID) ───────────────────────────────────
    if let Ok(uuid) = Uuid::parse_str(&post_id) {
        let row = sqlx::query_as::<_, db::posts::PostRow>("SELECT * FROM posts WHERE id = $1")
            .bind(uuid)
            .fetch_optional(&state.db)
            .await
            .map_err(AppError::Database)?;

        if let Some(post) = row {
            if post.user_id != user_id {
                return Err(AppError::Auth("Cannot delete another user's post".into()));
            }

            // ── Load posting identities (A4-T13) ──
            let posting_identities = db::posting_identities::PostingIdentityRow::find_by_user(&state.db, user_id)
                .await
                .unwrap_or_default();
            let at_identity = posting_identities.iter().find(|pi| pi.protocol == "atproto");
            let ap_identity = posting_identities.iter().find(|pi| pi.protocol == "activitypub");

            let cross_posts = db::cross_posts::CrossPostRow::find_by_post(&state.db, uuid).await.unwrap_or_default();
            let accounts = db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await.unwrap_or_default();
            let mut errors: Vec<String> = Vec::new();

            // Federate delete to each external platform
            // A4-T13: Match cross_posts to the correct linked account by platform + external_handle
            for cp in &cross_posts {
                match cp.platform.as_str() {
                    "mastodon" => {
                        // Match by provider + external_handle (e.g., @user@instance)
                        let acct = accounts.iter().find(|a| {
                            if a.provider != "mastodon" { return false; }
                            let instance = a.metadata["instance"].as_str().unwrap_or("mastodon.social");
                            let expected_handle = format!("@{}@{}", a.external_username, instance);
                            cp.external_handle.as_deref() == Some(&expected_handle)
                        }).or_else(|| accounts.iter().find(|a| a.provider == "mastodon")); // fallback to first mastodon account
                        if let Some(acct) = acct {
                            let instance = acct.metadata["instance"].as_str().unwrap_or("mastodon.social");
                            let status_id = cp.external_id.as_deref()
                                .or_else(|| cp.external_url.rsplit('/').next())
                                .unwrap_or("");
                            tracing::info!("[mastodon_delete] status_id='{}' instance='{}' external_url='{}'", status_id, instance, cp.external_url);
                            if status_id.is_empty() {
                                tracing::error!("[mastodon_delete] Empty status_id for cross_post external_url={}", cp.external_url);
                            } else {
                                let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
                                if let Err(e) = client.delete_status(status_id).await {
                                    tracing::error!("[mastodon_delete] Failed to delete Mastodon post {}: {}", cp.external_url, e);
                                    errors.push(format!("Mastodon: {}", e));
                                }
                            }
                        }
                    }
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
                                if let Err(e) = oauth::bluesky::delete_record(&http, &pds_url, &acct.access_token, did, "app.bsky.feed.post", rkey).await {
                                    tracing::error!("Failed to delete Bluesky post {}: {}", cp.external_url, e);
                                    errors.push(format!("Bluesky: {}", e));
                                }
                            }
                        }
                    }
                    "lemmy" => {
                        if let Some(acct) = accounts.iter().find(|a| a.provider == "lemmy") {
                            let instance = acct.metadata["instance"].as_str().unwrap_or("");
                            let jwt = &acct.access_token;
                            let lemmy_post_id: i64 = cp.external_id.as_deref()
                                .unwrap_or("")
                                .parse()
                                .or_else(|_| cp.external_url.rsplit('/').next().unwrap_or("").parse())
                                .unwrap_or(0);
                            if lemmy_post_id > 0 && !instance.is_empty() {
                                if let Err(e) = oauth::lemmy::delete_post(&http, instance, jwt, lemmy_post_id).await {
                                    tracing::error!("Failed to delete Lemmy post {}: {}", cp.external_url, e);
                                    errors.push(format!("Lemmy: {}", e));
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }

            if !errors.is_empty() {
                return Ok(Json(serde_json::json!({
                    "deleted": false,
                    "errors": errors,
                })));
            }

            // A4-T13: When AP identity is 'linked', skip AP Delete activity
            // The external Mastodon handles its own federation via its own delete
            let ap_is_linked = ap_identity
                .filter(|pi| pi.identity_type == "linked")
                .is_some();

            // Enqueue ActivityPub Delete for public posts (only when AP identity is 'bytescape')
            if post.visibility == "public" && !ap_is_linked {
                let domain = &state.config.domain;
                let user_row = db::users::UserRow::find_by_id(&state.db, user_id).await?;
                if let Some(u) = &user_row {
                    let actor_url = format!("https://{}/@{}", domain, u.username);
                    let object_url = format!("{}/notes/{}", actor_url, post.id);
                    let delete_activity = activities::delete(&actor_url, &object_url);
                    let activity_json = serde_json::to_value(&delete_activity).unwrap_or_default();

                    if let Ok(inboxes) = db::followers::FollowerRow::inboxes_for_user(&state.db, user_id).await {
                        for inbox_url in inboxes {
                            if let Err(e) = db::delivery::DeliveryRow::enqueue(&state.db, user_id, &activity_json, &inbox_url).await {
                                tracing::warn!("Failed to enqueue Delete delivery to {}: {}", inbox_url, e);
                            }
                        }
                    }
                }
            } else if ap_is_linked {
                tracing::info!("[ap_linked] AP identity is linked, skipping AP Delete activity");
            }

            let _ = db::cross_posts::CrossPostRow::delete_by_post(&state.db, uuid).await;

            sqlx::query("DELETE FROM posts WHERE id = $1")
                .bind(uuid)
                .execute(&state.db)
                .await
                .map_err(AppError::Database)?;

            return Ok(Json(serde_json::json!({"deleted": true, "id": uuid.to_string()})));
        }
    }

    // ── 2. Bluesky cached post (at:// URI) ───────────────────────────────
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
                if let Err(e) = oauth::bluesky::delete_record(&http, &pds_url, &acct.access_token, did, "app.bsky.feed.post", rkey).await {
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

    // ── 3. Mastodon cached post (numeric ID) ─────────────────────────────
    if post_id.chars().all(|c| c.is_ascii_digit()) && !post_id.is_empty() {
        tracing::info!("[delete] Attempting Mastodon cached post delete: {}", post_id);
        let accounts = db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await.unwrap_or_default();
        if let Some(acct) = accounts.iter().find(|a| a.provider == "mastodon") {
            let instance = acct.metadata["instance"].as_str().unwrap_or("mastodon.social");
            tracing::info!("[delete] Mastodon instance={}, status_id={}", instance, post_id);
            let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
            if let Err(e) = client.delete_status(&post_id).await {
                tracing::error!("[delete] Mastodon delete_status failed for {}: {}", post_id, e);
                return Ok(Json(serde_json::json!({
                    "deleted": false,
                    "errors": [format!("Mastodon: {}", e)],
                })));
            }
            tracing::info!("[delete] Mastodon delete_status succeeded for {}", post_id);
            // Delete from cached_posts
            let _ = sqlx::query("DELETE FROM cached_posts WHERE user_id = $1 AND source = 'mastodon' AND external_id = $2")
                .bind(user_id)
                .bind(&post_id)
                .execute(&state.db)
                .await;
            return Ok(Json(serde_json::json!({"deleted": true, "id": post_id})));
        } else {
            tracing::error!("[delete] No Mastodon linked account found for user {}", user_id);
        }
    }

    // ── 4. Lemmy cached post (lemmy: prefix) ─────────────────────────────
    if let Some(lemmy_id_str) = post_id.strip_prefix("lemmy:") {
        if let Ok(lemmy_post_id) = lemmy_id_str.parse::<i64>() {
            let accounts = db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id).await.unwrap_or_default();
            if let Some(acct) = accounts.iter().find(|a| a.provider == "lemmy") {
                let instance = acct.metadata["instance"].as_str().unwrap_or("");
                if !instance.is_empty() {
                    if let Err(e) = oauth::lemmy::delete_post(&http, instance, &acct.access_token, lemmy_post_id).await {
                        tracing::error!("Failed to delete cached Lemmy post {}: {}", post_id, e);
                        return Ok(Json(serde_json::json!({
                            "deleted": false,
                            "errors": [format!("Lemmy: {}", e)],
                        })));
                    }
                    // Delete from cached_posts
                    let _ = sqlx::query("DELETE FROM cached_posts WHERE user_id = $1 AND source LIKE 'lemmy%' AND external_id = $2")
                        .bind(user_id)
                        .bind(lemmy_id_str)
                        .execute(&state.db)
                        .await;
                    return Ok(Json(serde_json::json!({"deleted": true, "id": post_id})));
                }
            }
        }
    }

    Err(AppError::NotFound("Post not found".into()))
}
