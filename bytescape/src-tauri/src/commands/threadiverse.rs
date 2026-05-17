use tauri::State;
use crate::AppState;
use crate::keychain_encrypted::LinkedAccount;
use crate::connectors::lemmy;
use crate::models::FeedEntry;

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
        "mbin" | "piefed" => {
            // mbin and PieFed auth will be implemented in v27;
            // for now, store the password/token as the JWT placeholder
            password.clone()
        }
        other => return Err(format!("Unsupported threadiverse protocol: {}", other)),
    };

    let handle = format!("{}@{}", username, domain);

    // Create LinkedAccount
    let linked = LinkedAccount {
        protocol: protocol.clone(),
        identifier: handle.clone(),
        platform_identifier: Some(handle.clone()),
        display_handle: handle,
        display_name: Some(username.clone()),
        avatar_url: None,
        connected_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
        active: true,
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
