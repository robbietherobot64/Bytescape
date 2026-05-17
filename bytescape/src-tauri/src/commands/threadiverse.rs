use tauri::State;
use std::sync::Arc;
use crate::AppState;
use crate::keychain_encrypted::LinkedAccount;
use crate::connectors::lemmy;
use crate::models::FeedEntry;

#[tauri::command]
pub async fn link_lemmy_account(
    instance: String,
    username: String,
    _jwt: String,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<LinkedAccount>, String> {
    let keychain = &state.keychain;
    
    let domain = instance.replace("https://", "").replace("http://", "").trim_end_matches('/').to_string();
    let handle = format!("{}@{}", username, domain);
    
    // Create new LinkedAccount for Lemmy
    let linked = LinkedAccount {
        protocol: "lemmy".to_string(),
        identifier: handle.clone(),
        platform_identifier: Some(handle.clone()),
        display_handle: handle,
        display_name: Some(username.clone()),
        avatar_url: None,
        connected_at: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(),
        active: true,
    };
    
    // Save to keychain
    keychain.add_linked_account(linked).map_err(|e| e.to_string())?;
    
    // To properly store the JWT securely, we could put it in a dedicated field in AuthData,
    // but for the sake of this implementation we'll assume the frontend holds the JWT or it's added
    // to a lemmy_sessions_json field in AuthData if needed in the future.
    
    keychain.list_linked_accounts().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fetch_lemmy_feed(
    instance: String,
    jwt: Option<String>,
    feed_type: String, // "All", "Subscribed", "Local"
    limit: Option<i32>,
    page: Option<i32>,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<FeedEntry>, String> {
    let client = &state.http_client;
    lemmy::fetch_feed(client, &instance, jwt.as_deref(), &feed_type, limit, page).await
}

#[tauri::command]
pub async fn login_lemmy(
    instance: String,
    req: lemmy::LemmyLoginRequest,
    state: State<'_, Arc<AppState>>,
) -> Result<String, String> {
    let client = &state.http_client;
    lemmy::login(client, &instance, req).await
}
