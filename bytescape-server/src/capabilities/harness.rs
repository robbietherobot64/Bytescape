//! Phase D shared test harness: [`RecordingSender`] capture + the outbound
//! delivery helper shared by the AP-outbound and smoke suites.
//!
//! Mirrors the exemplar `capabilities_react.tests.rs` pattern: DB-backed,
//! `Option`-returning, early-return-when-absent so every suite renders
//! visibly NOT-RUN (never silently passing) when `DATABASE_URL` is absent.

use futures::future::BoxFuture;
use serde_json::Value;
use sqlx::PgPool;

use crate::ap::delivery::{DeliverySender, OutboundPost, SendOutcome};

/// A [`DeliverySender`] that records every [`OutboundPost`] instead of
/// delivering it — the outbound seam for `process_due` tests. (The delivery
/// module's own `FakeSender` is private to its `#[cfg(test)] mod tests`.)
pub(crate) struct RecordingSender {
    posts: std::sync::Mutex<Vec<OutboundPost>>,
}

impl RecordingSender {
    pub(crate) fn new() -> Self {
        Self {
            posts: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Drain every post recorded so far (assertions own the values; no
    /// `Clone` bound on [`OutboundPost`]).
    pub(crate) fn take(&self) -> Vec<OutboundPost> {
        std::mem::take(&mut *self.posts.lock().expect("recording lock"))
    }
}

impl DeliverySender for RecordingSender {
    fn send(&self, post: OutboundPost) -> BoxFuture<'static, Result<SendOutcome, String>> {
        self.posts
            .lock()
            .expect("recording lock")
            .push(post);
        Box::pin(async { Ok(SendOutcome::Delivered) })
    }
}

/// Phase D suite harness (exemplar `Option` pattern): the DB pool when the
/// suite can run, `None` — after a visible `NOT-RUN:` line — when it cannot.
/// Callers early-return, mirroring the exemplar's
/// `let Some((pool, state)) = harness() else { return; };`.
///
/// Returns the pool alone: the outbound suites drive `ap::delivery` and the
/// PDS/OAuth seams directly and never need `AppState`.
pub(crate) async fn harness() -> Option<PgPool> {
    crate::ap::testutil::enable_ap_flags();
    let pool = crate::ap::testutil::connect_pool().await;
    if pool.is_none() {
        println!("NOT-RUN: DATABASE_URL unavailable — capability suite skipped");
    }
    pool
}

/// Seed one outbound `Create` activity + queue row and drain it through
/// `process_due` under a fresh [`RecordingSender`].
///
/// The global `due_rows_lock` is taken BEFORE seeding and held through the
/// drain, so no sibling suite's `process_due` pass can claim the row between
/// seed and assert (and our drain sees exactly the one seeded row). Returns
/// every post the worker signed for this pass (in FIFO `seq` order).
pub(crate) async fn deliver_one(
    pool: &PgPool,
    jwt_secret: &str,
    suffix: &str,
    inbox: &str,
    actor_id: &str,
    payload: Value,
) -> Vec<OutboundPost> {
    let _lease = crate::ap::testutil::due_rows_lock().lock().await;

    let activity_id = format!("{actor_id}/activities/x/{suffix}");
    sqlx::query(
        "INSERT INTO ap_activities (id, actor_id, activity_type, object_id, direction, payload) \
         VALUES ($1, $2, 'Create', NULL, 'out', $3)",
    )
    .bind(&activity_id)
    .bind(actor_id)
    .bind(&payload)
    .execute(pool)
    .await
    .expect("insert activity");
    let (_row_id,): (uuid::Uuid,) = sqlx::query_as(
        "INSERT INTO ap_delivery_queue (activity_id, inbox_url) VALUES ($1, $2) RETURNING id",
    )
    .bind(&activity_id)
    .bind(inbox)
    .fetch_one(pool)
    .await
    .expect("insert queue row");

    let sender = RecordingSender::new();
    // `process_due` claims ALL due rows globally — route-level suites (vote,
    // follow) enqueue due rows WITHOUT holding `due_rows_lock`, so the pass
    // count and sender capture can legitimately include foreign rows under a
    // full parallel run. Assert nothing global here: the caller audits the
    // seeded activity itself (queue status + exactly one post).
    let _ = crate::ap::delivery::process_due(pool, jwt_secret, &sender)
        .await
        .expect("process_due");
    // Return only the posts for the seeded activity; foreign captures are
    // dropped so callers keep their `posts.len() == 1` contract.
    sender
        .take()
        .into_iter()
        .filter(|post| {
            serde_json::from_slice::<serde_json::Value>(&post.body)
                .is_ok_and(|b| b["id"] == activity_id.as_str())
        })
        .collect()
}

/// Remove rows seeded by [`deliver_one`] (mirrors the delivery suite's
/// suffix cleanup `%/x/{suffix}` so suites never leak queue/activity rows).
pub(crate) async fn cleanup(pool: &PgPool, suffix: &str) {
    let _ = sqlx::query("DELETE FROM ap_delivery_queue WHERE activity_id LIKE $1")
        .bind(format!("%/x/{suffix}"))
        .execute(pool)
        .await;
    let _ = sqlx::query("DELETE FROM ap_activities WHERE activity_id LIKE $1 OR id LIKE $1")
        .bind(format!("%/x/{suffix}"))
        .execute(pool)
        .await;
}
