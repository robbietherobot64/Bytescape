# Sprint 34 — Platform & Events Backend

**Target:** `backend-executor` | **Directory:** `bytescape-server/`

## Background

The ActivityPub delivery queue exists but has no background worker — activities are enqueued but never delivered. Mobilizon events show NULL descriptions because the batch GraphQL description fetch may be malformed (query syntax or UUID format mismatch). Mastodon event sources are listed in `event_sources.rs` but never fetched because the discover handler's switch statement falls through to `_ => {}`. Gancio already works via outbox polling.

## Required Changes

### 1. Add ActivityPub delivery background worker

**File:** `src/main.rs` (add task spawn), new file `src/activitypub/delivery.rs` (worker logic)

The `delivery_queue` table and `DeliveryRow` CRUD are fully built (`src/db/delivery.rs:1-104`). Activities get enqueued but nothing processes them.

**New file `src/activitypub/delivery.rs`:**
```rust
//! Background worker that delivers queued ActivityPub activities to remote inboxes.
//! Polls the delivery_queue table every 30 seconds, sends HTTP POST with
//! HTTP Signatures + Ed25519, retries with exponential backoff.

use crate::db;
use crate::AppState;
use crate::activitypub::signatures;

pub async fn start_delivery_worker(state: AppState) {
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

                let http = reqwest::Client::new();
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
                        let error = format!("{}", e);
                        let backoff = std::cmp::min(60 * (2_i64.pow(item.retries as u32)), 3600);
                        let _ = db::delivery::DeliveryRow::retry(&state.db, item.id, &error, backoff).await;
                        tracing::warn!("delivery_worker: {} failed: {}", item.inbox_url, e);
                    }
                }
            }
        }
    });
}
```

**Add to `src/main.rs` (after line 53, alongside the chat background sync):**
```rust
activitypub::delivery::start_delivery_worker(state.clone());
```

**Add to `src/activitypub/mod.rs`:**
```rust
pub mod delivery;
```

**Check `src/activitypub/signatures.rs`** for the `signed_post` function signature — the worker depends on it. If it doesn't exist, add a simple HTTP Signatures signing function that:
1. Creates a Digest header (SHA-256 of body)
2. Signs the `(request-target) host date digest` string with the actor's Ed25519 private key
3. Adds `Signature: keyId="...",algorithm="hs2019",headers="...",signature="..."` header

If `signed_post` already exists, just verify its signature matches what the worker needs: `(reqwest::Client, &str inbox_url, &str body, &ActorRow) -> Result<reqwest::Response, Box<dyn Error>>`.

### 2. Fix Mobilizon NULL descriptions

**File:** `src/api/events.rs:840-879`

The batch GraphQL query fetches descriptions by UUID. The issue may be:
- **GraphQL syntax:** The query `query { e0: event(uuid: "...") { description } }` wraps UUID in quotes but doesn't escape — if UUIDs contain special chars this breaks
- **UUID extraction:** `evt.ap_object_id.rsplit('/').next()` gets the last path segment, but Mobilizon AP IDs are like `https://mobilizon.fr/events/<uuid>` — this should work

**Fix:** Add tracing to the batch query to see if it's returning data or errors:
```rust
// Replace lines 848-879 with:
let batch_query = serde_json::json!({
    "query": format!("query {{ {} }}", aliases),
});
tracing::debug!("mobilizon batch query: {}", batch_query["query"]);

let url = format!("https://{}/api", instance);
match http.post(&url)
    .header("Content-Type", "application/json")
    .json(&batch_query)
    .send()
    .await
{
    Ok(resp) => {
        let status = resp.status();
        if !status.is_success() {
            tracing::warn!("fetch_mobilizon: batch query HTTP {}", status);
            return Ok(events);
        }
        match resp.json::<serde_json::Value>().await {
            Ok(json) => {
                if let Some(errors) = json.get("errors") {
                    tracing::warn!("fetch_mobilizon: GraphQL errors in batch: {:?}", errors);
                }
                if let Some(data) = json.get("data").and_then(|d| d.as_object()) {
                    let mut filled = 0;
                    for (i, uuid) in &uuid_map {
                        let key = format!("e{}", i);
                        if let Some(desc) = data.get(&key).and_then(|d| d.get("description")).and_then(|v| v.as_str()) {
                            events[*i].content = Some(desc.to_string());
                            filled += 1;
                        }
                    }
                    tracing::info!("fetch_mobilizon: filled {}/{} descriptions", filled, uuid_map.len());
                }
            }
            Err(e) => {
                tracing::warn!("fetch_mobilizon: batch description parse failed: {}", e);
            }
        }
    }
    Err(e) => {
        tracing::warn!("fetch_mobilizon: batch description fetch failed: {}", e);
    }
}
```

### 3. Add Mastodon event fetching

**File:** `src/api/events.rs:415` (modify discover_events switch), new function `fetch_mastodon_events`

Currently `"mastodon"` falls through to `_ => {}`. Mastodon doesn't have a dedicated events API, but events are posted as toots. We can search Mastodon instances for posts with event-like metadata.

**Add new function `fetch_mastodon_events`:**
```rust
async fn fetch_mastodon_events(
    http: &reqwest::Client,
    instance: &str,
    source: &str,
) -> Result<Vec<ApEventItem>, String> {
    // Search Mastodon public timeline for posts with #event or Event type activity
    // Mastodon doesn't have a native event object type, so we use hashtag search
    let url = format!("https://{}/api/v1/timelines/tag/event?limit=40", instance);
    let resp = http
        .get(&url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("Mastodon {} fetch failed: {}", instance, e))?;

    if !resp.status().is_success() {
        return Err(format!("Mastodon {} returned {}", instance, resp.status()));
    }

    let posts: Vec<serde_json::Value> = resp.json().await
        .map_err(|e| format!("Mastodon {} JSON parse failed: {}", instance, e))?;

    let mut events = Vec::new();
    for post in &posts {
        let id = post["id"].as_str().unwrap_or("");
        let uri = post["uri"].as_str().unwrap_or(id);
        let content = post["content"].as_str().unwrap_or("").to_string();
        let account = &post["account"];
        let username = account["acct"].as_str().unwrap_or("unknown");
        let created = post["created_at"].as_str().unwrap_or("");
        
        let start_time = chrono::DateTime::parse_from_rfc3339(created)
            .ok()
            .map(|dt| dt.with_timezone(&chrono::Utc))
            .unwrap_or_else(chrono::Utc::now);

        let tags: Vec<String> = post["tags"].as_array()
            .map(|arr| arr.iter().filter_map(|t| t["name"].as_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();

        events.push(ApEventItem {
            ap_object_id: uri.to_string(),
            attributed_to: format!("https://{}/@{}", instance, username),
            name: format!("Post by @{}", username),
            content: Some(content),
            start_time,
            end_time: None,
            location: None,
            source_url: Some(post["url"].as_str().unwrap_or(uri).to_string()),
            picture_url: post["media_attachments"].as_array()
                .and_then(|arr| arr.first())
                .and_then(|m| m["url"].as_str())
                .map(|s| s.to_string()),
            source: source.to_string(),
        });
    }

    Ok(events)
}
```

**Modify discover_events switch (after line 414):**
```rust
"mastodon" => {
    let result = fetch_mastodon_events(&http, &source.instance, &source.platform).await;
    match result {
        Ok(events) => {
            let count = events.len();
            for ev in events { insert_event(&state.db, &ev, user_id).await; }
            if count > 0 { tracing::info!("discover: fetched {} events from {} (mastodon)", count, source.instance); }
        }
        Err(e) => { tracing::warn!("discover: failed to fetch from {}: {}", source.instance, e); }
    }
}
```

**Also add more diverse event sources to `src/api/event_sources.rs`:**
```rust
// After the existing sources, add:
// Additional Gancio instances
EventSource {
    platform: "gancio".into(),
    instance: "gancio.radar.squat.net".into(),
    actor_url: Some("https://gancio.radar.squat.net/federation/u/gancio".into()),
},
// Additional Mastodon instances focused on events
EventSource {
    platform: "mastodon".into(),
    instance: "mastodon.social".into(),
    actor_url: None,
},
EventSource {
    platform: "mastodon".into(),
    instance: "fosstodon.org".into(),
    actor_url: None,
},
```

## Files to Modify

| File | Change |
|------|--------|
| `src/activitypub/delivery.rs` | **(NEW)** Background delivery worker with HTTP Signatures |
| `src/activitypub/mod.rs` | Add `pub mod delivery;` |
| `src/main.rs:53` | Add `activitypub::delivery::start_delivery_worker(state.clone());` |
| `src/api/events.rs:840-879` | Fix Mobilizon batch description fetch with tracing + error handling |
| `src/api/events.rs:415` | Add `"mastodon"` arm to discover_events switch |
| `src/api/events.rs` (new function) | Add `fetch_mastodon_events` that searches Mastodon hashtag timeline |
| `src/api/event_sources.rs` | Add more Gancio + Mastodon event sources |

## Verification

```bash
cd bytescape-server
cargo clippy -- -D warnings
cargo test
```

### Manual verification:
1. Start server → check logs for "delivery_worker" messages every 30 seconds
2. Visit Events → click Discover → verify Mobilizon events show descriptions
3. Visit Events → click Discover → verify Mastodon #event posts appear
4. Create a local post → check delivery_queue table → verify worker picks it up

## Boundaries

- Do NOT touch frontend code
- Do NOT modify existing event display or RSVP/comments
- Do NOT touch chat or feed systems
- Do NOT implement full HTTP Signatures algorithm if a simpler approach works (reuse existing signature code in `src/activitypub/signatures.rs`)

## Post-Sprint Handoff

Update kanban cards BS-71 (AP delivery worker), BS-67 (Mobilizon NULL descriptions), BS-61 (Gancio+Mastodon sources) to Done.
