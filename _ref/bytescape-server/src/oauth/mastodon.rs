use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::Mutex;
use url::Url;

// ---------------------------------------------------------------------------
// Pending Mastodon OAuth sessions
// ---------------------------------------------------------------------------
#[derive(Debug)]
pub struct PendingAuth {
    pub user_id: uuid::Uuid,
    pub instance: String,
    pub client_id: String,
    pub client_secret: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

static PENDING_AUTHS: LazyLock<Mutex<HashMap<String, PendingAuth>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Register a pending Mastodon OAuth session, return the state token.
pub fn register_pending(
    user_id: uuid::Uuid,
    instance: &str,
    client_id: &str,
    client_secret: &str,
) -> String {
    let state = uuid::Uuid::new_v4().to_string();
    let pending = PendingAuth {
        user_id,
        instance: instance.to_string(),
        client_id: client_id.to_string(),
        client_secret: client_secret.to_string(),
        created_at: chrono::Utc::now(),
    };

    let mut store = PENDING_AUTHS.lock().expect("mastodon PENDING_AUTHS lock poisoned");
    store.retain(|_, v| (chrono::Utc::now() - v.created_at).num_minutes() < 10);
    store.insert(state.clone(), pending);
    state
}

/// Consume a pending auth by state.
pub fn consume_pending(state: &str) -> Option<PendingAuth> {
    let mut store = PENDING_AUTHS.lock().expect("mastodon PENDING_AUTHS lock poisoned");
    store.remove(state)
}

// ---------------------------------------------------------------------------
// Mastodon App registration response
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MastodonApp {
    pub id: String,
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
}

/// Register this application with a Mastodon instance.
pub async fn register_app(
    http: &reqwest::Client,
    instance: &str,
    redirect_uri: &str,
    scopes: &str,
) -> Result<MastodonApp, String> {
    // Normalize instance URL
    let base = instance.trim_end_matches('/');
    let base = if !base.starts_with("http") {
        format!("https://{}", base)
    } else {
        base.to_string()
    };

    let app_url = format!("{}/api/v1/apps", base);
    let params = [
        ("client_name", "Bytescape"),
        ("redirect_uris", redirect_uri),
        ("scopes", scopes),
        ("website", "https://bytescape.social"),
    ];

    let body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(params)
        .finish();

    let resp = http
        .post(&app_url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|e| format!("Mastodon app registration failed: {}", e))?;

    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read failed: {}", e))?;

    if !status.is_success() {
        return Err(format!("App registration failed ({}): {}", status.as_u16(), text));
    }

    serde_json::from_str::<MastodonApp>(&text)
        .map_err(|e| format!("Failed to parse app response: {} — body: {}", e, text))
}

/// Build the Mastodon OAuth authorization URL.
pub fn authorize_url(
    instance: &str,
    client_id: &str,
    redirect_uri: &str,
    state: &str,
    scope: &str,
) -> String {
    let base = instance.trim_end_matches('/');
    let base = if !base.starts_with("http") {
        format!("https://{}", base)
    } else {
        base.to_string()
    };
    format!(
        "{}/oauth/authorize?client_id={}&redirect_uri={}&response_type=code&scope={}&state={}",
        base,
        urlencoding(client_id),
        urlencoding(redirect_uri),
        urlencoding(scope),
        urlencoding(state),
    )
}

/// Start the Mastodon OAuth flow: register app + build authorize URL.
/// Returns (auth_url, state_token).
pub async fn start_oauth_flow(
    http: &reqwest::Client,
    instance: &str,
    user_id: uuid::Uuid,
    redirect_uri: &str,
) -> Result<(String, String), String> {
    eprintln!("[mastodon_oauth] Starting OAuth flow for instance: {}, user: {}", instance, user_id);
    let scopes = "read write follow";
    let app = register_app(http, instance, redirect_uri, scopes).await?;
    eprintln!("[mastodon_oauth] App registered successfully, client_id: {}", &app.client_id[..app.client_id.len().min(16)]);
    let state = register_pending(user_id, instance, &app.client_id, &app.client_secret);
    let auth_url = authorize_url(instance, &app.client_id, redirect_uri, &state, scopes);
    eprintln!("[mastodon_oauth] Auth URL: {}", &auth_url[..auth_url.len().min(80)]);
    Ok((auth_url, state))
}

// ---------------------------------------------------------------------------
// Token response from Mastodon OAuth
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MastodonTokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub scope: String,
    #[serde(default, deserialize_with = "flexible_i64")]
    pub created_at: i64,
}

fn flexible_i64<'de, D>(d: D) -> Result<i64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v: serde_json::Value = serde::Deserialize::deserialize(d)?;
    match v {
        serde_json::Value::Number(n) => n.as_i64().ok_or_else(|| serde::de::Error::custom("not i64")),
        serde_json::Value::String(s) => s.parse().map_err(serde::de::Error::custom),
        _ => Ok(0),
    }
}

/// Exchange authorization code for access token.
pub async fn exchange_code(
    http: &reqwest::Client,
    instance: &str,
    code: &str,
    client_id: &str,
    client_secret: &str,
    redirect_uri: &str,
) -> Result<MastodonTokenResponse, String> {
    let base = instance.trim_end_matches('/');
    let base = if !base.starts_with("http") {
        format!("https://{}", base)
    } else {
        base.to_string()
    };
    let token_url = format!("{}/oauth/token", base);

    let params = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("client_id", client_id),
        ("client_secret", client_secret),
        ("redirect_uri", redirect_uri),
    ];

    let body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(params)
        .finish();

    let resp = http
        .post(&token_url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|e| format!("Mastodon token request failed: {}", e))?;

    let status = resp.status();
    let text = resp.text().await.map_err(|e| format!("Read failed: {}", e))?;

    if !status.is_success() {
        return Err(format!("Token exchange failed ({}): {}", status.as_u16(), text));
    }

    serde_json::from_str::<MastodonTokenResponse>(&text)
        .map_err(|e| format!("Failed to parse token response: {} — body: {}", e, text))
}

// ---------------------------------------------------------------------------
// Mastodon API client
// ---------------------------------------------------------------------------
pub struct MastodonApiClient {
    http: reqwest::Client,
    access_token: String,
    instance: String,
}

impl MastodonApiClient {
    pub fn new(access_token: &str, instance: &str) -> Self {
        let base = instance.trim_end_matches('/');
        Self {
            http: reqwest::Client::builder()
                .connect_timeout(std::time::Duration::from_secs(5))
                .timeout(std::time::Duration::from_secs(10))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
            access_token: access_token.to_string(),
            instance: if !base.starts_with("http") {
                format!("https://{}", base)
            } else {
                base.to_string()
            },
        }
    }

    async fn api_call<T: for<'de> serde::Deserialize<'de>>(
        &self,
        path: &str,
        params: Vec<(&str, &str)>,
    ) -> Result<T, String> {
        let mut url = Url::parse(&format!("{}{}", self.instance, path))
            .map_err(|e| format!("URL parse error: {}", e))?;

        for (k, v) in &params {
            url.query_pairs_mut().append_pair(k, v);
        }

        let resp = self
            .http
            .get(url.as_str())
            .header("Authorization", format!("Bearer {}", self.access_token))
            .send()
            .await
            .map_err(|e| format!("Mastodon API call failed: {}", e))?;

        let status = resp.status();
        let text = resp.text().await.map_err(|e| format!("Read failed: {}", e))?;

        if !status.is_success() {
            return Err(format!("Mastodon API error ({}): {}", status.as_u16(), text));
        }

        serde_json::from_str(&text)
            .map_err(|e| format!("JSON parse failed: {} — body: {}", e, text))
    }

    async fn post_api_call<T: for<'de> serde::Deserialize<'de>>(
        &self,
        path: &str,
    ) -> Result<T, String> {
        let url = format!("{}{}", self.instance, path);
        let resp = self
            .http
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.access_token))
            .send()
            .await
            .map_err(|e| format!("Mastodon API call failed: {}", e))?;

        let status = resp.status();
        let text = resp.text().await.map_err(|e| format!("Read failed: {}", e))?;

        if !status.is_success() {
            return Err(format!("Mastodon API error ({}): {}", status.as_u16(), text));
        }

        serde_json::from_str(&text)
            .map_err(|e| format!("JSON parse failed: {} — body: {}", e, text))
    }

    /// Fetch the home timeline.
    pub async fn get_home_timeline(&self, limit: u32) -> Result<serde_json::Value, String> {
        self.api_call("/api/v1/timelines/home", vec![("limit", &limit.to_string())])
            .await
    }

    /// Fetch public timeline.
    pub async fn get_public_timeline(&self, local: bool, limit: u32) -> Result<serde_json::Value, String> {
        let local_str = if local { "true" } else { "false" };
        self.api_call(
            "/api/v1/timelines/public",
            vec![("local", local_str), ("limit", &limit.to_string())],
        )
        .await
    }

    /// Fetch hashtag timeline.
    pub async fn get_hashtag_timeline(&self, tag: &str, limit: u32) -> Result<serde_json::Value, String> {
        self.api_call(
            &format!("/api/v1/timelines/tag/{}", tag),
            vec![("limit", &limit.to_string())],
        )
        .await
    }

    /// Verify credentials (get current user info).
    pub async fn verify_credentials(&self) -> Result<serde_json::Value, String> {
        self.api_call("/api/v1/accounts/verify_credentials", vec![])
            .await
    }

    /// Fetch accounts this user follows. Returns Vec<(id, acct, display_name, avatar)>.
    pub async fn get_follows(&self, account_id: &str, limit: u32) -> Result<Vec<(String, String, String, Option<String>)>, String> {
        let effective_limit = if limit == 0 { 80 } else { limit };
        let result: serde_json::Value = self.api_call(
            &format!("/api/v1/accounts/{}/following", account_id),
            vec![("limit", &effective_limit.to_string())],
        ).await?;
        let arr = result.as_array().ok_or("Expected array from following endpoint")?;
        Ok(arr.iter().map(|f| {
            let id = f["id"].as_str().unwrap_or("").to_string();
            let handle = f["acct"].as_str().unwrap_or("").to_string();
            let display = f["display_name"].as_str().unwrap_or("").to_string();
            let avatar = f["avatar"].as_str().map(|s| s.to_string());
            (id, handle, display, avatar)
        }).collect())
    }

    /// Fetch accounts that follow this user. Returns Vec<(id, acct, display_name, avatar)>.
    pub async fn get_followers(&self, account_id: &str, limit: u32) -> Result<Vec<(String, String, String, Option<String>)>, String> {
        let effective_limit = if limit == 0 { 80 } else { limit };
        let result: serde_json::Value = self.api_call(
            &format!("/api/v1/accounts/{}/followers", account_id),
            vec![("limit", &effective_limit.to_string())],
        ).await?;
        let arr = result.as_array().ok_or("Expected array from followers endpoint")?;
        Ok(arr.iter().map(|f| {
            let id = f["id"].as_str().unwrap_or("").to_string();
            let handle = f["acct"].as_str().unwrap_or("").to_string();
            let display = f["display_name"].as_str().unwrap_or("").to_string();
            let avatar = f["avatar"].as_str().map(|s| s.to_string());
            (id, handle, display, avatar)
        }).collect())
    }

    /// Fetch account statuses (posts by a specific user).
    pub async fn get_account_statuses(&self, account_id: &str, limit: u32) -> Result<serde_json::Value, String> {
        self.api_call(
            &format!("/api/v1/accounts/{}/statuses", account_id),
            vec![("limit", &limit.to_string())],
        )
        .await
    }

    /// Fetch followed hashtags. Returns Vec of tag names (without #).
    pub async fn get_followed_hashtags(&self) -> Result<Vec<String>, String> {
        let result: serde_json::Value = self.api_call("/api/v1/followed_tags", vec![]).await?;
        let empty = Vec::new();
        let arr = result.as_array().unwrap_or(&empty);
        Ok(arr.iter().filter_map(|tag| tag["name"].as_str().map(|n| n.trim_start_matches('#').to_string())).collect())
    }

    /// Favourite (like) a Mastodon status.
    pub async fn favourite(&self, status_id: &str) -> Result<(), String> {
        self.post_api_call::<serde_json::Value>(&format!("/api/v1/statuses/{}/favourite", status_id)).await?;
        Ok(())
    }

    /// Unfavourite (unlike) a Mastodon status.
    pub async fn unfavourite(&self, status_id: &str) -> Result<(), String> {
        self.post_api_call::<serde_json::Value>(&format!("/api/v1/statuses/{}/unfavourite", status_id)).await?;
        Ok(())
    }

    /// Follow a Mastodon account by ID. Returns (following, requested) status.
    pub async fn follow_account(&self, account_id: &str) -> Result<(bool, bool), String> {
        let result: serde_json::Value = self.post_api_call(&format!("/api/v1/accounts/{}/follow", account_id)).await?;
        let following = result["following"].as_bool().unwrap_or(false);
        let requested = result["requested"].as_bool().unwrap_or(false);
        Ok((following, requested))
    }

    /// Unfollow a Mastodon account by ID.
    pub async fn unfollow_account(&self, account_id: &str) -> Result<(), String> {
        self.post_api_call::<serde_json::Value>(&format!("/api/v1/accounts/{}/unfollow", account_id)).await?;
        Ok(())
    }

    /// Search for accounts by query. Returns first result's ID, or None.
    pub async fn search_accounts(&self, query: &str, limit: u32) -> Result<serde_json::Value, String> {
        self.api_call(
            "/api/v1/accounts/search",
            vec![("q", query), ("limit", &limit.to_string())],
        ).await
    }

    /// Get relationships for given account IDs. Returns array with following/requested per account.
    pub async fn get_relationships(&self, account_ids: &[String]) -> Result<serde_json::Value, String> {
        if account_ids.is_empty() {
            return Ok(serde_json::json!([]));
        }
        let ids_str = account_ids.join(",");
        self.api_call(
            "/api/v1/accounts/relationships",
            vec![("id", &ids_str)],
        ).await
    }

    /// Search for a status by URL. Returns the local status ID if found.
    pub async fn resolve_status_id(&self, status_url: &str) -> Result<String, String> {
        let result: serde_json::Value = self.api_call(
            "/api/v1/search",
            vec![("q", status_url), ("resolve", "true"), ("limit", "1"), ("type", "statuses")],
        ).await?;
        let statuses = result["statuses"].as_array()
            .ok_or("No statuses in search result")?;
        if let Some(first) = statuses.first() {
            let id = first["id"].as_str()
                .ok_or("Status has no ID")?;
            Ok(id.to_string())
        } else {
            Err("Status not found via search".to_string())
        }
    }

    /// Make a POST with a JSON body.
    pub async fn post_json(&self, path: &str, body: &serde_json::Value) -> Result<serde_json::Value, String> {
        let url = format!("{}{}", self.instance, path);
        let resp = self.http
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.access_token))
            .header("Content-Type", "application/json")
            .json(body)
            .send()
            .await
            .map_err(|e| format!("Mastodon POST failed: {}", e))?;
        let status = resp.status();
        let text = resp.text().await.map_err(|e| format!("Read failed: {}", e))?;
        if !status.is_success() {
            return Err(format!("Mastodon POST error ({}): {}", status.as_u16(), text));
        }
        serde_json::from_str(&text).map_err(|e| format!("JSON parse failed: {} — body: {}", e, text))
    }

    /// Post a new status to Mastodon. Returns (status_id, status_url).
    pub async fn post_status(
        &self,
        text: &str,
        media_ids: Vec<String>,
        visibility: &str,
    ) -> Result<(String, String), String> {
        let body = serde_json::json!({
            "status": text,
            "media_ids": media_ids,
            "visibility": visibility,
        });
        let result = self.post_json("/api/v1/statuses", &body).await?;
        let status_id = result["id"].as_str().unwrap_or("").to_string();
        let status_url = result["url"].as_str().unwrap_or("").to_string();
        Ok((status_id, status_url))
    }

    /// Upload media to Mastodon. Returns the media ID.
    pub async fn upload_media(
        &self,
        file_bytes: Vec<u8>,
        mime_type: &str,
        description: Option<&str>,
    ) -> Result<String, String> {
        let url = format!("{}/api/v1/media", self.instance);

        let desc = description.unwrap_or("").to_string();
        let filename = format!("upload.{}", mime_type.split('/').last().unwrap_or("jpg"));
        let form = reqwest::multipart::Form::new()
            .part("file", reqwest::multipart::Part::bytes(file_bytes)
                .mime_str(mime_type)
                .map_err(|e| format!("Invalid mime type: {}", e))?
                .file_name(filename))
            .text("description", desc);

        let resp = self.http
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.access_token))
            .multipart(form)
            .send()
            .await
            .map_err(|e| format!("Mastodon media upload failed: {}", e))?;

        let status = resp.status();
        let text = resp.text().await.map_err(|e| format!("Read failed: {}", e))?;
        if !status.is_success() {
            return Err(format!("Media upload failed ({}): {}", status.as_u16(), &text[..text.len().min(200)]));
        }

        let json: serde_json::Value = serde_json::from_str(&text)
            .map_err(|e| format!("JSON parse failed: {} — body: {}", e, text))?;

        Ok(json["id"].as_str().unwrap_or("").to_string())
    }

    /// Reblog (boost) a status on Mastodon.
    pub async fn reblog(&self, status_id: &str) -> Result<serde_json::Value, String> {
        self.post_api_call(&format!("/api/v1/statuses/{}/reblog", status_id)).await
    }

    /// Unreblog (unboost) a status on Mastodon.
    pub async fn unreblog(&self, status_id: &str) -> Result<serde_json::Value, String> {
        self.post_api_call(&format!("/api/v1/statuses/{}/unreblog", status_id)).await
    }

    /// Delete a status from Mastodon.
    pub async fn delete_status(&self, status_id: &str) -> Result<(), String> {
        let url = format!("{}/api/v1/statuses/{}", self.instance, status_id);
        let resp = self.http
            .delete(&url)
            .header("Authorization", format!("Bearer {}", self.access_token))
            .send()
            .await
            .map_err(|e| format!("Mastodon delete failed: {}", e))?;

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Mastodon delete failed ({}): {}", status, &text[..text.len().min(200)]));
        }

        Ok(())
    }
}

/// Login with Mastodon email + password. Returns access token + handle.
pub async fn login_with_password(
    http: &reqwest::Client,
    instance: &str,
    email: &str,
    password: &str,
    redirect_uri: &str,
) -> Result<(String, String, String, String, u64, u64, u64), String> {
    let base = instance.trim_end_matches('/');
    let base = if !base.starts_with("http") { format!("https://{}", base) } else { base.to_string() };

    // Create an app on this instance
    let app_url = format!("{}/api/v1/apps", base);
    let params = [
        ("client_name", "Bytescape"),
        ("redirect_uris", redirect_uri),
        ("scopes", "read write follow"),
        ("website", "https://bytescape.social"),
    ];
    let body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(params)
        .finish();

    let resp = http
        .post(&app_url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .await
        .map_err(|e| format!("App registration failed: {}", e))?;
    let app: serde_json::Value = resp.json().await.map_err(|e| format!("App parse failed: {}", e))?;
    let client_id = app["client_id"].as_str().ok_or("No client_id")?;
    let client_secret = app["client_secret"].as_str().ok_or("No client_secret")?;

    // Get token with password grant
    let token_url = format!("{}/oauth/token", base);
    let token_params = [
        ("grant_type", "password"),
        ("client_id", client_id),
        ("client_secret", client_secret),
        ("username", email),
        ("password", password),
        ("scope", "read write follow"),
    ];
    let token_body = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(token_params)
        .finish();

    let token_resp = http
        .post(&token_url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(token_body)
        .send()
        .await
        .map_err(|e| format!("Token request failed: {}", e))?;

    let status = token_resp.status();
    let text = token_resp.text().await.map_err(|e| format!("Read failed: {}", e))?;
    if !status.is_success() {
        return Err(format!("Login failed ({}): {}", status.as_u16(), text));
    }

    let token: serde_json::Value = serde_json::from_str(&text)
        .map_err(|e| format!("Token parse failed: {} — body: {}", e, text))?;
    let access_token = token["access_token"].as_str().ok_or("No access_token")?.to_string();

    // Verify credentials to get handle
    let client = MastodonApiClient::new(&access_token, &base);
    let creds = client.verify_credentials().await?;
    let handle = creds["acct"].as_str().unwrap_or("unknown").to_string();
    let display_name = creds["display_name"].as_str().unwrap_or(&handle).to_string();
    let external_id = creds["id"].as_str().unwrap_or(&handle).to_string();
    let followers = creds["followers_count"].as_u64().unwrap_or(0);
    let following = creds["following_count"].as_u64().unwrap_or(0);
    let posts = creds["statuses_count"].as_u64().unwrap_or(0);

    Ok((access_token, handle, display_name, external_id, followers, following, posts))
}

fn urlencoding(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}
