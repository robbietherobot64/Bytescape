//! Supervised background workers.
//!
//! `tokio::spawn` gives a task with no owner: a panic silently removes it for
//! the lifetime of the process. These workers are restarted in place, so a
//! poisoned row, a bad CBOR frame, or an assertion cannot permanently disable
//! federation or indexing.

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::time::Duration;
use futures::FutureExt;

const RESTART_DELAY: Duration = Duration::from_secs(2);

/// Spawn `run` and restart it after it returns or panics. `run` is a factory
/// so each attempt receives fresh clones of its captured handles.
pub fn spawn_supervised<F, Fut>(name: &'static str, mut run: F)
where
    F: FnMut() -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    tokio::spawn(async move {
        loop {
            match AssertUnwindSafe(run()).catch_unwind().await {
                Ok(()) => tracing::warn!("[worker] {name} returned; restarting"),
                Err(_) => tracing::error!("[worker] {name} panicked; restarting"),
            }
            tokio::time::sleep(RESTART_DELAY).await;
        }
    });
}
