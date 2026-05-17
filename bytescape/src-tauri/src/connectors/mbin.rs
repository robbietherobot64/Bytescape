use serde::{Deserialize, Serialize};

use crate::models::{FeedEntry};

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MbinPost {
    pub id: String,
    pub title: String,
    pub body: String,
}

// TODO: Complete mbin API logic based on OAuth2

pub async fn fetch_feed(
    _client: &reqwest::Client,
    _instance: &str,
    _token: Option<&str>,
) -> Result<Vec<FeedEntry>, String> {
    Ok(vec![])
}
