use axum::{
    extract::{Json as AxumJson, Path, Query, State},
    http::HeaderMap,
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::AppError;
use crate::{auth, db, AppState};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/chat/conversations", get(list_conversations))
        .route("/api/chat/conversations", post(start_conversation))
        .route("/api/chat/conversations/{id}/messages", get(get_messages).post(send_message))
        .route("/api/chat/sync", post(sync_chat))
}

fn extract_user_id(headers: &HeaderMap, secret: &str) -> Result<uuid::Uuid, AppError> {
    let auth = headers
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .ok_or_else(|| AppError::Auth("Missing or invalid Authorization header".into()))?;
    let claims = auth::validate_token(auth, secret)?;
    uuid::Uuid::parse_str(&claims.sub).map_err(|_| AppError::Auth("Invalid user ID in token".into()))
}

// === Conversation List ===

#[derive(Serialize)]
struct ConversationView {
    id: String,
    platform: String,
    name: String,
    avatar: Option<String>,
    last_message: Option<String>,
    last_sent_at: Option<String>,
    unread_count: u32,
}

async fn list_conversations(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<AxumJson<Vec<ConversationView>>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let accounts = db::accounts::LinkedAccountRow::find_by_provider(
        &state.db, user_id, "bluesky"
    ).await.map_err(AppError::Database)?;

    eprintln!("[list_conversations] found {} Bluesky accounts for user {}", accounts.len(), user_id);

    let mut conversations = vec![];

    for account in accounts {
        let client = match build_bluesky_client(&account).await {
            Some(c) => {
                eprintln!("[list_conversations] built client for account {}", account.external_id);
                c
            }
            None => {
                eprintln!("[list_conversations] Failed to build Bluesky client for account {}", account.external_id);
                continue;
            }
        };

        let convos = match client.list_convos(50, None::<&str>).await {
            Ok(c) => {
                eprintln!("[list_conversations] list_convos success for {}: {} convos", account.external_id,
                    c["convos"].as_array().map_or(0, |a| a.len()));
                c
            }
            Err(e) => {
                eprintln!("[list_conversations] list_convos ERROR for {}: {}", account.external_id, e);
                continue;
            }
        };

        if let Some(arr) = convos["convos"].as_array() {
            for c in arr {
        let members_arr = c["members"].as_array().cloned().unwrap_or_default();
        // Use the first member that is NOT the current user as the convo name
        let empty_obj = serde_json::json!({});
        let other = members_arr.iter().find(|m| {
            m["did"].as_str() != Some(account.external_id.as_str())
        }).cloned().unwrap_or_else(|| members_arr.first().cloned().unwrap_or(empty_obj));

                let name = other["displayName"].as_str()
                    .filter(|s| !s.is_empty())
                    .or(other["handle"].as_str())
                    .unwrap_or("Unknown")
                    .to_string();
                let avatar: Option<String> = other["avatar"].as_str().map(|s: &str| s.to_string());

                let last_msg: Option<String> = c["lastMessage"]["text"].as_str().map(|s: &str| s.to_string());
                let last_sent: Option<String> = c["lastMessage"]["sentAt"].as_str().map(|s: &str| s.to_string());

                conversations.push(ConversationView {
                    id: c["id"].as_str().unwrap_or("").to_string(),
                    platform: "bluesky".to_string(),
                    name,
                    avatar,
                    last_message: last_msg,
                    last_sent_at: last_sent,
                    unread_count: c["unreadCount"].as_u64().unwrap_or(0) as u32,
                });
            }
        }
    }

    // Sort by most recent message (Bluesky sentAt)
    conversations.sort_by(|a, b| {
        b.last_sent_at.as_ref().unwrap_or(&String::new())
            .cmp(a.last_sent_at.as_ref().unwrap_or(&String::new()))
    });

    Ok(AxumJson(conversations))
}

// === Start New Conversation ===

#[derive(Deserialize)]
struct StartConversationReq {
    handle: String,
}

async fn start_conversation(
    State(state): State<AppState>,
    headers: HeaderMap,
    AxumJson(body): AxumJson<StartConversationReq>,
) -> Result<AxumJson<ConversationView>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    eprintln!("[start_conversation] user_id={} handle={}", user_id, body.handle);

    let accounts = db::accounts::LinkedAccountRow::find_by_provider(
        &state.db, user_id, "bluesky"
    ).await.map_err(AppError::Database)?;
    eprintln!("[start_conversation] found {} Bluesky accounts", accounts.len());

    for account in accounts {
        let client = match build_bluesky_client(&account).await {
            Some(c) => c,
            None => {
                eprintln!("[start_conversation] failed to build client for {}", account.external_id);
                continue;
            }
        };

        // Resolve handle to DID
        let did = match client.resolve_handle(&body.handle).await {
            Ok(d) => {
                eprintln!("[start_conversation] resolved {} -> {}", body.handle, d);
                d
            }
            Err(e1) => {
                eprintln!("[start_conversation] resolve_handle error: {}. Trying fallback.", e1);
                let with_suffix = format!("{}.bsky.social", body.handle);
                match client.resolve_handle(&with_suffix).await {
                    Ok(d) => {
                        eprintln!("[start_conversation] fallback resolved {} -> {}", with_suffix, d);
                        d
                    }
                    Err(e2) => {
                        eprintln!("[start_conversation] fallback resolve error: {}", e2);
                        return Err(AppError::Internal(format!("Failed to resolve handle: {}", e2)));
                    }
                }
            }
        };

        eprintln!("[start_conversation] calling get_convo_for_members with members=[{}, {}]", account.external_id, did);
        let result = match client.get_convo_for_members(&[&account.external_id, &did]).await {
            Ok(r) => {
                eprintln!("[start_conversation] get_convo_for_members success: {}", r["convo"]["id"].as_str().unwrap_or("(no id)"));
                r
            }
            Err(e) => {
                eprintln!("[start_conversation] get_convo_for_members ERROR: {}", e);
                return Err(AppError::Internal(format!("Bluesky getConvoForMembers failed: {}", e)));
            }
        };

        let convo = &result["convo"];
        let members_arr = convo["members"].as_array().cloned().unwrap_or_default();
        eprintln!("[start_conversation] convo members count: {}", members_arr.len());
        for (i, m) in members_arr.iter().enumerate() {
            eprintln!("[start_conversation] member[{}]: did={} handle={} displayName={}",
                i,
                m["did"].as_str().unwrap_or("(none)"),
                m["handle"].as_str().unwrap_or("(none)"),
                m["displayName"].as_str().unwrap_or("(none)")
            );
        }

        let empty_obj = serde_json::json!({});
        let other = members_arr.iter().find(|m| {
            m["did"].as_str() != Some(account.external_id.as_str())
        }).cloned().unwrap_or_else(|| members_arr.first().cloned().unwrap_or(empty_obj));

        let name = other["displayName"].as_str()
            .filter(|s| !s.is_empty())
            .or(other["handle"].as_str())
            .unwrap_or("Unknown")
            .to_string();
        let avatar: Option<String> = other["avatar"].as_str().map(|s: &str| s.to_string());

        let last_msg: Option<String> = convo["lastMessage"]["text"].as_str().map(|s: &str| s.to_string());
        let last_sent: Option<String> = convo["lastMessage"]["sentAt"].as_str().map(|s: &str| s.to_string());

        eprintln!("[start_conversation] returning convo id={} name={}", convo["id"].as_str().unwrap_or(""), name);
        return Ok(AxumJson(ConversationView {
            id: convo["id"].as_str().unwrap_or("").to_string(),
            platform: "bluesky".to_string(),
            name,
            avatar,
            last_message: last_msg,
            last_sent_at: last_sent,
            unread_count: convo["unreadCount"].as_u64().unwrap_or(0) as u32,
        }));
    }

    Err(AppError::NotFound("No linked Bluesky account found".into()))
}

// === Get Messages ===

#[derive(Deserialize)]
struct MessagesQuery {
    limit: Option<i64>,
    offset: Option<i64>,
}

#[derive(Serialize)]
struct ChatMessageView {
    id: String,
    sender_id: String,
    sender_name: String,
    sender_avatar: Option<String>,
    content: String,
    sent_at: String,
    platform: String,
}

async fn get_messages(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(convo_id): Path<String>,
    Query(query): Query<MessagesQuery>,
) -> Result<AxumJson<Vec<ChatMessageView>>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let limit = query.limit.unwrap_or(50).min(100);
    let offset = query.offset.unwrap_or(0);

    let accounts = db::accounts::LinkedAccountRow::find_by_provider(
        &state.db, user_id, "bluesky"
    ).await.map_err(AppError::Database)?;

    for account in accounts {
        let client = build_bluesky_client(&account).await
            .ok_or_else(|| AppError::Internal("Bluesky client failed".into()))?;

        let cached = db::chat::ChatMessageRow::list_for_conversation(
            &state.db, "bluesky", &convo_id, limit, offset
        ).await.map_err(AppError::Database)?;

        if !cached.is_empty() {
            return Ok(AxumJson(
                cached.into_iter().map(|m| {
                    let sid = m.sender_id;
                    ChatMessageView {
                        id: m.message_id,
                        sender_id: sid.clone(),
                        sender_name: m.sender_name.unwrap_or(sid),
                        sender_avatar: m.sender_avatar,
                        content: m.content,
                        sent_at: m.sent_at.to_rfc3339(),
                        platform: m.platform,
                    }
                }).collect()
            ));
        }

        // Fallback: fetch from Bluesky
        let msgs = client.get_messages(&convo_id, limit as u32, None::<&str>).await
            .map_err(|e| AppError::Internal(format!("Bluesky getMessages failed: {}", e)))?;

        let mut views = vec![];
        if let Some(arr) = msgs["messages"].as_array() {
            for msg in arr {
                let msg_type = msg["$type"].as_str().unwrap_or("");
                if msg_type != "chat.bsky.convo.defs#messageView" {
                    continue; // Skip deleted/system messages for MVP
                }
                let sender_did = msg["sender"]["did"].as_str().unwrap_or("");
                let text = msg["text"].as_str().unwrap_or("");
                let sent = msg["sentAt"].as_str().unwrap_or("");
                let msg_id = msg["id"].as_str().unwrap_or("");

                // Resolve sender name from relatedProfiles
                let sender_name = get_sender_name(&msgs, sender_did);
                let sender_avatar = get_sender_avatar(&msgs, sender_did);

                views.push(ChatMessageView {
                    id: msg_id.to_string(),
                    sender_id: sender_did.to_string(),
                    sender_name,
                    sender_avatar,
                    content: text.to_string(),
                    sent_at: sent.to_string(),
                    platform: "bluesky".to_string(),
                });

                // Cache in background (fire-and-forget)
                let pool = state.db.clone();
                let pid = account.id.to_string();
                let cid = convo_id.clone();
                let mid = msg_id.to_string();
                let sid = sender_did.to_string();
                let sn = get_sender_name(&msgs, sender_did);
                let sa = get_sender_avatar(&msgs, sender_did);
                let t = text.to_string();
                let ts = chrono::DateTime::parse_from_rfc3339(sent)
                    .map(|d| d.with_timezone(&chrono::Utc))
                    .unwrap_or_else(|_| chrono::Utc::now());
                tokio::spawn(async move {
                    let _ = db::chat::ChatMessageRow::upsert(
                        &pool, "bluesky", &cid, Some(&pid), &mid, &sid, Some(&sn), sa.as_deref(), &t, ts
                    ).await;
                });
            }
        }

        return Ok(AxumJson(views));
    }

    Err(AppError::NotFound("Conversation not found or not linked to Bluesky".into()))
}

// === Send Message ===

#[derive(Deserialize)]
struct SendMessageReq {
    text: String,
}

async fn send_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(convo_id): Path<String>,
    AxumJson(body): AxumJson<SendMessageReq>,
) -> Result<AxumJson<ChatMessageView>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let accounts = db::accounts::LinkedAccountRow::find_by_provider(
        &state.db, user_id, "bluesky"
    ).await.map_err(AppError::Database)?;

    for account in accounts {
        let client = build_bluesky_client(&account).await
            .ok_or_else(|| AppError::Internal("Bluesky client failed".into()))?;

        let result: serde_json::Value = client.send_message(&convo_id, &body.text).await
            .map_err(|e| AppError::Internal(format!("Bluesky sendMessage failed: {}", e)))?;

        let msg = &result;
        let sender_did = msg["sender"]["did"].as_str().unwrap_or(&account.external_id);
        let sent = msg["sentAt"].as_str().unwrap_or("");
        let msg_id = msg["id"].as_str().unwrap_or("");

        return Ok(AxumJson(ChatMessageView {
            id: msg_id.to_string(),
            sender_id: sender_did.to_string(),
            sender_name: account.external_username.clone(),
            sender_avatar: None,
            content: body.text.clone(),
            sent_at: sent.to_string(),
            platform: "bluesky".to_string(),
        }));
    }

    Err(AppError::NotFound("No linked Bluesky account found".into()))
}

// === Sync ===

async fn sync_chat(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<AxumJson<serde_json::Value>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;

    let accounts = db::accounts::LinkedAccountRow::find_by_provider(
        &state.db, user_id, "bluesky"
    ).await.map_err(AppError::Database)?;

    for account in accounts {
        let client = build_bluesky_client(&account).await
            .ok_or_else(|| AppError::Internal("Bluesky client failed".into()))?;

        let log: serde_json::Value = client.get_log(None::<&str>).await
            .map_err(|e| AppError::Internal(format!("Bluesky getLog failed: {}", e)))?;

        let mut to_cache: Vec<(String, String, String, String, chrono::DateTime<chrono::Utc>)> = vec![];
        if let Some(logs) = log["logs"].as_array() {
            for entry in logs {
                if let Some(msg) = entry["message"].as_object() {
                    let msg_type = msg["$type"].as_str().unwrap_or("");
                    if msg_type == "chat.bsky.convo.defs#messageView" {
                        let convo_id = entry["convoId"].as_str().unwrap_or("").to_string();
                        let msg_id = msg["id"].as_str().unwrap_or("").to_string();
                        let sender = msg["sender"]["did"].as_str().unwrap_or("").to_string();
                        let text = msg["text"].as_str().unwrap_or("").to_string();
                        let sent = msg["sentAt"].as_str().unwrap_or("");
                        let ts = chrono::DateTime::parse_from_rfc3339(sent)
                            .map(|d| d.with_timezone(&chrono::Utc))
                            .unwrap_or_else(|_| chrono::Utc::now());
                        to_cache.push((convo_id, msg_id, sender, text, ts));
                    }
                }
            }
        }

        let pid = account.id.to_string();
        let pool = state.db.clone();
        tokio::spawn(async move {
            for (convo_id, msg_id, sender, text, ts) in to_cache {
                let _ = db::chat::ChatMessageRow::upsert(
                    &pool, "bluesky", &convo_id, Some(&pid), &msg_id, &sender, None, None, &text, ts
                ).await;
            }
        });
    }

    Ok(AxumJson(serde_json::json!({"synced": true})))
}

// === Helpers ===

async fn build_bluesky_client(account: &db::accounts::LinkedAccountRow) -> Option<crate::oauth::bluesky::BlueskyApiClient> {
    eprintln!("[build_bluesky_client] account id={} provider={} token_len={} refresh_present={} dpop_present={}",
        account.id, account.provider, account.access_token.len(),
        account.refresh_token.is_some(), account.dpop_private_key.is_some());
    let pds_url = account.metadata["instance"].as_str()
        .unwrap_or("https://bsky.social");
    let mut client = if let Some(dpop_hex) = &account.dpop_private_key {
        if !dpop_hex.is_empty() {
            let dpop_seed = hex::decode(dpop_hex).ok()?;
            eprintln!("[build_bluesky_client] Using DPoP auth for {}", account.external_id);
            crate::oauth::bluesky::BlueskyApiClient::new(
                &account.access_token, &dpop_seed, pds_url
            ).ok()?
        } else {
            eprintln!("[build_bluesky_client] Using Bearer auth for {}", account.external_id);
            crate::oauth::bluesky::BlueskyApiClient::new_bearer(
                &account.access_token, pds_url
            )
        }
    } else {
        eprintln!("[build_bluesky_client] Using Bearer auth for {}", account.external_id);
        crate::oauth::bluesky::BlueskyApiClient::new_bearer(
            &account.access_token, pds_url
        )
    };

    // Resolve the per-user chat service endpoint from their DID document
    match crate::oauth::bluesky::resolve_chat_endpoint(&reqwest::Client::new(), &account.external_id).await {
        Ok(url) => {
            eprintln!("[build_bluesky_client] resolved chat endpoint for {}: {}", account.external_id, url);
            client.set_chat_url(&url);
        }
        Err(e) => {
            eprintln!("[build_bluesky_client] failed to resolve chat endpoint for {}: {}. Falling back to default.", account.external_id, e);
        }
    }

    Some(client)
}

fn get_sender_name(msgs: &Value, did: &str) -> String {
    msgs["relatedProfiles"].as_array()
        .and_then(|arr| arr.iter()
            .find(|p| p["did"].as_str() == Some(did))
            .and_then(|p| p["displayName"].as_str())
            .filter(|s| !s.is_empty())
        )
        .or_else(|| msgs["members"].as_array()
            .and_then(|arr| arr.iter()
                .find(|p| p["did"].as_str() == Some(did))
                .and_then(|p| p["displayName"].as_str())
                .filter(|s| !s.is_empty())
            )
        )
        .or_else(|| msgs["relatedProfiles"].as_array()
            .and_then(|arr| arr.iter()
                .find(|p| p["did"].as_str() == Some(did))
                .and_then(|p| p["handle"].as_str())
            )
        )
        .or_else(|| msgs["members"].as_array()
            .and_then(|arr| arr.iter()
                .find(|p| p["did"].as_str() == Some(did))
                .and_then(|p| p["handle"].as_str())
            )
        )
        .unwrap_or(did)
        .to_string()
}

fn get_sender_avatar(msgs: &Value, did: &str) -> Option<String> {
    msgs["relatedProfiles"].as_array()
        .and_then(|arr| arr.iter()
            .find(|p| p["did"].as_str() == Some(did))
            .and_then(|p| p["avatar"].as_str())
        )
        .or_else(|| msgs["members"].as_array()
            .and_then(|arr| arr.iter()
                .find(|p| p["did"].as_str() == Some(did))
                .and_then(|p| p["avatar"].as_str())
            )
        )
        .map(|s| s.to_string())
}
