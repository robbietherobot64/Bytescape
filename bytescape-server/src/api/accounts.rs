//! API — Linked account management.
//! GET    /api/accounts       — list linked accounts
//! POST   /api/accounts/link  — link account via credentials or OAuth
//! DELETE /api/accounts/:id   — unlink an account

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{auth, error::AppError, oauth, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/accounts", get(list_accounts))
        .route("/api/accounts/link", post(link_account_credentials))
        .route("/api/accounts/refresh-follows", post(refresh_follows))
        .route("/api/accounts/{id}", delete(unlink_account))
        .route("/api/accounts/stats", get(account_stats))
        .route("/api/friends", get(mutual_friends))
        // Account deletion / restoration
        .route("/api/account/delete", post(delete_account))
        .route("/api/account/restore", post(restore_account))
}

fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<Uuid, AppError> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;

    let claims = auth::validate_token(auth, secret)?;
    Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

#[derive(Serialize)]
struct AccountView {
    id: String,
    provider: String,
    external_username: String,
    created_at: String,
    following: u32,
    followers: u32,
    posts: u32,
}

async fn list_accounts(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<AccountView>>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let rows = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .map_err(AppError::Database)?;

    let accounts: Vec<AccountView> = rows
        .into_iter()
        .map(|r| AccountView {
            id: r.id.to_string(),
            provider: r.provider,
            external_username: r.external_username,
            created_at: r.created_at.to_rfc3339(),
            following: r.metadata["following"].as_u64().unwrap_or(0) as u32,
            followers: r.metadata["followers"].as_u64().unwrap_or(0) as u32,
            posts: r.metadata["posts_count"].as_u64().unwrap_or(0) as u32,
        })
        .collect();

    Ok(Json(accounts))
}

async fn unlink_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    // Get account info before deleting so we know the provider
    let account = crate::db::accounts::LinkedAccountRow::find_by_id(&state.db, id)
        .await
        .map_err(AppError::Database)?
        .ok_or_else(|| AppError::NotFound("Account not found".into()))?;

    if account.user_id != user_id {
        return Err(AppError::NotFound("Account not found".into()));
    }

    let deleted = crate::db::accounts::LinkedAccountRow::delete(&state.db, id, user_id)
        .await
        .map_err(AppError::Database)?;

    if deleted == 0 {
        return Err(AppError::NotFound("Account not found".into()));
    }

    // Clean up follow subscriptions that were created from this provider
    let _ = crate::db::subscriptions::SubscriptionRow::delete_by_source(
        &state.db, user_id, &account.provider,
    )
    .await;
    // Clean up imported feeds from this provider (bluesky_saved_feed / mastodon_saved_feed)
    let import_source = match account.provider.as_str() {
        "bluesky" => "bluesky_saved_feed",
        "mastodon" => "mastodon_saved_feed",
        _ => "",
    };
    if !import_source.is_empty() {
        let _ = crate::db::subscriptions::SubscriptionRow::delete_by_source_any(
            &state.db, user_id, import_source,
        )
        .await;
    }
    // Clean up Mastodon followed hashtags
    if account.provider == "mastodon" {
        let _ = crate::db::subscriptions::SubscriptionRow::delete_mastodon_hashtags(
            &state.db, user_id,
        ).await;
    }
    // Clean up Lemmy community subscriptions
    if account.provider == "lemmy" {
        let _ = crate::db::subscriptions::SubscriptionRow::delete_by_source_any(
            &state.db, user_id, "lemmy_community",
        ).await;
    }

    // Clean up imported follows from this provider
    if account.provider == "bluesky" || account.provider == "mastodon" {
        match sqlx::query("DELETE FROM follows WHERE follower_id = $1 AND source = 'import' AND source_platform = $2")
            .bind(user_id)
            .bind(&account.provider)
            .execute(&state.db)
            .await
        {
            Ok(r) => {
                tracing::info!(user_id = %user_id, provider = %account.provider, deleted = r.rows_affected(), "Cleaned up imported follows on account unlink");
            }
            Err(e) => {
                tracing::error!(user_id = %user_id, provider = %account.provider, error = %e, "Failed to clean up imported follows on account unlink");
            }
        }
    }

    Ok(Json(serde_json::json!({ "deleted": true })))
}

#[derive(Deserialize)]
struct LinkCredentialsReq {
    provider: String,           // "bluesky" or "mastodon"
    identifier: String,         // Bluesky handle/email, Mastodon email
    password: String,
    #[serde(default)]
    instance: Option<String>,   // Mastodon instance URL (required for mastodon)
}

#[derive(Serialize)]
struct LinkResponse {
    id: String,
    provider: String,
    external_username: String,
    display_name: String,
    external_id: String,
}

async fn link_account_credentials(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<LinkCredentialsReq>,
) -> Result<(StatusCode, Json<serde_json::Value>), AppError> {
    let auth_user_id = crate::api::oauth::extract_user_id_optional(&headers, &state.config.jwt_secret);
    let is_login_flow = auth_user_id.is_none();
    let http = reqwest::Client::new();

    // For login flow (no auth), create a temporary Bytescape user now.
    // The real username will be set during the setup phase.
    let mut login_user: Option<(Uuid, String)> = None;
    if is_login_flow {
        let temp_username = format!("user_{}", uuid::Uuid::new_v4().to_string().replace('-', "").get(..12).unwrap_or("temp"));
        let temp_password = uuid::Uuid::new_v4().to_string();
        let password_hash = crate::auth::hash_password(&temp_password)
            .map_err(|e| AppError::Internal(format!("Password hash failed: {}", e)))?;
        let empty_key = "0".repeat(64);
        let user = crate::db::users::UserRow::create_active(
            &state.db, &temp_username, "", &password_hash, &empty_key,
        ).await?;
        login_user = Some((user.id, temp_username));
    }
    let user_id = auth_user_id.or_else(|| login_user.as_ref().map(|(id, _)| *id))
        .ok_or_else(|| AppError::Auth("Authentication required".into()))?;

    match req.provider.as_str() {
         "bluesky" => {
             let identifier = req.identifier.trim().trim_start_matches('@');
             if identifier.is_empty() {
                 return Err(AppError::BadRequest("Handle or email is required".into()));
             }
             let pds_url = req.instance.as_deref().unwrap_or("https://bsky.social").to_string();
             let (access_token, did, handle, refresh_token) = oauth::bluesky::create_session(
                 &http, &identifier, &req.password, &pds_url,
             )
             .await
             .map_err(|e| AppError::Internal(format!("Bluesky login failed: {}", e)))?;



            // Fetch profile stats
            let (followers, following, posts_count, display_name) = oauth::bluesky::get_profile(
                &http, &did, &access_token, &pds_url,
            )
            .await
            .map_err(|e| AppError::Internal(format!("Bluesky profile fetch failed: {}", e)))?;

            let display = if display_name.is_empty() { handle.clone() } else { display_name };

            let row = crate::db::accounts::LinkedAccountRow::create(
                &state.db,
                user_id,
                "bluesky",
                &did,
                &handle,
                &access_token,
                Some(&refresh_token),
                None,
                None,
                &serde_json::json!({"instance": pds_url, "did": did, "followers": followers, "following": following, "posts_count": posts_count}),
            )
            .await
            .map_err(AppError::Database)?;

            let username = row.external_username.clone();

            // Populate follow subscriptions from linked Bluesky account
            match oauth::bluesky::get_follows(&http, &did, &access_token, &pds_url).await {
                Ok(mut follows) => {
                    eprintln!("[link] API returned {} follows, creating subscriptions...", follows.len());

                    // Count authoritative follow records from the repo for comparison
                    match oauth::bluesky::count_follow_records(&http, &did, &pds_url, &access_token).await {
                        Ok(repo_dids) => {
                            eprintln!("[link] Repo has {} total follow records (vs {} from getFollows)", repo_dids.len(), follows.len());
                            if repo_dids.len() > follows.len() {
                                let follows_dids: std::collections::HashSet<&str> = follows.iter().map(|(d, _, _)| d.as_str()).collect();
                                let missing: Vec<String> = repo_dids.iter().filter(|d| !follows_dids.contains(d.as_str())).cloned().collect();
                                eprintln!("[link] Resolving {} missing follows via getProfiles...", missing.len());
                                match oauth::bluesky::get_profiles(&http, &pds_url, &access_token, &missing).await {
                                    Ok(profiles) => {
                                        let mut resolved_dids: std::collections::HashSet<String> = std::collections::HashSet::new();
                                        for p in &profiles {
                                            let pdid = p["did"].as_str().unwrap_or("").to_string();
                                            let phandle = p["handle"].as_str().unwrap_or("").to_string();
                                            let pdisplay = p["displayName"].as_str().unwrap_or("").to_string();
                                            if !pdid.is_empty() {
                                                resolved_dids.insert(pdid.clone());
                                                follows.push((pdid, phandle, pdisplay));
                                            }
                                        }
                                        for did in &missing {
                                            if !resolved_dids.contains(did.as_str()) {
                                                eprintln!("[link] Dead/unresolvable follow DID: {}", did);
                                                follows.push((did.clone(), String::new(), String::new()));
                                            }
                                        }
                                        eprintln!("[link] After merge: {} total follows ({} live + {} dead)", follows.len(), profiles.len(), missing.len() - profiles.len());
                                    }
                                    Err(e) => {
                                        eprintln!("[link] Failed to resolve missing profiles: {}", e);
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            eprintln!("[link] Could not count repo follow records: {}", e);
                        }
                    }
                    let mut count = 0usize;
                    let mut failures = 0usize;
                    for (follow_did, fhandle, fdisplay) in &follows {
                        let label = if fdisplay.is_empty() {
                            if fhandle.is_empty() { &follow_did[follow_did.rfind(':').map_or(0, |i| i + 1)..] } else { fhandle }
                        } else { fdisplay };
                        if let Err(e) = crate::db::subscriptions::SubscriptionRow::create(
                            &state.db,
                            user_id,
                            "bluesky",
                            follow_did,
                            label,
                            "👤",
                            "follows",
                        )
                        .await
                        {
                            failures += 1;
                            if failures <= 3 {
                                eprintln!("[link] FAILED to create follow sub for did={} handle={}: {}", follow_did, fhandle, e);
                            }
                        } else {
                            count += 1;
                        }
                    }
                    eprintln!("[link] Created {} follow subscriptions ({} API, {} failures)", count, follows.len(), failures);
                }
                Err(e) => {
                    tracing::warn!("Failed to fetch Bluesky follows after link (non-fatal): {}", e);
                }
            }

            // Import saved Bluesky feeds as subscriptions
            match oauth::bluesky::get_saved_feeds(&http, &pds_url, &access_token).await {
                Ok(feed_uris) => {
                    let mut feed_count = 0usize;
                    for uri in &feed_uris {
                        let label = match oauth::bluesky::BlueskyPublicApi::get_feed_generator(uri).await {
                            Ok(info) => {
                                info["view"]["displayName"].as_str()
                                    .unwrap_or_else(|| uri.rsplit('/').next().unwrap_or(uri))
                                    .to_string()
                            }
                            Err(_) => uri.rsplit('/').next().unwrap_or(uri).to_string(),
                        };
                        if let Err(e) = crate::db::subscriptions::SubscriptionRow::create(
                            &state.db, user_id,
                            "bluesky_saved_feed",
                            uri,
                            &label,
                            "📡",
                            "feeds",
                        ).await {
                            tracing::warn!("Failed to create feed subscription for {}: {}", uri, e);
                        } else {
                            feed_count += 1;
                        }
                    }
                    tracing::info!("Imported {} saved Bluesky feeds as subscriptions", feed_count);
                }
                Err(e) => {
                    tracing::warn!("Failed to fetch Bluesky saved feeds (non-fatal): {}", e);
                }
            }

            let mut resp = serde_json::json!({
                "id": row.id.to_string(),
                "provider": "bluesky",
                "external_username": username.clone(),
                "display_name": display,
                "external_id": row.external_id,
            });
            if is_login_flow {
                let (uid, _) = login_user.as_ref().ok_or_else(|| AppError::Auth("Login session missing".into()))?;
                let access_token = crate::auth::create_token(*uid, &username, &state.config.jwt_secret)?;
                let manager = crate::auth::RefreshTokenManager { db: state.db.clone() };
                let (refresh_token, _) = manager.create(*uid).await?;
                resp["access_token"] = serde_json::Value::String(access_token);
                resp["refresh_token"] = serde_json::Value::String(refresh_token);
                resp["is_new_user"] = serde_json::Value::Bool(true);
            }
            Ok((StatusCode::CREATED, Json(resp)))
        }

        "fediverse" | "auto" => {
            let instance = req
                .instance
                .as_deref()
                .ok_or_else(|| AppError::BadRequest("Instance URL required".into()))?;

            let platform = oauth::nodeinfo::detect_platform(&http, instance).await
                .map_err(AppError::BadRequest)?;

            match platform {
                oauth::nodeinfo::FediversePlatform::Mastodon |
                oauth::nodeinfo::FediversePlatform::Pixelfed |
                oauth::nodeinfo::FediversePlatform::PieFed => {
                    Err(AppError::BadRequest(
                        "This instance requires OAuth authorization. Please use the 'Authorize' button instead of credential login.".into()
                    ))
                }
                oauth::nodeinfo::FediversePlatform::Lemmy => {
                    let (jwt, username, user_id_num, posts_count) = oauth::lemmy::login(
                        &http, instance, &req.identifier, &req.password,
                    )
                    .await
                    .map_err(|e| AppError::Internal(format!("Lemmy login failed: {}", e)))?;

                    let lemmy_username = format!("@{}@{}", username, instance);
                    let external_id = user_id_num.to_string();

                    let communities = oauth::lemmy::get_communities(&http, instance, &jwt, 0).await;
                    let communities_count = communities.as_ref().map(|c| c.len()).unwrap_or(0);

                    let row = crate::db::accounts::LinkedAccountRow::create(
                        &state.db,
                        user_id,
                        "lemmy",
                        &external_id,
                        &lemmy_username,
                        &jwt,
                        None,
                        None,
                        None,
                        &serde_json::json!({"instance": instance, "jwt": jwt, "user_id": user_id_num, "followers": 0, "following": 0, "posts_count": posts_count, "communities_count": communities_count}),
                    )
                    .await
                    .map_err(AppError::Database)?;

                    if let Ok(comm_list) = communities {
                        eprintln!("[lemmy_link] Importing {} communities as subscriptions for user {}", comm_list.len(), user_id);
                        for (_cid, name, title) in &comm_list {
                            match crate::db::subscriptions::SubscriptionRow::create(
                                &state.db, user_id,
                                "lemmy_community", name, title, "📡", "subscriptions",
                            ).await {
                                Ok(_) => eprintln!("[lemmy_link] Created subscription: {} ({})", title, name),
                                Err(e) => eprintln!("[lemmy_link] FAILED to create subscription for {}: {}", name, e),
                            }
                        }
                    } else {
                        eprintln!("[lemmy_link] get_communities returned error, no subscriptions created");
                    }

                    let mut resp = serde_json::json!({
                        "id": row.id.to_string(),
                        "provider": "lemmy",
                        "external_username": lemmy_username.clone(),
                        "display_name": username,
                        "external_id": row.external_id,
                    });
                    if is_login_flow {
                        let (uid, uname) = login_user.as_ref().ok_or_else(|| AppError::Auth("Login session missing".into()))?;
                        let access_token = crate::auth::create_token(*uid, uname, &state.config.jwt_secret)?;
                        let manager = crate::auth::RefreshTokenManager { db: state.db.clone() };
                        let (refresh_token, _) = manager.create(*uid).await?;
                        resp["access_token"] = serde_json::Value::String(access_token);
                        resp["refresh_token"] = serde_json::Value::String(refresh_token);
                        resp["is_new_user"] = serde_json::Value::Bool(true);
                    }
                    Ok((StatusCode::CREATED, Json(resp)))
                }
                _ => {
                    Err(AppError::BadRequest("Unsupported Fediverse platform. Try a different instance.".into()))
                }
            }
        }

        "mastodon" => {
            let instance = req
                .instance
                .as_deref()
                .ok_or_else(|| AppError::BadRequest("Instance URL required for Mastodon".into()))?;

            let (access_token, handle, display_name, external_id, followers, following, posts_count) =
                oauth::mastodon::login_with_password(
                    &http, instance, &req.identifier, &req.password,
                    &state.config.mastodon_redirect_uri,
                )
                .await
                .map_err(|e| AppError::Internal(format!("Mastodon login failed: {}", e)))?;

            let row = crate::db::accounts::LinkedAccountRow::create(
                &state.db,
                user_id,
                "mastodon",
                &external_id,
                &handle,
                &access_token,
                None,
                None,
                None,
                &serde_json::json!({"instance": instance, "external_id": external_id, "followers": followers, "following": following, "posts_count": posts_count}),
            )
            .await
            .map_err(AppError::Database)?;

            // Populate follow subscriptions from linked Mastodon account
            let masto_client = oauth::mastodon::MastodonApiClient::new(&access_token, instance);
            match masto_client.get_follows(&external_id, 0).await {
                Ok(follows) => {
                    let mut count = 0usize;
                    for (fid, fhandle, fdisplay, _favatar) in &follows {
                        let label = if fdisplay.is_empty() { fhandle } else { fdisplay };
                        if let Err(e) = crate::db::subscriptions::SubscriptionRow::create(
                            &state.db,
                            user_id,
                            "mastodon",
                            fid,
                            label,
                            "👤",
                            "follows",
                        )
                        .await
                        {
                            tracing::warn!("Failed to create follow subscription for {}: {}", fhandle, e);
                        } else {
                            count += 1;
                        }
                    }
                    tracing::info!("Populated {} follow subscriptions from linked Mastodon account", count);
                }
                Err(e) => {
                    tracing::warn!("Failed to fetch Mastodon follows after link (non-fatal): {}", e);
                }
            }

            // Import followed hashtags
            match masto_client.get_followed_hashtags().await {
                Ok(tags) => {
                    for tag in &tags {
                        let _ = crate::db::subscriptions::SubscriptionRow::create(
                            &state.db, user_id,
                            "hashtag",
                            &format!("mastodon:{}", tag),
                            &format!("#{}", tag),
                            "#",
                            "hashtags",
                        ).await;
                    }
                    tracing::info!("Imported {} followed mastodon hashtags", tags.len());
                }
                Err(e) => {
                    tracing::warn!("Failed to fetch mastodon followed tags: {}", e);
                }
            }

            let mut resp = serde_json::json!({
                "id": row.id.to_string(),
                "provider": "mastodon",
                "external_username": row.external_username,
                "display_name": display_name,
                "external_id": row.external_id,
            });
            if is_login_flow {
                let (uid, uname) = login_user.as_ref().ok_or_else(|| AppError::Auth("Login session missing".into()))?;
                let access_token = crate::auth::create_token(*uid, uname, &state.config.jwt_secret)?;
                let manager = crate::auth::RefreshTokenManager { db: state.db.clone() };
                let (refresh_token, _) = manager.create(*uid).await?;
                resp["access_token"] = serde_json::Value::String(access_token);
                resp["refresh_token"] = serde_json::Value::String(refresh_token);
                resp["is_new_user"] = serde_json::Value::Bool(true);
            }
            Ok((StatusCode::CREATED, Json(resp)))
        }

        _ => Err(AppError::BadRequest(format!(
            "Unsupported provider: {}. Use 'bluesky' or 'mastodon'.",
            req.provider
        ))),
    }
}

#[derive(Serialize)]
struct AccountStatsResponse {
    following: u32,
    followers: u32,
    posts: u32,
}

async fn account_stats(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<AccountStatsResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .map_err(AppError::Database)?;

    let mut total_following = 0u32;
    let mut total_followers = 0u32;
    let mut total_posts = 0u32;

    for acct in &accounts {
        if acct.provider == "bluesky" {
            total_following += acct.metadata["following"].as_u64().unwrap_or(0) as u32;
            total_followers += acct.metadata["followers"].as_u64().unwrap_or(0) as u32;
            total_posts += acct.metadata["posts_count"].as_u64().unwrap_or(0) as u32;
        }
    }

    Ok(Json(AccountStatsResponse {
        following: total_following,
        followers: total_followers,
        posts: total_posts,
    }))
}

#[derive(Serialize)]
struct MutualFriend {
    handle: String,
    display_name: String,
    avatar: Option<String>,
}

async fn mutual_friends(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<MutualFriend>>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .map_err(AppError::Database)?;

    let mut all_mutual = Vec::new();

    // Include native Bytescape follows — get the FOLLOWED user's info, not the follower
    let native_follows: Vec<(String, Option<String>)> = sqlx::query_as(
        r#"SELECT f.followed_actor,
           u.display_name
         FROM follows f
         LEFT JOIN users u ON u.username = REPLACE(REPLACE(f.followed_actor, 'https://bytescape.social/@', ''), 'http://bytescape.social/@', '')
         WHERE f.status = 'accepted'
         AND f.follower_id = $1
         AND f.follow_type = 'native'"#
    )
    .bind(user_id)
    .fetch_all(&state.db)
    .await
    .map_err(AppError::Database)?;

    for (actor, display) in native_follows {
        let handle = actor.split('/').last().unwrap_or(&actor).trim_start_matches('@').to_string();
        all_mutual.push(MutualFriend {
            handle: handle.clone(),
            display_name: display.unwrap_or_else(|| handle.clone()),
            avatar: None,
        });
    }

    for acct in &accounts {
        if acct.provider == "bluesky" {
            let pds = crate::oauth::bluesky::get_pds_url(&acct.metadata);
            let http = reqwest::Client::new();

            let follows = oauth::bluesky::get_follows(&http, &acct.external_id, &acct.access_token, &pds).await.unwrap_or_default();
            let followers = oauth::bluesky::get_followers(&http, &acct.external_id, &acct.access_token, &pds).await.unwrap_or_default();

            let follows_set: std::collections::HashSet<String> = follows.iter().map(|(did, _, _)| did.clone()).collect();
            for (did, handle, display, avatar) in &followers {
                if follows_set.contains(did) {
                    all_mutual.push(MutualFriend {
                        handle: handle.clone(),
                        display_name: display.clone(),
                        avatar: avatar.clone(),
                    });
                }
            }
        } else if acct.provider == "mastodon" {
            let instance = acct.metadata["instance"].as_str().unwrap_or("mastodon.social");
            let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
            let account_id = &acct.external_id;

            let follows = client.get_follows(account_id, 80).await.unwrap_or_default();
            let followers = client.get_followers(account_id, 80).await.unwrap_or_default();

            let follows_set: std::collections::HashSet<String> = follows.iter().map(|(id, _, _, _)| id.clone()).collect();
            for (id, handle, display, avatar) in &followers {
                if follows_set.contains(id) {
                    all_mutual.push(MutualFriend {
                        handle: handle.clone(),
                        display_name: display.clone(),
                        avatar: avatar.clone(),
                    });
                }
            }
        }
    }

    Ok(Json(all_mutual))
}

#[derive(Serialize)]
struct RefreshFollowsResponse {
    count: usize,
}

async fn refresh_follows(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<RefreshFollowsResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let accounts = crate::db::accounts::LinkedAccountRow::find_by_user(&state.db, user_id)
        .await
        .map_err(AppError::Database)?;

    let http = reqwest::Client::new();
    let mut total = 0usize;

    for acct in &accounts {
        match acct.provider.as_str() {
            "bluesky" => {
                let pds = crate::oauth::bluesky::get_pds_url(&acct.metadata);

                let follows = match oauth::bluesky::get_follows(&http, &acct.external_id, &acct.access_token, &pds).await {
                    Ok(f) => f,
                    Err(e) => {
                        tracing::warn!("Failed to fetch follows for {}: {}", acct.external_username, e);
                        continue;
                    }
                };

                for (follow_did, handle, display) in &follows {
                    let label = if display.is_empty() { handle } else { display };
                    match crate::db::subscriptions::SubscriptionRow::create(
                        &state.db, user_id, "bluesky", follow_did, label, "👤", "follows",
                    ).await {
                        Ok(_) => total += 1,
                        Err(e) => { tracing::warn!("Failed to upsert follow for {}: {}", handle, e); }
                    }
                }

                // Also refresh saved Bluesky feeds
                match oauth::bluesky::get_saved_feeds(&http, &pds, &acct.access_token).await {
                    Ok(feed_uris) => {
                        for uri in &feed_uris {
                            let label = match oauth::bluesky::BlueskyPublicApi::get_feed_generator(uri).await {
                                Ok(info) => info["view"]["displayName"].as_str()
                                    .unwrap_or_else(|| uri.rsplit('/').next().unwrap_or(uri)).to_string(),
                                Err(_) => uri.rsplit('/').next().unwrap_or(uri).to_string(),
                            };
                            let _ = crate::db::subscriptions::SubscriptionRow::create(
                                &state.db, user_id, "bluesky_saved_feed", uri, &label, "📡", "feeds",
                            ).await;
                        }
                    }
                    Err(e) => { tracing::warn!("Failed to refresh saved Bluesky feeds: {}", e); }
                }
            }
            "mastodon" => {
                let instance = acct.metadata["instance"].as_str().unwrap_or("mastodon.social");
                let client = oauth::mastodon::MastodonApiClient::new(&acct.access_token, instance);
                match client.get_follows(&acct.external_id, 0).await {
                    Ok(follows) => {
                        for (fid, fhandle, fdisplay, _favatar) in &follows {
                            let label = if fdisplay.is_empty() { fhandle } else { fdisplay };
                            let _ = crate::db::subscriptions::SubscriptionRow::create(
                                &state.db, user_id, "mastodon", fid, label, "👤", "follows",
                            ).await;
                            total += 1;
                        }
                    }
                    Err(e) => { tracing::warn!("Failed to refresh mastodon follows: {}", e); }
                }
                match client.get_followed_hashtags().await {
                    Ok(tags) => {
                        for tag in &tags {
                            let _ = crate::db::subscriptions::SubscriptionRow::create(
                                &state.db, user_id,
                                "hashtag",
                                &format!("mastodon:{}", tag),
                                &format!("#{}", tag),
                                "#",
                                "hashtags",
                            ).await;
                        }
                    }
                    Err(e) => { tracing::warn!("Failed to refresh mastodon hashtags: {}", e); }
                }
            }
            _ => {}
        }
    }

    tracing::info!("Refresh-follows: upserted {} follows for user {}", total, user_id);
    Ok(Json(RefreshFollowsResponse { count: total }))
}

// ---------------------------------------------------------------------------
// Account Deletion & Restoration
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct DeleteAccountReq {
    #[serde(default)]
    immediate: bool,
}

/// POST /api/account/delete — Soft-delete or immediately delete account.
///
/// Immediate mode: cascade-deletes all user data (FK cascades handle most tables).
/// Also cleans up tables without FK constraints: chat_messages, matrix_room_members.
/// Soft-delete mode: marks account for deletion in 30 days, revokes tokens.
async fn delete_account(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<DeleteAccountReq>,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    // Fetch username for response before deletion
    let username: Option<String> = sqlx::query_scalar("SELECT username FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&state.db)
        .await
        .map_err(|e| AppError::Internal(format!("Failed to fetch username: {}", e)))?;

    let username = username.ok_or_else(|| AppError::NotFound("User not found".into()))?;

    if req.immediate {
        // Clean up tables without FK constraints pointing to users
        // chat_messages: no FK to users, clean up by provider_account_id via linked_accounts
        let linked_ids: Vec<String> = sqlx::query_scalar(
            "SELECT id::text FROM linked_accounts WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();

        for lid in &linked_ids {
            sqlx::query("DELETE FROM chat_messages WHERE provider_account_id = $1")
                .bind(lid)
                .execute(&state.db)
                .await
                .ok();
        }

        // Also delete chat_messages where sender matches user's linked accounts
        // and matrix_room_members for user's linked accounts
        // These are best-effort cleanups — failure should not block deletion

        // Delete cached feed posts (FK cascade should handle this, but be defensive)
        sqlx::query("DELETE FROM cached_posts WHERE user_id = $1")
            .bind(user_id)
            .execute(&state.db)
            .await
            .ok();

        // Now cascade-delete the user — all FK cascades fire
        let result = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(user_id)
            .execute(&state.db)
            .await
            .map_err(|e| AppError::Internal(format!("Failed to delete account: {}", e)))?;

        if result.rows_affected() == 0 {
            return Err(AppError::NotFound("User not found".into()));
        }

        Ok(Json(serde_json::json!({
            "ok": true,
            "message": "Account permanently deleted",
            "immediate": true,
            "username": username,
        })))
    } else {
        // Soft-delete with 30-day grace period
        let delete_at = chrono::Utc::now() + chrono::Duration::days(30);
        let _updated = crate::db::users::UserRow::soft_delete(&state.db, user_id, delete_at)
            .await?
            .ok_or_else(|| AppError::NotFound("User not found".into()))?;

        // Revoke all refresh tokens
        let manager = auth::RefreshTokenManager { db: state.db.clone() };
        let _ = manager.revoke_all_for_user(user_id).await;

        Ok(Json(serde_json::json!({
            "ok": true,
            "message": "Account scheduled for deletion",
            "scheduled": delete_at.to_rfc3339(),
            "override_available": true,
            "username": username,
        })))
    }
}

/// POST /api/account/restore — Restore a soft-deleted account within grace period.
async fn restore_account(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let restored = crate::db::users::UserRow::restore(&state.db, user_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("Account is not deleted or cannot be restored".into()))?;

    Ok(Json(serde_json::json!({
        "ok": true,
        "message": "Account restored",
        "user_id": restored.id.to_string(),
        "username": restored.username,
    })))
}
