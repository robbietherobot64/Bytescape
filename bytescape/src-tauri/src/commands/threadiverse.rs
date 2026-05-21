use tauri::State;
use crate::AppState;
use crate::keychain_encrypted::LinkedAccount;
use crate::connectors::archived::lemmy;
use crate::models::FeedEntry;
// Structured logging (B30-6)
use tracing;

/// Unified command for linking any Threadiverse account (Lemmy, mbin, PieFed).
///
/// The frontend sends `protocol` ("lemmy", "mbin", "piefed"), `server_url`,
/// `username`, and `password`. This command authenticates against the server
/// (for Lemmy: JWT login), persists the linked account, and returns the
/// updated list of linked accounts.
#[tauri::command]
pub async fn link_threadiverse_account(
    protocol: String,
    server_url: String,
    username: String,
    password: String,
    state: State<'_, AppState>,
) -> Result<Vec<LinkedAccount>, String> {
    let keychain = &state.keychain;

    // Normalize the server URL
    let mut base_url = server_url.trim().to_string();
    if !base_url.starts_with("http://") && !base_url.starts_with("https://") {
        base_url = format!("https://{}", base_url);
    }
    let domain = base_url
        .replace("https://", "")
        .replace("http://", "")
        .trim_end_matches('/')
        .to_string();

    // Authenticate based on protocol
    let jwt = match protocol.as_str() {
        "lemmy" => {
            let req = lemmy::LemmyLoginRequest {
                username_or_email: username.clone(),
                password: password.clone(),
            };
            lemmy::login(&state.http_client, &base_url, req).await?
        }
        "mbin" => {
            crate::connectors::archived::mbin::login(&state.http_client, &base_url, &username, &password).await?
        }
        "piefed" => {
            // PieFed is Lemmy-API-compatible; uses the same JWT login
            crate::connectors::archived::piefed::login(&state.http_client, &base_url, &username, &password).await?
        }
        other => return Err(format!("Unsupported threadiverse protocol: {}", other)),
    };

    let handle = format!("{}@{}", username, domain);

    // Create LinkedAccount, storing the JWT in platform_identifier
    let linked = LinkedAccount {
        protocol: protocol.clone(),
        identifier: handle.clone(),
        platform_identifier: Some(jwt.clone()),
        display_handle: handle,
        display_name: Some(username.clone()),
        avatar_url: None,
        connected_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
        active: true,
            write_capable: true,
            archived: false,
    };

    // Save to keychain
    keychain
        .add_linked_account(linked)
        .map_err(|e| e.to_string())?;

    #[cfg(debug_assertions)]
    println!(
        "Threadiverse: Linked {} account {}@{} (JWT len={})",
        protocol,
        username,
        domain,
        jwt.len()
    );

    keychain.list_linked_accounts().map_err(|e| e.to_string())
}

/// Helper to retrieve the stored JWT for a specific forum account
pub fn get_forum_jwt(
    keychain: &crate::keychain_encrypted::EncryptedKeychain,
    protocol: &str,
    instance_domain: &str,
) -> Option<String> {
    let accounts = keychain.list_linked_accounts().ok()?;
    for acc in accounts {
        if acc.protocol == protocol && acc.identifier.ends_with(instance_domain) {
            return acc.platform_identifier;
        }
    }
    None
}

/// Fetch posts from a Lemmy instance, returning them as FeedEntry items.
#[tauri::command]
pub async fn fetch_lemmy_feed(
    instance: String,
    jwt: Option<String>,
    feed_type: String, // "All", "Subscribed", "Local"
    limit: Option<i32>,
    page: Option<i32>,
    state: State<'_, AppState>,
) -> Result<Vec<FeedEntry>, String> {
    let client = &state.http_client;
    lemmy::fetch_feed(client, &instance, jwt.as_deref(), &feed_type, limit, page).await
}

/// Login to a Lemmy instance and return the JWT token.
#[tauri::command]
pub async fn login_lemmy(
    instance: String,
    req: lemmy::LemmyLoginRequest,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let client = &state.http_client;
    lemmy::login(client, &instance, req).await
}

#[tauri::command]
pub async fn subscribe_lemmy_community(
    instance: String,
    community_id: i64,
    jwt: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let url = format!("{}/api/v3/community/follow", instance.trim_end_matches('/'));
    
    #[derive(serde::Serialize)]
    struct FollowReq {
        community_id: i64,
        follow: bool,
    }
    
    let req = FollowReq {
        community_id,
        follow: true,
    };
    
    let resp = state.http_client.post(&url)
        .bearer_auth(jwt)
        .json(&req)
        .send()
        .await
        .map_err(|e| format!("Follow request failed: {}", e))?;
        
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Follow failed ({}): {}", status, body));
    }
    
    Ok(())
}

#[tauri::command]
pub async fn fetch_forums_feed(
    limit: Option<i32>,
    _cursor: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<FeedEntry>, String> {
    let linked_accounts = state.keychain.list_linked_accounts().unwrap_or_default();
    
    #[cfg(debug_assertions)]
    println!("fetch_forums_feed: found {} linked accounts", linked_accounts.len());
    
    let mut futures = Vec::new();

    for acc in linked_accounts {
        if matches!(acc.protocol.as_str(), "lemmy" | "mbin" | "piefed") {
            let instance = format!("https://{}", acc.identifier.split('@').next_back().unwrap_or(""));
            let protocol = acc.protocol.clone();
            let jwt = acc.platform_identifier.clone();
            let limit_clone = limit;
            let client = state.http_client.clone();
            
            #[cfg(debug_assertions)]
            println!("fetch_forums_feed: spawning {} task for {} (instance={}, jwt_len={})", 
                protocol, acc.identifier, instance, jwt.as_ref().map(|j| j.len()).unwrap_or(0));
            
            futures.push(tokio::spawn(async move {
                #[cfg(debug_assertions)]
                println!("fetch_forums_feed: {} account {} (jwt={})", protocol, acc.identifier, jwt.as_ref().map(|j| j.len()).unwrap_or(0));
                
                let result = match protocol.as_str() {
                    "lemmy" => crate::connectors::archived::lemmy::fetch_feed(&client, &instance, jwt.as_deref(), "Subscribed", limit_clone, None).await,
                    "mbin" => crate::connectors::archived::mbin::fetch_feed(&client, &instance, jwt.as_deref(), "Subscribed", limit_clone, None).await,
                    "piefed" => crate::connectors::archived::piefed::fetch_feed(&client, &instance, jwt.as_deref(), "Subscribed", limit_clone, None).await,
                    _ => Err("Unknown protocol".to_string()),
                };
                
                let mut entries = match result {
                    Ok(e) => e,
                    Err(err) => {
                        #[cfg(debug_assertions)]
                        tracing::debug!("fetch_forums_feed {} error (Subscribed): {}", protocol, err);
                        vec![]
                    }
                };

                if entries.is_empty() {
                    #[cfg(debug_assertions)]
                    println!("fetch_forums_feed {}: Subscribed empty, trying All", protocol);
                    
                    let fallback = match protocol.as_str() {
                        "lemmy" => crate::connectors::archived::lemmy::fetch_feed(&client, &instance, jwt.as_deref(), "All", limit_clone, None).await,
                        "mbin" => crate::connectors::archived::mbin::fetch_feed(&client, &instance, jwt.as_deref(), "All", limit_clone, None).await,
                        "piefed" => crate::connectors::archived::piefed::fetch_feed(&client, &instance, jwt.as_deref(), "All", limit_clone, None).await,
                        _ => Err("Unknown protocol".to_string()),
                    };
                    
                    match fallback {
                        Ok(e) => entries = e,
                        Err(err) => {
                            #[cfg(debug_assertions)]
                            tracing::debug!("fetch_forums_feed {} error (All): {}", protocol, err);
                        }
                    }
                }
                Ok::<Vec<FeedEntry>, String>(entries)
            }));
        }
    }

    let mut all_entries = Vec::new();
    for res in futures::future::join_all(futures).await {
        if let Ok(Ok(entries)) = res {
            all_entries.extend(entries);
        }
    }

    all_entries.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    if let Some(l) = limit {
        all_entries.truncate(l as usize);
    }

    Ok(all_entries)
}
