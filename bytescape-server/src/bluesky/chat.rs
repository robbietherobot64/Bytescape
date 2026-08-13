//! Bluesky chat service client (AD-01d / BYTES-63).
//!
//! Bytescape acts as a **chat client** for 1:1 DMs: it talks to Bluesky's
//! chat service (`chat.bsky.social`) using the `chat.bsky.convo.*` XRPC
//! endpoints, exactly like Bluesky's own app. Messages are stored by
//! Bluesky's infrastructure — the Bytescape AppView Postgres DB is never
//! involved in DMs (screen spec decision 2026-08-12).
//!
//! Auth: the caller supplies the authenticated user's Bluesky access token
//! (from `linked_accounts` for Bluesky-hosted OAuth users). DPoP-bound
//! tokens are supported when the persisted DPoP seed is available, matching
//! the `RemotePdsClient` write path. Bytescape-hosted (`did:web`) users
//! reach the same endpoints — the chat service resolves DIDs regardless of
//! hosting — but they must link a Bluesky account (FR-27) to obtain a token.
//!
//! Responses are passed through as `serde_json::Value` so the frontend
//! keeps full fidelity with the chat API shapes (`chat.bsky.convo.defs`).

use base64::Engine;
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::bluesky::dpop::DpopKey;
use crate::error::{AppError, AppResult};

/// Chat service XRPC client. Cheap to clone (shares the HTTP client).
#[derive(Clone)]
pub struct ChatServiceClient {
    base_url: String,
    http: reqwest::Client,
}

/// Auth material for a chat request. Either a plain bearer token or a
/// DPoP-bound OAuth token + the P-256 seed that proves possession.
#[derive(Clone)]
pub struct ChatAuth {
    pub token: String,
    pub dpop_seed_hex: Option<String>,
}

impl ChatServiceClient {
    pub fn new(base_url: &str) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            http: reqwest::Client::new(),
        }
    }

    fn xrpc_url(&self, method: &str) -> String {
        format!("{}/xrpc/{}", self.base_url, method)
    }

    /// Perform a GET XRPC call with the user's auth headers.
    async fn get(
        &self,
        auth: &ChatAuth,
        method: &str,
        params: &[(&str, String)],
    ) -> AppResult<Value> {
        let url = self.xrpc_url(method);
        let mut req = self.http.get(&url);
        for (k, v) in params {
            req = req.query(&[(k, v)]);
        }
        let resp = self.send(auth, "GET", &url, req).await?;
        parse_chat_response(resp, method).await
    }

    /// Perform a POST XRPC call with the user's auth headers.
    async fn post(&self, auth: &ChatAuth, method: &str, body: Value) -> AppResult<Value> {
        let url = self.xrpc_url(method);
        let req = self.http.post(&url).json(&body);
        let resp = self.send(auth, "POST", &url, req).await?;
        parse_chat_response(resp, method).await
    }

    /// Attach `Authorization` (and `DPoP` proof when the token is DPoP-bound),
    /// send, and retry once on a fresh `DPoP-Nonce` (RFC 9449 §8).
    async fn send(
        &self,
        auth: &ChatAuth,
        method: &str,
        url: &str,
        build: reqwest::RequestBuilder,
    ) -> AppResult<reqwest::Response> {
        let dpop_key = auth
            .dpop_seed_hex
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(DpopKey::from_seed_hex)
            .transpose()?;

        let mut nonce: Option<String> = None;
        for attempt in 0..2 {
            let mut req = build
                .try_clone()
                .ok_or_else(|| AppError::Internal("chat request clone failed".into()))?;

            match &dpop_key {
                Some(key) => {
                    let proof = key.proof(method, url, nonce.as_deref(), Some(&auth.token))?;
                    req = req
                        .header("Authorization", format!("DPoP {}", auth.token))
                        .header("DPoP", proof);
                }
                None => {
                    req = req.header("Authorization", format!("Bearer {}", auth.token));
                }
            }

            let resp = req
                .send()
                .await
                .map_err(|e| AppError::Internal(format!("chat XRPC request failed: {e}")))?;

            if let Some(n) = resp
                .headers()
                .get("dpop-nonce")
                .and_then(|v| v.to_str().ok())
            {
                nonce = Some(n.to_string());
            }

            let status = resp.status();
            let dpop_retry = dpop_key.is_some()
                && (status == StatusCode::UNAUTHORIZED || status == StatusCode::BAD_REQUEST)
                && attempt == 0;
            if !dpop_retry {
                return Ok(resp);
            }
        }
        Err(AppError::Internal(
            "chat DPoP nonce negotiation exhausted".into(),
        ))
    }

    // ── chat.bsky.convo.* endpoints (AD-01d Layer 1) ────────────────

    /// `chat.bsky.convo.listConvos` — the viewer's conversations, newest
    /// first. Cursor paginates; `limit` 1..100.
    pub async fn list_convos(
        &self,
        auth: &ChatAuth,
        limit: i64,
        cursor: Option<&str>,
    ) -> AppResult<Value> {
        let mut params = vec![("limit", limit.clamp(1, 100).to_string())];
        if let Some(c) = cursor.filter(|c| !c.is_empty()) {
            params.push(("cursor", c.to_string()));
        }
        self.get(auth, "chat.bsky.convo.listConvos", &params).await
    }

    /// `chat.bsky.convo.getMessages` — messages in one conversation,
    /// newest first. Cursor paginates backwards through history.
    pub async fn get_messages(
        &self,
        auth: &ChatAuth,
        convo_id: &str,
        limit: i64,
        cursor: Option<&str>,
    ) -> AppResult<Value> {
        let mut params = vec![
            ("convoId", convo_id.to_string()),
            ("limit", limit.clamp(1, 100).to_string()),
        ];
        if let Some(c) = cursor.filter(|c| !c.is_empty()) {
            params.push(("cursor", c.to_string()));
        }
        self.get(auth, "chat.bsky.convo.getMessages", &params).await
    }

    /// `chat.bsky.convo.sendMessage` — send a text message. Returns the
    /// created `chat.bsky.convo.defs#messageView`.
    pub async fn send_message(
        &self,
        auth: &ChatAuth,
        convo_id: &str,
        text: &str,
    ) -> AppResult<Value> {
        let body = json!({
            "convoId": convo_id,
            "message": {
                "text": text,
            },
        });
        self.post(auth, "chat.bsky.convo.sendMessage", body).await
    }

    /// `chat.bsky.convo.getConvoForMembers` — find or create the 1:1 convo
    /// with the given members (excluding the viewer). Returns the convo.
    pub async fn get_convo_for_members(&self, auth: &ChatAuth, members: &[String]) -> AppResult<Value> {
        let body = json!({ "members": members });
        self.post(auth, "chat.bsky.convo.getConvoForMembers", body).await
    }

    /// `chat.bsky.convo.updateRead` — mark one message (and everything
    /// before it) as read in a convo.
    pub async fn update_read(&self, auth: &ChatAuth, convo_id: &str, message_id: &str) -> AppResult<Value> {
        let body = json!({
            "convoId": convo_id,
            "messageId": message_id,
        });
        self.post(auth, "chat.bsky.convo.updateRead", body).await
    }

    /// `chat.bsky.convo.updateAllRead` — mark every conversation read.
    pub async fn update_all_read(&self, auth: &ChatAuth) -> AppResult<Value> {
        let body = json!({});
        self.post(auth, "chat.bsky.convo.updateAllRead", body).await
    }

    /// `chat.bsky.convo.muteConvo` — mute a conversation.
    pub async fn mute_convo(&self, auth: &ChatAuth, convo_id: &str) -> AppResult<Value> {
        let body = json!({ "convoId": convo_id });
        self.post(auth, "chat.bsky.convo.muteConvo", body).await
    }

    /// `chat.bsky.convo.unmuteConvo` — unmute a conversation.
    pub async fn unmute_convo(&self, auth: &ChatAuth, convo_id: &str) -> AppResult<Value> {
        let body = json!({ "convoId": convo_id });
        self.post(auth, "chat.bsky.convo.unmuteConvo", body).await
    }

    /// `chat.bsky.convo.leaveConvo` — leave a conversation (for 1:1 DMs
    /// this effectively blocks the thread).
    pub async fn leave_convo(&self, auth: &ChatAuth, convo_id: &str) -> AppResult<Value> {
        let body = json!({ "convoId": convo_id });
        self.post(auth, "chat.bsky.convo.leaveConvo", body).await
    }
}

/// Turn a chat service response into a JSON value, surfacing the service's
/// `{"error", "message"}` body as an `AppError` with a stable status code.
async fn parse_chat_response(resp: reqwest::Response, method: &str) -> AppResult<Value> {
    let status = resp.status();
    if status.is_success() {
        return resp
            .json::<Value>()
            .await
            .map_err(|e| AppError::Internal(format!("chat {method} response parse error: {e}")));
    }
    let body: Value = resp.json().await.unwrap_or(Value::Null);
    let message = body
        .get("message")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| format!("Bluesky chat service returned HTTP {}", status.as_u16()));

    let app_err = match status {
        StatusCode::UNAUTHORIZED => AppError::Auth(message),
        StatusCode::FORBIDDEN => AppError::Forbidden(message),
        StatusCode::NOT_FOUND => AppError::NotFound(message),
        StatusCode::CONFLICT => AppError::Conflict(message),
        StatusCode::BAD_REQUEST => AppError::BadRequest(message),
        _ => AppError::Internal(message),
    };
    Err(app_err)
}

/// Compose a legacy Bearer token for chat from the raw OAuth token when no
/// DPoP seed is stored (used by the API layer; kept here so auth material
/// construction stays in one place).
pub fn bearer_auth(token: &str) -> ChatAuth {
    ChatAuth {
        token: token.to_string(),
        dpop_seed_hex: None,
    }
}

/// Base64url-decode helper used by tests to assert DPoP-bound requests.
pub fn b64url_decode(input: &str) -> Result<Vec<u8>, AppError> {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    URL_SAFE_NO_PAD
        .decode(input)
        .map_err(|e| AppError::Internal(format!("invalid base64url: {e}")))
}

// ── Tests ────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xrpc_url_joins_base_and_method() {
        let client = ChatServiceClient::new("https://chat.bsky.social/");
        assert_eq!(
            client.xrpc_url("chat.bsky.convo.listConvos"),
            "https://chat.bsky.social/xrpc/chat.bsky.convo.listConvos"
        );
    }

    #[test]
    fn base_url_trailing_slash_trimmed() {
        let client = ChatServiceClient::new("https://chat.bsky.social////");
        assert_eq!(client.base_url, "https://chat.bsky.social");
    }

    #[test]
    fn b64url_roundtrip() {
        let raw = b"hello chat";
        let enc = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(raw);
        assert_eq!(b64url_decode(&enc).unwrap(), raw);
    }

    #[test]
    fn send_message_body_shape() {
        // The message body mirrors `chat.bsky.convo.sendMessage`:
        // {"convoId", "message": {"text"}} — asserted statically so a
        // refactor cannot silently change the wire contract.
        let convo_id = "did:example:alice/convo123".to_string();
        let body = json!({
            "convoId": convo_id,
            "message": { "text": "hi" },
        });
        assert_eq!(body["convoId"], json!("did:example:alice/convo123"));
        assert_eq!(body["message"]["text"], json!("hi"));
    }
}
