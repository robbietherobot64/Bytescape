//! Background worker that delivers queued ActivityPub activities to remote inboxes.
//! Polls the delivery_queue table every 30 seconds, sends HTTP POST with
//! HTTP Signatures + Ed25519, retries with exponential backoff.

use crate::db;
use crate::AppState;
use crate::activitypub::signatures;

pub fn start_delivery_worker(state: AppState) {
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;

            let pending = match db::delivery::DeliveryRow::pending(&state.db).await {
                Ok(p) => p,
                Err(e) => {
                    tracing::warn!("delivery_worker: query failed: {}", e);
                    continue;
                }
            };

            for item in pending {
                if item.retries >= item.max_retries {
                    let _ = db::delivery::DeliveryRow::mark_failed(
                        &state.db, item.id, "Max retries exceeded"
                    ).await;
                    continue;
                }

                // Mark as delivering
                let _ = db::delivery::DeliveryRow::mark_delivering(&state.db, item.id).await;

                // Find the user's actor for signing
                let actor = match db::actors::ActorRow::find_by_user_id(&state.db, item.user_id).await {
                    Ok(Some(a)) => a,
                    _ => {
                        let _ = db::delivery::DeliveryRow::mark_failed(
                            &state.db, item.id, &format!("Actor not found for user {}", item.user_id)
                        ).await;
                        continue;
                    }
                };

                let http = reqwest::Client::builder()
                    .http1_only()
                    .build()
                    .unwrap_or_default();
                let body = item.activity.to_string();
                let result = signatures::signed_post(&http, &item.inbox_url, &body, &actor).await;

                match result {
                    Ok(resp) if resp.status().is_success() => {
                        let _ = db::delivery::DeliveryRow::mark_completed(&state.db, item.id).await;
                        tracing::debug!("delivery_worker: delivered to {}", item.inbox_url);
                    }
                    Ok(resp) => {
                        let status = resp.status().as_u16();
                        let error = format!("HTTP {}", status);
                        let backoff = std::cmp::min(60 * (2_i64.pow(item.retries as u32)), 3600);
                        let _ = db::delivery::DeliveryRow::retry(&state.db, item.id, &error, backoff).await;
                        tracing::warn!("delivery_worker: {} returned {} (retry {})", item.inbox_url, status, item.retries + 1);
                    }
                    Err(e) => {
                        let error_str = format!("{}", e);
                        let backoff = std::cmp::min(60 * (2_i64.pow(item.retries as u32)), 3600);
                        let _ = db::delivery::DeliveryRow::retry(&state.db, item.id, &error_str, backoff).await;
                        tracing::warn!("delivery_worker: {} failed: {}", item.inbox_url, error_str);
                    }
                }
            }
        }
    });
}
