use axum::{extract::State, http::HeaderMap, Json};
use serde::{Deserialize, Serialize};

use crate::db;
use crate::error::AppError;
use crate::oauth;
use crate::AppState;

use super::CrossPostResult;
use super::extract_user_id;

// ---------------------------------------------------------------------------
// POST /api/posts/repost — Reshare an imported post as a new Bytescape post
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct RepostRequest {
    post_id: String,
    #[allow(dead_code)]
    source: Option<String>,
    #[allow(dead_code)]
    url: Option<String>,
    comment: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct RepostResponse {
    ok: bool,
    post_id: String,
    message: String,
}

/// Reshare an `appview_posts` original — regular AT feed posts
/// (`at://…app.bsky.feed.post`) and AP/group posts (`https://…`). The story
/// branch above only covers stories/statuses; everything else in
/// `appview_posts` reshares here as a quote of the original, mirroring the
/// story path (PDS record + appview upsert + the original's repost count).
async fn reshare_appview_original(
    state: &AppState,
    user_id: uuid::Uuid,
    req: &RepostRequest,
) -> Result<Json<RepostResponse>, AppError> {
    let (author_did, original_text): (String, Option<String>) = sqlx::query_as(
        "SELECT author_did, text FROM appview_posts WHERE uri = $1",
    )
    .bind(&req.post_id)
    .fetch_optional(&state.db)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| AppError::NotFound("Post not found".into()))?;
    let _ = author_did;

    let original_text = original_text.unwrap_or_default();
    let user_comment = req.comment.as_deref().unwrap_or("").trim();
    let repost_text = if user_comment.is_empty() {
        if original_text.is_empty() {
            "Reshared".to_string()
        } else {
            format!("Reshared\n\n{}", original_text)
        }
    } else if original_text.is_empty() {
        user_comment.to_string()
    } else {
        format!("{}\n\n{}", user_comment, original_text)
    };
    let repost_text = cap_reshare_text(repost_text);

    // Write a real AT post quoting the original (mirrors the story path).
    let id = crate::api::stories::at_identity_for(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("no AT identity linked to this account".into()))?;
    let did = match &id {
        crate::api::stories::AtId::Native(d) => d.clone(),
        crate::api::stories::AtId::Linked(a) => a.external_id.clone(),
    };
    let now = chrono::Utc::now();
    let record = serde_json::json!({
        "$type": "app.bsky.feed.post",
        "text": repost_text,
        "createdAt": now.to_rfc3339(),
    });
    let rkey = {
        use rsky_common::tid::Ticker;
        Ticker::new().next(None).0
    };
    crate::api::stories::write_record(&state.db, state, &id, "app.bsky.feed.post", &rkey, &record, false)
        .await?;
    let uri = format!("at://{}/app.bsky.feed.post/{}", did, rkey);
    let embeds = serde_json::json!([{"type": "quote", "uri": req.post_id}]);
    crate::appview::consumer::upsert_appview_post(
        &state.db,
        &uri,
        &crate::api::stories::record_cid(&record),
        &did,
        &repost_text,
        None,
        Some(&embeds),
        now,
    )
    .await?;
    crate::appview::consumer::bump_interaction_count(
        &state.db,
        &req.post_id,
        crate::appview::consumer::CountKind::Repost,
    )
    .await;
    Ok(Json(RepostResponse {
        ok: true,
        message: "Reshared".into(),
        post_id: uri,
    }))
}

pub(super) async fn repost_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RepostRequest>,
) -> Result<Json<RepostResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    // Story/status reshare: quote-post embedding the record so the reshare
    // rides every feed path; the consumer counts it as the record's repost.
    if req.post_id.starts_with("at://") {
        let story_uri = req.post_id.clone();
        let mut row: Option<(String, String)> = sqlx::query_as(
            "SELECT author_did, cid FROM appview_stories WHERE uri = $1",
        )
        .bind(&story_uri)
        .fetch_optional(&state.db)
        .await
        .map_err(AppError::Database)?;
        if row.is_none() && story_uri.contains("/app.bsky.actor.status/") {
            // Status cards are self-keyed — `appview_status.author_did` is the
            // PRIMARY KEY — so this author-keyed lookup is only sound for real
            // status records (`at://<did>/app.bsky.actor.status/self`). Without
            // the collection check ANY post by a status-card author matched
            // here, landed in the story branch below, and the user's comment
            // was silently dropped. Regular feed posts by such an author fall
            // through to `reshare_appview_original`.
            let author = story_uri
                .strip_prefix("at://")
                .and_then(|s| s.split('/').next())
                .unwrap_or("");
            row = sqlx::query_as(
                "SELECT author_did, cid FROM appview_status WHERE author_did = $1",
            )
            .bind(author)
            .fetch_optional(&state.db)
            .await
            .map_err(AppError::Database)?;
        }
        let (author_did, story_cid) = match row {
            Some(r) => r,
            // Not a story/status — a regular AT feed post. Fall through to the
            // appview_posts reshare path (covers AT feed posts + AP/group posts).
            None => return reshare_appview_original(&state, user_id, &req).await,
        };
        // Feed queries filter empty-text posts; carry the story's text like
        // post reshares preserve content (fallback label for text-less cards).
        let story_text: Option<String> = sqlx::query_scalar(
            "SELECT COALESCE((SELECT text FROM appview_stories WHERE uri = $1),
                             (SELECT status FROM appview_status WHERE author_did = $2))",
        )
        .bind(&story_uri)
        .bind(&author_did)
        .fetch_optional(&state.db)
        .await
        .map_err(AppError::Database)?
        .flatten();
        let post_text = story_text
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| "Reshared a story".to_string());
        let id = crate::api::stories::at_identity_for(&state.db, user_id)
            .await?
            .ok_or_else(|| AppError::BadRequest("no AT identity linked to this account".into()))?;
        let did = match &id {
            crate::api::stories::AtId::Native(d) => d.clone(),
            crate::api::stories::AtId::Linked(a) => a.external_id.clone(),
        };
        let now = chrono::Utc::now();
        let record = serde_json::json!({
            "$type": "app.bsky.feed.post",
            "text": post_text,
            "createdAt": now.to_rfc3339(),
            "embed": {
                "$type": "app.bsky.embed.record",
                "record": {"uri": story_uri, "cid": story_cid}
            },
        });
        let rkey = {
            use rsky_common::tid::Ticker;
            Ticker::new().next(None).0
        };
        crate::api::stories::write_record(
            &state.db, &state, &id, "app.bsky.feed.post", &rkey, &record, false,
        )
        .await?;
        let uri = format!("at://{}/app.bsky.feed.post/{}", did, rkey);
        let embeds = serde_json::json!([{"type": "quote", "uri": story_uri}]);
        crate::appview::consumer::upsert_appview_post(
            &state.db,
            &uri,
            &crate::api::stories::record_cid(&record),
            &did,
            &post_text,
            None,
            Some(&embeds),
            now,
        )
        .await?;
        crate::appview::consumer::bump_interaction_count(
            &state.db,
            &story_uri,
            crate::appview::consumer::CountKind::Repost,
        )
        .await;
        let _ = author_did;
        return Ok(Json(RepostResponse {
            ok: true,
            message: "Story reshared".into(),
            post_id: uri,
        }));
    }

    // AP/group posts (`https://…`) — reshare via the appview_posts path.
    if req.post_id.starts_with("https://") {
        return reshare_appview_original(&state, user_id, &req).await;
    }

    // Fetch the original post
    let original = sqlx::query_as::<_, db::posts::PostRow>(
        "SELECT * FROM posts WHERE id = $1"
    )
    .bind(uuid::Uuid::parse_str(&req.post_id).map_err(|_| AppError::BadRequest("Invalid post ID".into()))?)
    .fetch_optional(&state.db)
    .await
    .map_err(AppError::Database)?
    .ok_or_else(|| AppError::NotFound("Post not found".into()))?;

    // Get user info
    let user = db::users::UserRow::find_by_id(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".into()))?;

    // Build repost content — preserve original content and media
    let original_content = original.content.clone();
    let original_source = original.source.clone();
    let original_date = original.created_at.format("%B %d, %Y").to_string();

    // Build optional user comment
    let user_comment = req.comment.as_deref().unwrap_or("").trim();

    // Add attribution header to the reposted content
    let attribution = format!("Originally posted on {} on {}", capitalize(&original_source), original_date);
    let original_text = original_content["text"].as_str().unwrap_or("");

    let repost_text = if user_comment.is_empty() {
        if original_text.is_empty() {
            attribution
        } else {
            format!("{}\n\n{}", attribution, original_text)
        }
    } else {
        if original_text.is_empty() {
            format!("{}\n\n{}", user_comment, attribution)
        } else {
            format!("{}\n\n{}\n\n{}", user_comment, attribution, original_text)
        }
    };

    // The stored copy keeps the full text: `posts.content` is unbounded jsonb
    // and the web card clamps long bodies behind a "More" toggle. The
    // 300-grapheme cap is an outbound AT/Bluesky constraint
    // (app.bsky.feed.post lexicon maxGraphemes), applied only below.
    let outbound_text = cap_reshare_text(repost_text.clone());

    // Build content JSON with original media
    let content_json = serde_json::json!({
        "text": repost_text,
        "mentions": [],
        "hashtags": [],
        "links": original_content["links"].as_array().cloned().unwrap_or_default(),
        "media_urls": original_content["media_urls"].as_array().cloned().unwrap_or_default(),
    });

    // Create the repost as a new Bytescape post
    let post = db::posts::PostRow::create(
        &state.db,
        user_id,
        "bytescape",
        None,
        None,
        &content_json,
        "short",
        None,
        Some(original.id),
        None,
        chrono::Utc::now(),
        false,
        None,
        "public",
    )
    .await?;

    let http = reqwest::Client::new();

    // ── Cross-post/error accumulators ──
    let mut cross_posts: Vec<CrossPostResult> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    // ── A4-T14d: Load posting identities ──
    let posting_identities = db::posting_identities::PostingIdentityRow::find_by_user(&state.db, user_id)
        .await
        .unwrap_or_default();
    let at_identity = posting_identities.iter().find(|pi| pi.protocol == "atproto");

    // ── A4-T14a: AT Protocol path — PDS write or external Bluesky post ──
    let at_is_bytescape = at_identity.map_or(true, |pi| pi.identity_type == "bytescape");

    if at_is_bytescape {
        // identity_type = 'bytescape' → existing PDS write path
        // createRecord triggers firehose → AP bridge → AP delivery
        let pds_account = sqlx::query_as::<_, (String,)>(
            "SELECT did FROM pds_accounts WHERE user_id = $1"
        )
        .bind(user_id)
        .fetch_optional(&state.db)
        .await
        .ok()
        .flatten();

        if let Some((did,)) = pds_account {
            let record = serde_json::json!({
                "$type": "app.bsky.feed.post",
                "text": &outbound_text,
                "createdAt": chrono::Utc::now().to_rfc3339(),
            });

            // `app.bsky.feed.post` is a `"key": "tid"` lexicon — UUID rkeys
            // are out-of-spec and the AppView discards such records (the
            // share-with-comment path above already uses TIDs).
            let rkey = {
                use rsky_common::tid::Ticker;
                Ticker::new().next(None).0
            };
            match crate::pds::create_record_internal(
                &state.db, &did, "app.bsky.feed.post", Some(&rkey), &record, Some(&state.config.domain), false,
            ).await {
                Ok((uri, cid, _rev)) => {
                    tracing::info!("PDS createRecord (repost): {} (cid={})", uri, cid);
                    let _ = sqlx::query("UPDATE posts SET ap_object_id = $1 WHERE id = $2")
                        .bind(&uri)
                        .bind(post.id)
                        .execute(&state.db)
                        .await;
                }
                Err(e) => {
                    tracing::warn!("PDS createRecord failed for repost (still stored in DB): {}", e);
                }
            }
        }
    } else if at_identity.is_some() {
        // A4-T14b: identity_type = 'linked' → post to external PDS via linked account's OAuth+DPoP
        tracing::info!("[bluesky_linked_repost] AT identity is linked, posting repost to external PDS");
        if let Some(linked_id) = at_identity.unwrap().linked_account_id {
            if let Ok(Some(acct)) = db::accounts::LinkedAccountRow::find_by_id(&state.db, linked_id).await {
                let pds = crate::oauth::bluesky::get_pds_url(&acct.metadata);
                let did = acct.metadata["did"].as_str().unwrap_or(&acct.external_id);

                // Validate token freshness before posting
                let access_token = if let Some(expires_at) = acct.token_expires_at {
                    if chrono::Utc::now() >= expires_at {
                        tracing::info!("[bluesky_linked_repost] Token expired at {}, attempting refresh", expires_at);
                        match oauth::bluesky::refresh_session(&http, &state.db, &acct).await {
                            Ok(new_token) => {
                                tracing::info!("[bluesky_linked_repost] Token refreshed successfully");
                                Some(new_token)
                            }
                            Err(e) => {
                                tracing::error!("[bluesky_linked_repost] Token refresh failed: {}", e);
                                let msg = if acct.refresh_token.is_none() {
                                    "Bluesky token expired and no refresh token available. Please re-link your account.".to_string()
                                } else {
                                    format!("Bluesky token refresh failed: {}. Please re-link your account.", e)
                                };
                                errors.push(msg);
                                cross_posts.push(CrossPostResult {
                                    platform: "bluesky".into(),
                                    ok: false,
                                    url: None,
                                    error: Some("Token expired, re-link required".into()),
                                });
                                None
                            }
                        }
                    } else {
                        Some(acct.access_token.clone())
                    }
                } else {
                    if acct.refresh_token.is_none() {
                        tracing::warn!("[bluesky_linked_repost] No token_expires_at and no refresh_token — legacy account");
                    }
                    Some(acct.access_token.clone())
                };

                if let Some(access_token) = access_token {
                    let media_urls: Vec<String> = content_json["media_urls"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect();

                    let create_result = if let Some(dpop_hex) = &acct.dpop_private_key {
                        if !dpop_hex.is_empty() {
                            match hex::decode(dpop_hex) {
                                Ok(dpop_seed) => {
                                    match oauth::bluesky::BlueskyApiClient::new(&access_token, &dpop_seed, &pds) {
                                        Ok(client) => client.create_record(did, &outbound_text, &media_urls, None).await,
                                        Err(e) => Err(format!("Failed to create Bluesky client: {}", e)),
                                    }
                                }
                                Err(e) => Err(format!("Failed to decode DPoP key: {}", e)),
                            }
                        } else {
                            oauth::bluesky::create_post(&state.db, &acct, &outbound_text, &media_urls, None).await
                        }
                    } else {
                        oauth::bluesky::create_post(&state.db, &acct, &outbound_text, &media_urls, None).await
                    };

                    match create_result {
                        Ok(uri) => {
                            let external_handle = format!("@{}", acct.external_username);
                            if let Err(e) = db::cross_posts::CrossPostRow::create(&state.db, post.id, user_id, "bluesky", &uri, Some(&uri), Some(&external_handle)).await {
                                tracing::error!("[bluesky_linked_repost] Failed to store cross_post: {}", e);
                            }
                            cross_posts.push(CrossPostResult {
                                platform: "bluesky".into(),
                                ok: true,
                                url: Some(uri),
                                error: None,
                            });
                        }
                        Err(e) => {
                            tracing::error!("[bluesky_linked_repost] External PDS repost failed: {}", e);
                            errors.push(format!("Bluesky: {}", e));
                            cross_posts.push(CrossPostResult {
                                platform: "bluesky".into(),
                                ok: false,
                                url: None,
                                error: Some(e),
                            });
                        }
                    }
                }
            } else {
                tracing::warn!("[bluesky_linked_repost] Linked account {} not found", linked_id);
            }
        }
    }

    // AP federation repost removed — Sprint 1 (AP subtraction)

    Ok(Json(RepostResponse {
        ok: true,
        post_id: post.id.to_string(),
        message: "Reshared!".to_string(),
    }))
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Cap reshared text at ~300 chars on a CHAR boundary. The previous inline
/// `&text[..297]` byte-slice panicked on multibyte text (e.g. Japanese group
/// posts — "byte index 297 is not a char boundary"), surfacing as HTTP 502 so
/// repost/share silently did nothing (owner bug). Truncating by whole chars
/// never splits a UTF-8 character.
fn cap_reshare_text(text: String) -> String {
    const CAP: usize = 300;
    if text.chars().count() > CAP {
        let mut t: String = text.chars().take(CAP.saturating_sub(3)).collect();
        t.push_str("...");
        t
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use axum::{extract::State, http::HeaderMap, Json};
    use serde_json::json;

    use super::{cap_reshare_text, repost_handler, RepostRequest, RepostResponse};

    struct Harness {
        pool: sqlx::PgPool,
        state: crate::AppState,
        user: crate::db::users::UserRow,
        username: String,
        did: String,
        token: String,
    }

    async fn connect_pool() -> Option<sqlx::PgPool> {
        if std::env::var("DATABASE_URL").is_err() {
            let _ = dotenvy::dotenv();
        }
        let url = std::env::var("DATABASE_URL").ok()?;
        Some(sqlx::PgPool::connect(&url).await.expect("db connect"))
    }

    /// Resharer user + native PDS identity + app state + bearer token.
    async fn setup() -> Option<Harness> {
        let pool = connect_pool().await?;
        let Ok(mut config) = crate::config::AppConfig::from_env() else {
            eprintln!("config incomplete — skipping repost DB test");
            return None;
        };
        // Block any real PLC/network identity minting if a path tries.
        config.plc_directory = "http://127.0.0.1:9".to_string();
        let state = crate::AppState {
            config: std::sync::Arc::new(config),
            db: pool.clone(),
            og_cache: Default::default(),
        };
        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let username = format!("rptest_{suffix}");
        let did = format!("did:plc:rptest{suffix}");
        let user = crate::db::users::UserRow::create_active(&pool, &username, "", "x", "x")
            .await
            .expect("create user");
        // Seeded identity (minting is a network write): 32-byte secp256k1 key.
        sqlx::query(
            "INSERT INTO pds_accounts (did, handle, signing_key_private, signing_key_public, status, user_id) \
             VALUES ($1, $2, $3, 'rptest-pub', 'active', $4)",
        )
        .bind(&did)
        .bind(&username)
        .bind([0x11u8; 32].as_slice())
        .bind(user.id)
        .execute(&pool)
        .await
        .expect("pds account");
        let token = crate::auth::create_token(user.id, &username, &state.config.jwt_secret)
            .expect("jwt");
        Some(Harness { pool, state, user, username, did, token })
    }

    async fn call_repost(h: &Harness, post_id: &str, comment: Option<&str>) -> RepostResponse {
        let mut headers = HeaderMap::new();
        headers.insert(
            "authorization",
            format!("Bearer {}", h.token).parse().expect("header value"),
        );
        let req = RepostRequest {
            post_id: post_id.to_string(),
            source: None,
            url: None,
            comment: comment.map(str::to_string),
        };
        let resp = repost_handler(State(h.state.clone()), headers, Json(req))
            .await
            .expect("repost handler");
        resp.0
    }

    /// Delete everything a test seeded: bridge twin rows (via the activity
    /// rows first — cascades ap_delivery_queue), appview rows, optional status
    /// card, optional `posts` rows, then the PDS identity and user.
    async fn teardown(
        h: &Harness,
        appview_uris: &[String],
        status_did: Option<&str>,
        post_ids: &[uuid::Uuid],
    ) {
        let _ = sqlx::query(
            "DELETE FROM appview_posts WHERE uri IN \
             (SELECT object_id FROM ap_activities WHERE local_uri = ANY($1::text[]) AND object_id IS NOT NULL)",
        )
        .bind(appview_uris.to_vec())
        .execute(&h.pool)
        .await;
        let _ = sqlx::query("DELETE FROM ap_activities WHERE local_uri = ANY($1::text[])")
            .bind(appview_uris.to_vec())
            .execute(&h.pool)
            .await;
        let _ = sqlx::query("DELETE FROM appview_posts WHERE uri = ANY($1::text[])")
            .bind(appview_uris.to_vec())
            .execute(&h.pool)
            .await;
        if let Some(did) = status_did {
            let _ = sqlx::query("DELETE FROM appview_status WHERE author_did = $1")
                .bind(did)
                .execute(&h.pool)
                .await;
        }
        if !post_ids.is_empty() {
            let _ = sqlx::query("DELETE FROM posts WHERE id = ANY($1::uuid[])")
                .bind(post_ids.to_vec())
                .execute(&h.pool)
                .await;
        }
        let _ = sqlx::query("DELETE FROM pds_accounts WHERE user_id = $1")
            .bind(h.user.id)
            .execute(&h.pool)
            .await;
        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(h.user.id)
            .execute(&h.pool)
            .await;
    }

    #[test]
    fn reshare_cap_never_panics_on_multibyte_text() {
        // Regression for the owner bug: resharing a Japanese group post used to
        // panic (HTTP 502) because the byte slice split a multibyte character.
        let jp = "ん".repeat(400); // 400 chars / 1200 bytes — well past the cap
        let capped = cap_reshare_text(jp);
        assert!(capped.chars().count() <= 300, "capped to <= 300 chars");
        assert!(capped.ends_with("..."), "truncated with ellipsis");
    }

    #[test]
    fn reshare_cap_keeps_short_text_intact() {
        assert_eq!(cap_reshare_text("hello world".to_string()), "hello world");
    }

    #[test]
    fn reshare_cap_truncates_long_ascii() {
        let long = "a".repeat(400);
        let capped = cap_reshare_text(long);
        assert!(capped.chars().count() <= 300);
        assert!(capped.ends_with("..."));
    }

    /// FIX (a) regression — resharing a REGULAR post by an author who has any
    /// status card was mis-routed into the story/status branch and the user's
    /// comment was silently dropped. `appview_status.author_did` is the table's
    /// PRIMARY KEY, so the author-keyed fallback must only fire for real status
    /// records (`at://…/app.bsky.actor.status/…`), not any post by a status author.
    #[tokio::test]
    async fn repost_routes_regular_post_by_status_card_author_as_quote() {
        let Some(h) = setup().await else { return };
        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let orig_did = format!("did:plc:orig{suffix}");
        let orig_uri = format!("at://{orig_did}/app.bsky.feed.post/r{suffix}");
        // The mis-route trigger: a status card for the ORIGINAL POST'S AUTHOR.
        sqlx::query(
            "INSERT INTO appview_status (author_did, cid, status, expires_at) \
             VALUES ($1, 'cid-status', 'the status text', now() + interval '1 hour')",
        )
        .bind(&orig_did)
        .execute(&h.pool)
        .await
        .expect("status card row");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at) \
             VALUES ($1, 'cid-orig', $2, 'the original post text', now() - interval '1 second')",
        )
        .bind(&orig_uri)
        .bind(&orig_did)
        .execute(&h.pool)
        .await
        .expect("original row");

        let resp = call_repost(&h, &orig_uri, Some("COMMENT MUST SURVIVE")).await;

        assert_eq!(resp.message, "Reshared", "a regular post must take the quote-reshare path");
        assert!(
            resp.post_id.starts_with(&format!("at://{}/app.bsky.feed.post/", h.did)),
            "the copy is authored by the resharer: {}",
            resp.post_id
        );
        let (text, embeds): (Option<String>, Option<serde_json::Value>) =
            sqlx::query_as("SELECT text, embeds FROM appview_posts WHERE uri = $1")
                .bind(&resp.post_id)
                .fetch_one(&h.pool)
                .await
                .expect("copy row");
        let text = text.unwrap_or_default();
        assert!(text.starts_with("COMMENT MUST SURVIVE"), "the user's comment must survive: {text}");
        assert!(text.contains("the original post text"), "the original text rides along: {text}");
        assert_eq!(
            embeds,
            Some(json!([{"type": "quote", "uri": orig_uri}])),
            "the copy quotes the original"
        );

        teardown(&h, &[resp.post_id, orig_uri], Some(&orig_did), &[]).await;
    }

    /// Companion to the FIX (a) gate: a REAL status record URI still takes the
    /// story/status branch — the change is routing-only; story reshare behavior
    /// is unchanged (the copy carries the status text, the comment is dropped).
    #[tokio::test]
    async fn repost_still_treats_real_status_uri_as_story() {
        let Some(h) = setup().await else { return };
        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let status_did = format!("did:plc:status{suffix}");
        sqlx::query(
            "INSERT INTO appview_status (author_did, cid, status, expires_at) \
             VALUES ($1, 'cid-status', 'the status text', now() + interval '1 hour')",
        )
        .bind(&status_did)
        .execute(&h.pool)
        .await
        .expect("status card row");
        let status_uri = format!("at://{status_did}/app.bsky.actor.status/self");

        let resp = call_repost(&h, &status_uri, Some("comment dropped by design")).await;

        assert_eq!(resp.message, "Story reshared", "a real status record takes the story branch");
        let (text,): (Option<String>,) = sqlx::query_as("SELECT text FROM appview_posts WHERE uri = $1")
            .bind(&resp.post_id)
            .fetch_one(&h.pool)
            .await
            .expect("story copy row");
        assert_eq!(
            text.as_deref(),
            Some("the status text"),
            "story reshares carry the status text (unchanged behavior)"
        );
        teardown(&h, &[resp.post_id], Some(&status_did), &[]).await;
    }

    /// A real com.bytescape.story row still reshares via the story branch — the
    /// URI-keyed appview_stories lookup is untouched by the FIX (a) gate.
    #[tokio::test]
    async fn repost_still_treats_real_story_row_as_story() {
        let Some(h) = setup().await else { return };
        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let story_did = format!("did:plc:story{suffix}");
        let story_uri = format!("at://{story_did}/com.bytescape.story/s{suffix}");
        sqlx::query(
            "INSERT INTO appview_stories (uri, cid, author_did, created_at, text) \
             VALUES ($1, 'cid-story', $2, now() - interval '1 second', 'the story text')",
        )
        .bind(&story_uri)
        .bind(&story_did)
        .execute(&h.pool)
        .await
        .expect("story row");

        let resp = call_repost(&h, &story_uri, Some("comment")).await;

        assert_eq!(resp.message, "Story reshared");
        let (text,): (Option<String>,) = sqlx::query_as("SELECT text FROM appview_posts WHERE uri = $1")
            .bind(&resp.post_id)
            .fetch_one(&h.pool)
            .await
            .expect("story copy row");
        assert_eq!(text.as_deref(), Some("the story text"));
        let _ = sqlx::query("DELETE FROM appview_stories WHERE uri = $1")
            .bind(&story_uri)
            .execute(&h.pool)
            .await;
        teardown(&h, &[resp.post_id], None, &[]).await;
    }

    /// FIX (b) regression + REPOST-001 — the source row must carry the
    /// quote embed `[{type:"quote",uri:<original>}]` (profile/quote feeds
    /// render the card from it). The reshare itself is local-only: it must
    /// NOT mirror an AP bridge twin `Create` for the reshare record, even
    /// for a fully AP-issued actor (contract: v2 reshares have no
    /// federation; Announce/Boost is out of scope entirely).
    #[tokio::test]
    async fn repost_is_local_only_and_carries_quote_embed() {
        crate::ap::testutil::enable_ap_flags();
        let Some(h) = setup().await else { return };
        // The bridge only mirrors actors with AP issued (ap_enabled + actor URL).
        let actor_url = format!("https://bridge.test/@{}", h.username);
        sqlx::query("UPDATE users SET ap_enabled = true, ap_actor_id = $1 WHERE id = $2")
            .bind(&actor_url)
            .bind(h.user.id)
            .execute(&h.pool)
            .await
            .expect("ap actor issued");
        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let orig_did = format!("did:plc:orig{suffix}");
        let orig_uri = format!("at://{orig_did}/app.bsky.feed.post/r{suffix}");
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, text, created_at) \
             VALUES ($1, 'cid-orig', $2, 'the original post text', now() - interval '1 second')",
        )
        .bind(&orig_uri)
        .bind(&orig_did)
        .execute(&h.pool)
        .await
        .expect("original row");

        let resp = call_repost(&h, &orig_uri, Some("quoted comment")).await;
        assert_eq!(resp.message, "Reshared");

        let expected = json!([{"type": "quote", "uri": orig_uri}]);
        let (source_embeds,): (Option<serde_json::Value>,) =
            sqlx::query_as("SELECT embeds FROM appview_posts WHERE uri = $1")
                .bind(&resp.post_id)
                .fetch_one(&h.pool)
                .await
                .expect("source row");
        assert_eq!(source_embeds, Some(expected), "source row carries the quote embed");

        // REPOST-001: the bridge must not mirror the reshare. `after_write`
        // is gated off for reshares, so no `ap_activities` Create exists
        // whose object is the reshare record — with AP actors fully issued.
        let (mirrored,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ap_activities WHERE local_uri = $1",
        )
        .bind(&resp.post_id)
        .fetch_one(&h.pool)
        .await
        .expect("mirrored query");
        assert_eq!(
            mirrored, 0,
            "reshare must stay local-only: no AP bridge twin for {}",
            resp.post_id
        );

        teardown(&h, &[resp.post_id, orig_uri], None, &[]).await;
    }

    /// FIX (d) regression — the local UUID repost path wrote the copy with
    /// `"links": []` (the original's links dropped) and truncated the stored
    /// text at 300 chars. The copy must carry the original's links and the full
    /// text; the 300-grapheme cap is an outbound AT/Bluesky limit
    /// (app.bsky.feed.post lexicon), not a storage limit.
    #[tokio::test]
    async fn reshare_carries_original_links_and_full_text() {
        let Some(h) = setup().await else { return };
        let suffix = uuid::Uuid::new_v4().simple().to_string()[..12].to_string();
        let tail = format!("TAIL-{suffix}");
        let long_text = format!("{}{}", "long-form body ".repeat(30), tail);
        assert!(long_text.chars().count() > 300, "fixture must exceed the old cap");
        let content = json!({
            "text": long_text,
            "mentions": [],
            "hashtags": [],
            "links": ["https://example.com/kept-article"],
            "media_urls": [],
        });
        let original = crate::db::posts::PostRow::create(
            &h.pool, h.user.id, "bytescape", None, None, &content, "short", None, None, None,
            chrono::Utc::now(), false, None, "public",
        )
        .await
        .expect("seed original");

        let resp = call_repost(&h, &original.id.to_string(), Some("with links")).await;

        let copy_id = uuid::Uuid::parse_str(&resp.post_id).expect("copy id");
        let (copy,): (serde_json::Value,) = sqlx::query_as("SELECT content FROM posts WHERE id = $1")
            .bind(copy_id)
            .fetch_one(&h.pool)
            .await
            .expect("copy row");
        assert_eq!(
            copy["links"],
            json!(["https://example.com/kept-article"]),
            "the original's links must ride into the copy"
        );
        let text = copy["text"].as_str().expect("copy text");
        assert!(text.ends_with(&tail), "the stored copy must not be truncated at 300 chars: {text}");
        assert!(text.contains("with links"), "the user's comment rides along: {text}");

        teardown(&h, &[], None, &[original.id, copy_id]).await;
    }
}
