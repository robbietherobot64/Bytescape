use crate::models::FeedEntry;

/// PieFed is Lemmy-API-compatible. We delegate to the Lemmy connector
/// with source="piefed" overwritten on the resulting entries.
///
/// PieFed instances expose the standard Lemmy v3 API (`/api/v3/...`),
/// so there is no need for a separate implementation. Auth also uses
/// the same JWT flow as Lemmy.

/// Login to a PieFed instance (delegates to Lemmy login endpoint).
pub async fn login(
    client: &reqwest::Client,
    instance: &str,
    username: &str,
    password: &str,
) -> Result<String, String> {
    let req = crate::connectors::lemmy::LemmyLoginRequest {
        username_or_email: username.to_string(),
        password: password.to_string(),
    };
    crate::connectors::lemmy::login(client, instance, req).await
}

/// Fetch posts from a PieFed instance using the Lemmy-compatible API.
///
/// Delegates to `lemmy::fetch_feed` and rewrites `source` to "piefed"
/// and `id` prefix to "piefed:" so the frontend can distinguish them.
pub async fn fetch_feed(
    client: &reqwest::Client,
    instance: &str,
    token: Option<&str>,
    type_: &str,
    limit: Option<i32>,
    page: Option<i32>,
) -> Result<Vec<FeedEntry>, String> {
    let mut entries = crate::connectors::lemmy::fetch_feed(
        client, instance, token, type_, limit, page,
    ).await?;

    // Rebrand entries from "lemmy" to "piefed"
    for entry in &mut entries {
        entry.source = "piefed".to_string();
        entry.id = entry.id.replacen("lemmy:", "piefed:", 1);
    }

    Ok(entries)
}
