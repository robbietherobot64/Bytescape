use serde::{Deserialize, Serialize};

use crate::models::FeedEntry;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PieFedPost {
    pub id: String,
    pub title: String,
    pub body: String,
}

#[cfg(debug_assertions)]
pub async fn fetch_feed(
    _client: &reqwest::Client,
    _instance: &str,
    _token: Option<&str>,
    _type: &str,
    _limit: Option<i32>,
    _page: Option<i32>,
) -> Result<Vec<FeedEntry>, String> {
    // PieFed uses ActivityPub outbox fetching.
    // Stubbed for now until the exact authentication flow is confirmed.
    Ok(vec![])
}

#[cfg(not(debug_assertions))]
pub async fn fetch_feed(
    _client: &reqwest::Client,
    _instance: &str,
    _token: Option<&str>,
    _type: &str,
    _limit: Option<i32>,
    _page: Option<i32>,
) -> Result<Vec<FeedEntry>, String> {
    Ok(vec![])
}
