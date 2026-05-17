use serde::{Deserialize, Serialize};

use crate::models::{FeedEntry};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PieFedPost {
    pub id: String,
    pub title: String,
    pub body: String,
}

// TODO: Complete PieFed API logic based on its custom login flow

pub async fn fetch_feed(
    _client: &reqwest::Client,
    _instance: &str,
    _token: Option<&str>,
) -> Result<Vec<FeedEntry>, String> {
    Ok(vec![])
}
