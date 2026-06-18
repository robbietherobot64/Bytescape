use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum FediversePlatform {
    Mastodon,
    Pixelfed,
    Lemmy,
    PeerTube,
    PieFed,
    Unknown,
}

pub async fn detect_platform(http: &reqwest::Client, instance: &str) -> Result<FediversePlatform, String> {
    let base = instance.trim_end_matches('/');
    let base = if !base.starts_with("http") { format!("https://{}", base) } else { base.to_string() };

    let wk_url = format!("{}/.well-known/nodeinfo", base);
    let resp = http.get(&wk_url).send().await
        .map_err(|_e| format!("Could not reach {} for platform detection. Check the URL and try again.", instance))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("Instance {} does not expose platform info (nodeinfo). Please specify the platform type manually.", instance));
    }
    let wk: serde_json::Value = resp.json().await.map_err(|e| format!("Failed to parse nodeinfo response: {}", e))?;

    let links = wk["links"].as_array().ok_or("No links in nodeinfo well-known")?;
    let ni_link = links.iter().find(|l| {
        l["rel"].as_str() == Some("http://nodeinfo.diaspora.software/ns/schema/2.0")
            || l["rel"].as_str() == Some("http://nodeinfo.diaspora.software/ns/schema/2.1")
    });
    let ni_href = ni_link.and_then(|l| l["href"].as_str()).ok_or("No nodeinfo link found")?;

    let ni_url = if ni_href.starts_with("http") { ni_href.to_string() } else { format!("{}{}", base, ni_href) };
    let ni_resp = http.get(&ni_url).send().await.map_err(|e| format!("Failed to fetch nodeinfo data: {}", e))?;
    let ni: serde_json::Value = ni_resp.json().await.map_err(|e| format!("Failed to parse nodeinfo data: {}", e))?;

    let software = ni["software"]["name"].as_str().unwrap_or("").to_lowercase();
    match software.as_str() {
        "mastodon" => Ok(FediversePlatform::Mastodon),
        "pixelfed" => Ok(FediversePlatform::Pixelfed),
        "lemmy" => Ok(FediversePlatform::Lemmy),
        "peertube" => Ok(FediversePlatform::PeerTube),
        "piefed" | "piefederation" => Ok(FediversePlatform::PieFed),
        "friendica" => Ok(FediversePlatform::Mastodon),
        "akkoma" | "pleroma" => Ok(FediversePlatform::Mastodon),
        _ => Ok(FediversePlatform::Unknown),
    }
}
