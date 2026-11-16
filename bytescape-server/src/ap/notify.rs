//! Notification writers (Phase 5).
//!
//! One insert per social event, deduped by origin id (`dedupe_key`): a
//! redelivered federated activity never creates a second row. Each row carries
//! the acting actor and its network ('activitypub' | 'atproto' | 'local').

use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use crate::db::notifications::NotificationRow;

/// The acting actor's display identity for notification rendering.
#[derive(Debug, Clone)]
pub struct ActorRef {
    /// Stable id: remote AP actor uri, AT DID, or local username.
    pub id: String,
    /// Display handle (best-effort; falls back to the id).
    pub handle: String,
    pub network: &'static str,
}

impl ActorRef {
    pub fn activitypub(actor_uri: &str) -> Self {
        Self { id: actor_uri.to_string(), handle: actor_uri.to_string(), network: "activitypub" }
    }
    pub fn atproto(did: &str, handle: &str) -> Self {
        Self { id: did.to_string(), handle: handle.to_string(), network: "atproto" }
    }
    pub fn local(username: &str) -> Self {
        Self { id: username.to_string(), handle: username.to_string(), network: "local" }
    }
}

/// Notification type vocabulary (spec: like, repost, follow, reply, mention,
/// profile_comment + follow_request for the locked-account request flow).
pub const TYPE_LIKE: &str = "like";
pub const TYPE_REPOST: &str = "repost";
pub const TYPE_FOLLOW: &str = "follow";
pub const TYPE_FOLLOW_REQUEST: &str = "follow_request";
pub const TYPE_REPLY: &str = "reply";
pub const TYPE_MENTION: &str = "mention";
pub const TYPE_COMMENT: &str = "profile_comment";

/// Create a notification, deduped by `dedupe_key`. Returns the row, or None
/// when this event was already recorded.
#[allow(clippy::too_many_arguments)]
pub async fn notify<'e, E>(
    pool: E,
    user_id: Uuid,
    notification_type: &str,
    title: &str,
    body: Option<&str>,
    data: Option<Value>,
    dedupe_key: &str,
    actor: &ActorRef,
) -> Result<Option<NotificationRow>, sqlx::Error>
where
    E: sqlx::PgExecutor<'e>,
{
    let mut data = data.unwrap_or_else(|| Value::Object(Default::default()));
    if let Value::Object(map) = &mut data {
        map.insert("actor_handle".into(), Value::String(actor.handle.clone()));
        map.insert("network".into(), Value::String(actor.network.to_string()));
    }
    NotificationRow::create_deduped(
        pool,
        user_id,
        notification_type,
        title,
        body,
        Some(data),
        dedupe_key,
        Some(&actor.id),
        actor.network,
    )
    .await
}

/// The local user who owns an AP actor id (used by inbox writers to route
/// notifications to the right account).
pub async fn local_user_for_actor(
    pool: &PgPool,
    actor_id: &str,
) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM users WHERE ap_actor_id = $1 AND ap_enabled = true",
    )
    .bind(actor_id)
    .fetch_optional(pool)
    .await
}
