//! Background worker that resolves Bluesky handles for posts with NULL `author_handle`.
//!
//! Queries `appview_posts` for distinct `author_did` values missing a handle,
//! batch-resolves them via the public Bluesky `getProfiles` XRPC endpoint (25 at
//! a time), then backfills both `appview_did_handle` and `appview_posts`.

use sqlx::PgPool;

/// Spawn the handle-resolution background worker. Returns immediately.
pub fn start_handle_resolver(db: PgPool) {
    tokio::spawn(async move {
        tracing::info!("[HandleResolver] background worker started");
        loop {
            // 1. Fetch up to 5 distinct DIDs whose posts or events still lack
            // a handle. Events indexed from the firehose rarely have posts,
            // so without the calendar_events arm their authors never resolve
            // and the UI falls back to raw DIDs.
            //
            // Each arm is LIMIT-bounded before the UNION: the outer
            // DISTINCT-over-the-union forced Postgres to aggregate every
            // unresolved row first (2.8M rows, a 28s scan on the test DB —
            // repeated every 30s, starving feed reads). Per-arm LIMIT 5 lets
            // each arm stop at its partial index (idx_appview_posts_unresolved
            // / a short calendar_events scan); the outer DISTINCT only ever
            // sorts the ≤10 candidates. "Any 5 missing DIDs" is preserved.
            let dids: Vec<String> = sqlx::query_scalar(
                "SELECT DISTINCT author_did FROM ( \
                     (SELECT author_did FROM appview_posts \
                      WHERE author_handle IS NULL AND author_did IS NOT NULL \
                      LIMIT 5) \
                     UNION ALL \
                     (SELECT author_did FROM calendar_events \
                      WHERE author_handle IS NULL AND author_did IS NOT NULL \
                      LIMIT 5) \
                     UNION ALL \
                     (SELECT author_did FROM classified_listings \
                      WHERE author_handle IS NULL AND author_did IS NOT NULL \
                      LIMIT 5) \
                 ) missing \
                 LIMIT 5",
            )
            .fetch_all(&db)
            .await
            .unwrap_or_default();

            if dids.is_empty() {
                // Nothing left to resolve — check again in 30 s.
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
                continue;
            }

            tracing::debug!(
                "[HandleResolver] resolving {} DIDs: {:?}",
                dids.len(),
                &dids[..std::cmp::min(5, dids.len())]
            );

            // 2. Build the repeated `actors=` query string for getProfiles.
            let actors_query = dids
                .iter()
                .map(|d| format!("actors={}", d))
                .collect::<Vec<_>>()
                .join("&");
            let url = format!(
                "https://api.bsky.app/xrpc/app.bsky.actor.getProfiles?{}",
                actors_query
            );

            // 3. Call the API (tolerant of failures).
            match reqwest::Client::new()
                .get(&url)
                .timeout(std::time::Duration::from_secs(10))
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    match resp.json::<serde_json::Value>().await {
                        Ok(json) => {
                            if let Some(profiles) =
                                json.get("profiles").and_then(|p| p.as_array())
                            {
                                let mut resolved = 0u32;
                                for profile in profiles {
                                    let handle = profile
                                        .get("handle")
                                        .and_then(|h| h.as_str());
                                    let did = profile
                                        .get("did")
                                        .and_then(|d| d.as_str());
                                    let avatar = profile
                                        .get("avatar")
                                        .and_then(|v| v.as_str());
                                    let display_name = profile
                                        .get("displayName")
                                        .and_then(|v| v.as_str());
                                    let (Some(handle), Some(did)) = (handle, did) else {
                                        continue;
                                    };
                                    // The AppView reports `handle.invalid` for
                                    // accounts whose handle it cannot resolve
                                    // (e.g. did:web users). That is a failure
                                    // marker, not a handle — persisting it
                                    // poisons by-handle lookups for real.
                                    if handle == "handle.invalid" {
                                        continue;
                                    }

                                    // Cache in did_handle table.
                                    let _ = sqlx::query(
                                        "INSERT INTO appview_did_handle (did, handle) \
                                         VALUES ($1, $2) \
                                         ON CONFLICT (did) DO UPDATE SET handle = EXCLUDED.handle",
                                    )
                                    .bind(did)
                                    .bind(handle)
                                    .execute(&db)
                                    .await;

                                    // Chunked + no-op-guarded; see `backfill_posts_handle`.
                                    let backfill_started = std::time::Instant::now();
                                    if let Err(e) =
                                        backfill_posts_handle(&db, did, handle, avatar, display_name)
                                            .await
                                    {
                                        tracing::warn!(
                                            "[HandleResolver] appview_posts backfill failed for {} after {:?}: {}",
                                            did,
                                            backfill_started.elapsed(),
                                            e
                                        );
                                    }

                                    // calendar_events / classified_listings are small: one
                                    // bounded statement each in a tx with SET LOCAL 5s, as before.
                                    let mut tx = match db.begin().await {
                                        Ok(t) => t,
                                        Err(_) => continue,
                                    };
                                    let _ = sqlx::query("SET LOCAL statement_timeout = '5s'")
                                        .execute(&mut *tx)
                                        .await;
                                    let _ = sqlx::query(
                                        "UPDATE calendar_events \
                                         SET author_handle = COALESCE(author_handle, $1) \
                                         WHERE author_did = $2",
                                    )
                                    .bind(handle)
                                    .bind(did)
                                    .execute(&mut *tx)
                                    .await;
                                    let _ = sqlx::query(
                                        "UPDATE classified_listings \
                                         SET author_handle = COALESCE(author_handle, $1) \
                                         WHERE author_did = $2",
                                    )
                                    .bind(handle)
                                    .bind(did)
                                    .execute(&mut *tx)
                                    .await;
                                    let _ = tx.commit().await;

                                    resolved += 1;
                                }
                                tracing::info!(
                                    "[HandleResolver] resolved {}/{} profiles in this batch",
                                    resolved,
                                    dids.len()
                                );
                            } else {
                                tracing::warn!(
                                    "[HandleResolver] response missing `profiles` array"
                                );
                            }
                        }
                        Err(e) => {
                            tracing::warn!("[HandleResolver] failed to parse JSON: {}", e);
                        }
                    }
                }
                Ok(resp) => {
                    tracing::warn!(
                        "[HandleResolver] getProfiles returned HTTP {}",
                        resp.status()
                    );
                }
                Err(e) => {
                    tracing::warn!("[HandleResolver] request failed: {}", e);
                }
            }

            // 4. Throttle: 30 s between batches. This worker rewrites
            // appview_posts rows (one heavy UPDATE per DID); running it tight
            // saturates the table's IO/row-locks and starves every profile/feed
            // read (the "Loading posts forever" hang). Background handle
            // backfill is not latency-sensitive — yield the table generously.
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        }
    });
}

/// Rows per backfill UPDATE. A single author can have thousands of posts;
/// chunking keeps each statement well under the 5s statement_timeout so
/// finished batches commit instead of the whole backfill rolling back on
/// one slow statement.
const BACKFILL_CHUNK_ROWS: i64 = 200;

/// Wall-clock budget for one DID's backfill per resolver pass. Whatever is
/// not finished is picked up on a later pass: only NULL/mismatched rows are
/// selected, and they stay selected until they are filled.
const BACKFILL_TIME_BUDGET: std::time::Duration = std::time::Duration::from_secs(15);

/// Backfill `appview_posts` profile columns for one DID in
/// `BACKFILL_CHUNK_ROWS` batches, committing each batch separately.
/// Returns the total rows rewritten.
///
/// The WHERE guard mirrors the COALESCE SET semantics: a row is selected
/// only when a value would actually change (NULL handle filled, non-NULL
/// incoming, or avatar/display name differing from the stored one) —
/// re-running over an already-correct backfill touches 0 rows instead of
/// rewriting every row.
async fn backfill_posts_handle(
    db: &PgPool,
    did: &str,
    handle: &str,
    avatar: Option<&str>,
    display_name: Option<&str>,
) -> Result<u64, sqlx::Error> {
    let started = std::time::Instant::now();
    let mut total = 0u64;
    loop {
        if started.elapsed() >= BACKFILL_TIME_BUDGET {
            break;
        }
        let mut tx = db.begin().await?; // SET LOCAL only takes effect inside a transaction; a timeout rolls back just this batch, and committed earlier batches persist.
        let _ = sqlx::query("SET LOCAL statement_timeout = '5s'")
            .execute(&mut *tx)
            .await?;
        let affected = sqlx::query(&format!(
            "UPDATE appview_posts \
             SET author_handle = COALESCE(author_handle, $1), \
                 author_avatar = COALESCE($2, author_avatar), \
                 author_display_name = COALESCE($3, author_display_name) \
             WHERE ctid IN ( \
               SELECT ctid FROM appview_posts \
               WHERE author_did = $4 \
                 AND (($1 IS NOT NULL AND author_handle IS NULL) \
                   OR ($2 IS NOT NULL AND author_avatar IS DISTINCT FROM $2) \
                   OR ($3 IS NOT NULL AND author_display_name IS DISTINCT FROM $3)) \
               LIMIT {BACKFILL_CHUNK_ROWS})"
        ))
        .bind(handle)
        .bind(avatar)
        .bind(display_name)
        .bind(did)
        .execute(&mut *tx)
        .await?
        .rows_affected();
        tx.commit().await?;
        total += affected;
        if affected == 0 {
            break;
        }
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DB-gated skip pattern: without DATABASE_URL these tests no-op rather
    /// than fail (matches feed/sources.rs tests).
    async fn connect_pool() -> Option<sqlx::PgPool> {
        if std::env::var("DATABASE_URL").is_err() {
            let _ = dotenvy::dotenv();
        }
        let url = std::env::var("DATABASE_URL").ok()?;
        Some(sqlx::PgPool::connect(&url).await.expect("db connect"))
    }

    /// Insert a profile-column row for `did`. Required (no defaults) here:
    /// uri, cid, author_did, text (044); profile columns nullable (063).
    async fn insert_post(pool: &sqlx::PgPool, did: &str, uri: &str, handle: Option<&str>) {
        sqlx::query(
            "INSERT INTO appview_posts (uri, cid, author_did, author_handle, text)
             VALUES ($1, $2, $3, $4, 'x')",
        )
        .bind(uri)
        .bind(format!("bafy{}", &uri[uri.len() - 8..]))
        .bind(did)
        .bind(handle)
        .execute(pool)
        .await
        .expect("insert fixture");
    }

    async fn profile_row(
        pool: &sqlx::PgPool,
        uri: &str,
    ) -> (Option<String>, Option<String>, Option<String>) {
        sqlx::query_as(
            "SELECT author_handle, author_avatar, author_display_name
             FROM appview_posts WHERE uri = $1",
        )
        .bind(uri)
        .fetch_one(pool)
        .await
        .expect("fetch fixture")
    }

    async fn cleanup(pool: &sqlx::PgPool, did: &str) {
        sqlx::query("DELETE FROM appview_posts WHERE author_did = $1")
            .bind(did)
            .execute(pool)
            .await
            .expect("cleanup fixtures");
    }

    /// (a) Rows already matching the target profile are skipped (0 rows).
    #[tokio::test]
    async fn guard_skips_already_correct_rows() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let did = format!("did:plc:bfguard{u}");
        let uri_ok = format!("at://{did}/app.bsky.feed.post/ok{u}");
        let uri_null = format!("at://{did}/app.bsky.feed.post/n{u}");
        insert_post(&pool, &did, &uri_ok, Some("handle.test")).await;
        sqlx::query(
            "UPDATE appview_posts SET author_avatar = $2, author_display_name = $3 WHERE uri = $1",
        )
        .bind(&uri_ok)
        .bind("av.example")
        .bind("Display")
        .execute(&pool)
        .await
        .expect("set profile cols");
        insert_post(&pool, &did, &uri_null, None).await;

        let n = backfill_posts_handle(&pool, &did, "handle.test", None, None)
            .await
            .expect("backfill");
        // uri_ok: handle set, avatar/display pass NULL incoming -> guard false.
        // uri_null: handle NULL but $1 IS NOT NULL -> guard true -> filled.
        assert_eq!(n, 1, "only the NULL-handle row is selected");
        assert_eq!(profile_row(&pool, &uri_ok).await.0.as_deref(), Some("handle.test"));
        assert_eq!(profile_row(&pool, &uri_null).await.0.as_deref(), Some("handle.test"));
        // Second run over now-correct rows: full no-op.
        let n2 = backfill_posts_handle(&pool, &did, "handle.test", None, None)
            .await
            .expect("backfill rerun");
        assert_eq!(n2, 0, "idempotent re-run touches 0 rows");
        cleanup(&pool, &did).await;
    }

    /// (b) Guard fills NULL columns and replaces differing avatar/display
    /// (both directions), keeping a stored handle intact (COALESCE).
    #[tokio::test]
    async fn guard_fills_null_and_replaces_differing_profile() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let did = format!("did:plc:bfdir{u}");
        // row1: all NULL -> all filled.
        let uri1 = format!("at://{did}/app.bsky.feed.post/r1{u}");
        insert_post(&pool, &did, &uri1, None).await;
        // row2: handle set, avatar NULL, display set-to-old -> avatar filled,
        // display replaced, handle preserved.
        let uri2 = format!("at://{did}/app.bsky.feed.post/r2{u}");
        insert_post(&pool, &did, &uri2, Some("keep.me")).await;
        sqlx::query("UPDATE appview_posts SET author_display_name = 'Old' WHERE uri = $1")
            .bind(&uri2)
            .execute(&pool)
            .await
            .expect("set display old");

        let n = backfill_posts_handle(&pool, &did, "keep.me", Some("av.new"), Some("New"))
            .await
            .expect("backfill");
        assert_eq!(n, 2, "both rows need at least one column change");

        let (_, av1, dn1) = profile_row(&pool, &uri1).await;
        assert_eq!(av1.as_deref(), Some("av.new"));
        assert_eq!(dn1.as_deref(), Some("New"));
        let (h2, av2, dn2) = profile_row(&pool, &uri2).await;
        assert_eq!(h2.as_deref(), Some("keep.me"), "COALESCE keeps stored handle");
        assert_eq!(av2.as_deref(), Some("av.new"), "differing avatar replaced");
        assert_eq!(dn2.as_deref(), Some("New"), "differing display replaced");

        // Direction 2: rows stored, incoming avatar/display NULL -> 0 rows.
        let n2 = backfill_posts_handle(&pool, &did, "keep.me", None, None)
            .await
            .expect("backfill rerun");
        assert_eq!(n2, 0, "NULL incoming never rewrites stored values");
        cleanup(&pool, &did).await;
    }

    /// (c) A large DID completes across multiple batches and reports the
    /// full row count (> BACKFILL_CHUNK_ROWS implies >= 2 statements).
    #[tokio::test]
    async fn large_did_completes_across_multiple_batches() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let did = format!("did:plc:bfchunk{u}");
        let total_rows = (BACKFILL_CHUNK_ROWS as u64) * 2 + 50; // 450
        for i in 0..total_rows {
            let uri = format!("at://{did}/app.bsky.feed.post/p{i}{u}");
            insert_post(&pool, &did, &uri, None).await;
        }
        let n = backfill_posts_handle(&pool, &did, "chunked.test", None, None)
            .await
            .expect("backfill");
        assert_eq!(n, total_rows, "every row filled in >= 3 batches");
        let unfilled: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM appview_posts
             WHERE author_did = $1 AND author_handle IS NULL",
        )
        .bind(&did)
        .fetch_one(&pool)
        .await
        .expect("count unfilled");
        assert_eq!(unfilled, 0, "no NULL handles remain");
        cleanup(&pool, &did).await;
    }

    /// (d) A mid-loop failure leaves earlier committed batches persisted and
    /// the failing batch rolled back; the helper propagates the error.
    #[tokio::test]
    async fn midloop_failure_keeps_earlier_batches() {
        let Some(pool) = connect_pool().await else { return };
        let u = crate::ap::testutil::unique();
        let suffix = crate::ap::testutil::unique();
        let did = format!("did:plc:bffail{u}");
        let table = format!("resolver_failflag_{suffix}");
        let func = format!("resolver_fail_{suffix}");
        let trigger = format!("resolver_fail_{suffix}");

        // Injection: BEFORE UPDATE trigger that raises once the shared
        // counter reaches BACKFILL_CHUNK_ROWS (i.e. during batch 2's first
        // row). Real (non-temp) table so every pool connection sees the
        // counter; TG_ARGV[0] restricts firing to this test's DID so
        // parallel tests touching appview_posts are unaffected.
        let ddl = [
            format!("CREATE TABLE {table} (n INT NOT NULL DEFAULT 0)"),
            format!("INSERT INTO {table} (n) VALUES (0)"),
            format!(
                "CREATE OR REPLACE FUNCTION {func}() RETURNS trigger AS $$
             BEGIN
               IF NEW.author_did <> TG_ARGV[0] THEN RETURN NEW; END IF;
               IF (SELECT n FROM {table}) >= {BACKFILL_CHUNK_ROWS} THEN
                 RAISE EXCEPTION 'injected resolver failure';
               END IF;
               UPDATE {table} SET n = n + 1;
               RETURN NEW;
             END $$ LANGUAGE plpgsql"
            ),
            format!(
                "CREATE TRIGGER {trigger}
             BEFORE UPDATE OF author_handle ON appview_posts
             FOR EACH ROW EXECUTE FUNCTION {func}('{did}')"
            ),
        ];
        for stmt in ddl {
            sqlx::query(&stmt)
                .execute(&pool)
                .await
                .expect("create failure injection");
        }

        let total_rows = (BACKFILL_CHUNK_ROWS as u64) * 2 + 50; // 450
        for i in 0..total_rows {
            let uri = format!("at://{did}/app.bsky.feed.post/f{i}{u}");
            insert_post(&pool, &did, &uri, None).await;
        }

        let result = backfill_posts_handle(&pool, &did, "fail.test", None, None).await;
        assert!(result.is_err(), "injected failure must propagate");

        let filled: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM appview_posts
             WHERE author_did = $1 AND author_handle IS NOT NULL",
        )
        .bind(&did)
        .fetch_one(&pool)
        .await
        .expect("count filled");
        let remaining: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM appview_posts
             WHERE author_did = $1 AND author_handle IS NULL",
        )
        .bind(&did)
        .fetch_one(&pool)
        .await
        .expect("count remaining");
        assert_eq!(
            filled, BACKFILL_CHUNK_ROWS,
            "batch 1 (one full chunk) persisted before the failure"
        );
        assert_eq!(
            remaining,
            (total_rows as i64) - BACKFILL_CHUNK_ROWS,
            "batch 2 rolled back with the error"
        );

        // Cleanup: fixtures, then injection objects.
        cleanup(&pool, &did).await;
        for stmt in [
            format!("DROP TRIGGER IF EXISTS {trigger} ON appview_posts"),
            format!("DROP FUNCTION IF EXISTS {func}()"),
            format!("DROP TABLE IF EXISTS {table}"),
        ] {
            sqlx::query(&stmt)
                .execute(&pool)
                .await
                .expect("drop injection objects");
        }
    }
}
