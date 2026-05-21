//! WebFinger for AP actor discovery (RFC 7033).

use axum::extract::{Query, State};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebFingerResponse {
    pub subject: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aliases: Option<Vec<String>>,
    pub links: Vec<WebFingerLink>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebFingerLink {
    pub rel: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub link_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
}

pub fn generate_webfinger(username: &str) -> WebFingerResponse {
    let domain = crate::activitypub::actor::AP_DOMAIN;
    let actor_url = format!("https://{}/@{}", domain, username);
    WebFingerResponse {
        subject: format!("acct:{}@{}", username, domain),
        aliases: Some(vec![actor_url.clone()]),
        links: vec![
            WebFingerLink {
                rel: "self".to_string(),
                link_type: Some("application/activity+json".to_string()),
                href: Some(actor_url),
            },
            WebFingerLink {
                rel: "http://webfinger.net/rel/profile-page".to_string(),
                link_type: Some("text/html".to_string()),
                href: Some(format!("https://{}/@{}", domain, username)),
            },
        ],
    }
}

/// Query params for WebFinger: ?resource=acct:user@domain
#[derive(Deserialize)]
pub struct WebFingerQuery {
    pub resource: String,
}

pub async fn webfinger_handler(
    Query(params): Query<WebFingerQuery>,
) -> Result<Json<serde_json::Value>, crate::error::AppError> {
    let resource = &params.resource;
    if let Some(acct) = resource.strip_prefix("acct:") {
        if let Some(username) = acct.split('@').next() {
            let wf = generate_webfinger(username);
            return Ok(Json(serde_json::to_value(&wf).unwrap()));
        }
    }
    Err(crate::error::AppError::BadRequest("Invalid resource".to_string()))
}
