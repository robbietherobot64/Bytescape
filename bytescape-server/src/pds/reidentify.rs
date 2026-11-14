//! did:web -> did:plc re-identity for pre-realignment minted AT identities.
//!
//! A `did:web` identity is invisible to the real Atmosphere: the AppView
//! silently drops events whose DID resolution is imperfect
//! (bluesky-social/atproto#4379 — confirmed live on did:web:coves.social:
//! relay-synced but "Profile not found"), so a Mastodon-login user's like of a
//! Bluesky post saves on Bytescape and never shows on real Bluesky. Both
//! production bridges ship per-user `did:plc` (`_ref/sprints/
//! atproto-research-2026-11-14.md` §f, archived change group 5). New accounts
//! already mint `did:plc`; this module migrates the EXISTING `did:web` cohort.
//!
//! Per account ([`migrate_account`]):
//!   1. CLAIM — `pds_did_reidentify` row. The mint is an irreversible PUBLIC
//!      write, so the moment it succeeds the new DID + signing key are staged
//!      on the claim row and a retry resumes with them (no second mint).
//!   2. MINT — per-user `did:plc` via [`crate::pds::plc`] (group-5 recipe:
//!      user's own secp256k1 key = signing key = rotation key, resolvable
//!      `at://{user}.{domain}` handle claim, `atproto_pds` service).
///   3. RE-POINT — the repo is re-created under the new DID as one init commit
///      over the same records (walked from the old MST — the MST is the source
///      of truth, `pds_indexed_records` is consumer-derived and can lag), then
///      one transaction swaps every DID-keyed row to the new identity. Record
///      rkeys and values are preserved verbatim; only the commit (and its
///      signature) is new.
///   4. RETIRE — the old `did:web` stops serving repo-side: its
///      `pds_repo_roots` row is dropped (the same AT-side tombstone
///      `purge_native_repo` uses, so getRepo/getLatestCommit answer
///      RepoNotFound) and its `pds_accounts` row goes with the swap (the
///      well-known handlers then answer the honest-404 tombstone already used
///      for deleted accounts).
///
/// The m→bsky path after migration: like written to the did:plc repo → relay
/// crawl (requestCrawl, as at mint) → AppView indexing → getLikes.
///
/// Runner: [`supersede_did_web`], gated by `REIDENTIFY_DID_WEB` from
/// `main.rs` (absent = never runs, `apply` = execute, anything else = audit-only
/// dry run) — the same posture as `RETIRE_MASTODON_MINTED_ACTORS`.

use anyhow::{anyhow, Result};
use secp256k1::{Keypair, Secp256k1};
use sqlx::PgPool;
use std::sync::Arc;
use tokio::sync::RwLock;

use rsky_repo::repo::Repo;
use rsky_repo::types::{RecordCreateOrUpdateOp, WriteOpAction};

use crate::pds::account::encode_public_key_multibase;
use crate::pds::plc;
use crate::pds::storage::SqlxPostgresStorage;

/// One pre-realignment account awaiting re-identity.
struct Candidate {
    old_did: String,
    handle: String,
    user_id: uuid::Uuid,
}

/// Every active user account still on a minted `did:web` identity (the
/// `_instance` host row is the HOST identity and never migrates).
async fn candidates(db: &PgPool) -> Result<Vec<Candidate>, String> {
    let rows: Vec<(String, String, uuid::Uuid)> = sqlx::query_as(
        "SELECT a.did, a.handle, a.user_id \
         FROM pds_accounts a \
         WHERE a.did LIKE 'did:web:%' \
           AND a.handle <> '_instance' \
           AND a.user_id IS NOT NULL \
           AND a.status = 'active' \
           AND NOT EXISTS ( \
             SELECT 1 FROM pds_did_reidentify r \
             WHERE r.old_did = a.did AND r.state = 'done') \
         ORDER BY a.handle",
    )
    .fetch_all(db)
    .await
    .map_err(|e| format!("candidate query: {e}"))?;
    Ok(rows
        .into_iter()
        .map(|(old_did, handle, user_id)| Candidate {
            old_did,
            handle,
            user_id,
        })
        .collect())
}

/// One-shot migration runner: mint a per-user `did:plc` for every pre-realignment
/// `did:web` account and re-point its repo. Gated + audit-logged per account.
/// `allow_usernames` limits a run to specific handles (verification hook);
/// `None` = every eligible account. Returns how many accounts were migrated.
pub async fn supersede_did_web(
    db: &PgPool,
    plc_base: &str,
    domain: &str,
    apply: bool,
    allow_usernames: Option<Vec<String>>,
) -> Result<u32, String> {
    let mut migrated = 0u32;
    for c in candidates(db).await? {
        if let Some(allow) = &allow_usernames {
            if !allow.contains(&c.handle) {
                continue;
            }
        }
        if !apply {
            tracing::info!(
                "[reidentify][dry-run] would mint did:plc for {handle} (was {old})",
                handle = c.handle,
                old = c.old_did
            );
            continue;
        }
        match migrate_account(db, plc_base, domain, &c.old_did, &c.handle, c.user_id).await {
            Ok(new_did) => {
                tracing::info!(
                    "[reidentify] {handle}: {old} -> {new_did}",
                    handle = c.handle,
                    old = c.old_did
                );
                migrated += 1;
            }
            Err(e) => {
                tracing::warn!("[reidentify] {} failed: {e} — continuing", c.handle);
            }
        }
    }
    Ok(migrated)
}

/// Migrate one account's AT identity from its minted `did:web` to a per-user
/// `did:plc`. Idempotent: a completed account returns its new DID without
/// touching anything; a half-completed one resumes from the claim row's
/// staged key (never a second public mint). Returns the new DID.
pub async fn migrate_account(
    db: &PgPool,
    plc_base: &str,
    domain: &str,
    old_did: &str,
    handle: &str,
    user_id: uuid::Uuid,
) -> Result<String> {
    // 1) CLAIM (resume-safe): the staged key proves a mint already happened.
    let claim: Option<(Option<String>, Option<Vec<u8>>, String)> = sqlx::query_as(
        "INSERT INTO pds_did_reidentify (old_did, user_id, username, state, started_at) \
         VALUES ($1, $2, $3, 'applying', NOW()) \
         ON CONFLICT (old_did) DO UPDATE SET \
           state = CASE WHEN pds_did_reidentify.state = 'done' THEN 'done' ELSE 'applying' END, \
           started_at = COALESCE(pds_did_reidentify.started_at, NOW()) \
         RETURNING new_did, signing_key_private, state",
    )
    .bind(old_did)
    .bind(user_id)
    .bind(handle)
    .fetch_optional(db)
    .await
    .map_err(|e| anyhow!("claim upsert: {e}"))?;
    let Some((staged_did, staged_key, state)) = claim else {
        return Err(anyhow!("claim upsert returned no row for {old_did}"));
    };
    if state == "done" {
        return staged_did.ok_or_else(|| anyhow!("completed claim without new_did for {old_did}"));
    }

    // 2) MINT (or resume with the staged key — the genesis op is deterministic
    //    (RFC6979 signatures), so the same key + handle + endpoint always
    //    derives the same DID and the directory's create route is idempotent).
    let (keypair, new_did) = match (staged_did, staged_key) {
        (Some(did), Some(key)) => {
            let secp = Secp256k1::new();
            let secret = secp256k1::SecretKey::from_slice(&key)
                .map_err(|e| anyhow!("staged key decode: {e}"))?;
            (Keypair::from_secret_key(&secp, &secret), did)
        }
        _ => {
            let secp = Secp256k1::new();
            let keypair = Keypair::new(&secp, &mut secp256k1::rand::rngs::OsRng);
            // The genesis handle claim must be the RESOLVABLE one —
            // `{user}.{domain}` (same rule as `PdsAccount::mint`).
            let at_handle = if handle.ends_with(&format!(".{domain}")) {
                handle.to_string()
            } else {
                format!("{handle}.{domain}")
            };
            let pds_endpoint = format!("https://{domain}");
            let did = plc::create_did(
                &reqwest::Client::new(),
                plc_base,
                &keypair,
                &at_handle,
                &pds_endpoint,
            )
            .await
            .map_err(|e| anyhow!("did:plc mint failed: {e}"))?;
            // Stage immediately: the mint is public and irreversible — a retry
            // must reuse THIS identity, never burn a second one.
            sqlx::query(
                "UPDATE pds_did_reidentify SET new_did = $2, signing_key_private = $3 \
                 WHERE old_did = $1",
            )
            .bind(old_did)
            .bind(&did)
            .bind(&keypair.secret_key().secret_bytes().to_vec())
            .execute(db)
            .await
            .map_err(|e| anyhow!("claim stage: {e}"))?;
            (keypair, did)
        }
    };

    // 3) RE-POINT: rebuild the repo under the new DID as one init commit over
    //    the same records (walked from the old MST — source of truth). Records
    //    keep their rkeys and values verbatim; only the commit is new. An
    //    account that never wrote records has no repo root — nothing to walk.
    let has_root: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM pds_repo_roots WHERE did = $1)",
    )
    .bind(old_did)
    .fetch_one(db)
    .await
    .map_err(|e| anyhow!("old repo root check: {e}"))?;
    let mut index_rows: Vec<(String, String, String, serde_json::Value)> = Vec::new();
    let mut writes: Vec<RecordCreateOrUpdateOp> = Vec::new();
    if has_root {
        let mut old_repo = Repo::load(
            Arc::new(RwLock::new(SqlxPostgresStorage::new(
                db.clone(),
                old_did.to_string(),
            ))),
            None,
        )
        .await
        .map_err(|e| anyhow!("old repo load: {e}"))?;

        for rec in old_repo.walk_records(None).await {
            // Value + CID exactly as the stored block: canonical DAG-CBOR of
            // the record map (the same encoding `BlockMap::add` stores and the
            // firehose consumer decodes). The MST leaf CID is the record's
            // CID — no recomputation needed.
            let block_bytes = serde_ipld_dagcbor::to_vec(&rec.record)
                .map_err(|e| anyhow!("record re-encode {}/{}: {e}", rec.collection, rec.rkey))?;
            let value_json: serde_json::Value = serde_ipld_dagcbor::from_slice(&block_bytes)
                .map_err(|e| anyhow!("record decode {}/{}: {e}", rec.collection, rec.rkey))?;
            index_rows.push((
                rec.collection.clone(),
                rec.rkey.clone(),
                rec.cid.to_string(),
                value_json,
            ));
            writes.push(RecordCreateOrUpdateOp {
                action: WriteOpAction::Create,
                collection: rec.collection,
                rkey: rec.rkey,
                record: rec.record,
            });
        }
    }

    let storage = Arc::new(RwLock::new(SqlxPostgresStorage::new(
        db.clone(),
        new_did.clone(),
    )));
    let commit = Repo::format_init_commit(storage.clone(), new_did.clone(), &keypair, Some(writes))
        .await
        .map_err(|e| anyhow!("re-point format_init_commit: {e}"))?;
    let new_rev = commit.rev.clone();
    Repo::create_from_commit(storage, commit)
        .await
        .map_err(|e| anyhow!("re-point apply: {e}"))?;

    // Cutover: one transaction swaps every DID-keyed row to the new identity
    // and tombstones the old repo (root drop = RepoNotFound on getRepo /
    // getLatestCommit, the same AT-side tombstone `purge_native_repo` uses).
    let mut tx = db.begin().await.map_err(|e| anyhow!("cutover begin: {e}"))?;
    sqlx::query("UPDATE pds_ipld_blocks SET did = $2 WHERE did = $1")
        .bind(old_did)
        .bind(&new_did)
        .execute(&mut *tx)
        .await
        .map_err(|e| anyhow!("cutover blocks: {e}"))?;
    sqlx::query("UPDATE pds_blobs SET did = $2 WHERE did = $1")
        .bind(old_did)
        .bind(&new_did)
        .execute(&mut *tx)
        .await
        .map_err(|e| anyhow!("cutover blobs: {e}"))?;
    // The derived record index is rebuilt from the MST walk (self-healing for
    // consumer lag; value_json is the block's own decoded content).
    sqlx::query("DELETE FROM pds_indexed_records WHERE did = ANY(ARRAY[$1, $2])")
        .bind(old_did)
        .bind(&new_did)
        .execute(&mut *tx)
        .await
        .map_err(|e| anyhow!("cutover index reset: {e}"))?;
    for (collection, rkey, cid, value_json) in &index_rows {
        sqlx::query(
            "INSERT INTO pds_indexed_records (did, collection, rkey, cid, value_json, rev) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&new_did)
        .bind(collection)
        .bind(rkey)
        .bind(cid)
        .bind(sqlx::types::Json(value_json))
        .bind(&new_rev)
        .execute(&mut *tx)
        .await
        .map_err(|e| anyhow!("cutover index insert {collection}/{rkey}: {e}"))?;
    }
    // Old commit chain stops serving: no subscriber should learn the retired
    // identity's history, and the consumer must not re-materialize its rows.
    sqlx::query("DELETE FROM pds_firehose_seq WHERE did = $1")
        .bind(old_did)
        .execute(&mut *tx)
        .await
        .map_err(|e| anyhow!("cutover firehose retire: {e}"))?;
    sqlx::query("DELETE FROM pds_repo_roots WHERE did = $1")
        .bind(old_did)
        .execute(&mut *tx)
        .await
        .map_err(|e| anyhow!("cutover root tombstone: {e}"))?;
    // (Two statements, not one: sqlx `query` is a prepared statement and
    // cannot carry multiple statements in a batch.)
    sqlx::query("DELETE FROM pds_accounts WHERE did = $1")
        .bind(old_did)
        .execute(&mut *tx)
        .await
        .map_err(|e| anyhow!("cutover old account retire: {e}"))?;
    sqlx::query(
        "INSERT INTO pds_accounts (did, handle, signing_key_private, signing_key_public, status, user_id) \
         VALUES ($1, $2, $3, $4, 'active', $5)",
    )
    .bind(&new_did)
    .bind(handle)
    .bind(&keypair.secret_key().secret_bytes().to_vec())
    .bind(encode_public_key_multibase(&keypair))
    .bind(user_id)
    .execute(&mut *tx)
    .await
    .map_err(|e| anyhow!("cutover account swap: {e}"))?;
    let done = sqlx::query(
        "UPDATE pds_did_reidentify SET state = 'done', finished_at = NOW() \
         WHERE old_did = $1 AND state <> 'done'",
    )
    .bind(old_did)
    .execute(&mut *tx)
    .await
    .map_err(|e| anyhow!("claim complete: {e}"))?;
    if done.rows_affected() == 0 {
        return Err(anyhow!("cutover lost the claim for {old_did} — concurrent run?"));
    }
    tx.commit().await.map_err(|e| anyhow!("cutover commit: {e}"))?;
    Ok(new_did)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pds::test_support::stub_http;
    use rsky_repo::storage::Ipld;
    use rsky_repo::storage::types::RepoStorage;
    use rsky_repo::types::Lex;

    fn like_record(text: &str) -> rsky_repo::types::RepoRecord {
        let mut rec = std::collections::BTreeMap::new();
        rec.insert(
            "$type".to_string(),
            Lex::Ipld(Ipld::String("app.bsky.feed.like".to_string())),
        );
        rec.insert(
            "subject".to_string(),
            Lex::Ipld(Ipld::String(format!("at://did:plc:poster/app.bsky.feed.post/{text}"))),
        );
        rec
    }

    /// Seeds a pre-realignment `did:web` account with one like record in its
    /// repo. Returns `(user_id, old_did, handle, record_rkey, record_cid)`.
    async fn seed_did_web_account(pool: &PgPool, suffix: &str) -> (uuid::Uuid, String, String, String, String) {
        let username = format!("mig_{suffix}");
        let user = crate::db::users::UserRow::create_active(pool, &username, "", "x", "x")
            .await
            .expect("create fixture user");
        let old_did = format!("did:web:{username}.test.bytescape.social");
        let signing_key_private = [0x22u8; 32];
        sqlx::query(
            "INSERT INTO pds_accounts (did, handle, signing_key_private, signing_key_public, status, user_id) \
             VALUES ($1, $2, $3, 'test-pub', 'active', $4)",
        )
        .bind(&old_did)
        .bind(&username)
        .bind(&signing_key_private[..])
        .bind(user.id)
        .execute(pool)
        .await
        .expect("seed did:web pds account");

        // Build the old repo with one record — the walk source of truth.
        let secp = Secp256k1::new();
        let secret = secp256k1::SecretKey::from_slice(&signing_key_private).expect("secret");
        let old_keypair = Keypair::from_secret_key(&secp, &secret);
        let rkey = format!("like{suffix}");
        let storage: Arc<RwLock<dyn RepoStorage>> = Arc::new(RwLock::new(SqlxPostgresStorage::new(
            pool.clone(),
            old_did.clone(),
        )));
        let record = like_record(suffix);
        let cid = rsky_repo::block_map::BlockMap::new()
            .add(record.clone())
            .expect("record cid")
            .to_string();
        Repo::create(
            storage,
            old_did.clone(),
            &old_keypair,
            Some(vec![RecordCreateOrUpdateOp {
                action: WriteOpAction::Create,
                collection: "app.bsky.feed.like".to_string(),
                rkey: rkey.clone(),
                record,
            }]),
        )
        .await
        .expect("seed old repo");
        (user.id, old_did, username, rkey, cid)
    }

    /// Full migration: repo re-pointed under a fresh `did:plc`, all records
    /// preserved verbatim, old identity fully retired.
    #[tokio::test]
    async fn reidentify_preserves_records_and_retires_old_identity() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        let suffix = crate::ap::testutil::unique();
        let (user_id, old_did, handle, rkey, old_cid) = seed_did_web_account(&pool, &suffix).await;

        // PLC directory stub: one accepted genesis mint.
        let (plc_base, captured, thread) = stub_http("HTTP/1.1 200 OK", "{}", 1);

        let new_did = migrate_account(
            &pool,
            &plc_base,
            "test.bytescape.social",
            &old_did,
            &handle,
            user_id,
        )
        .await
        .expect("migrate_account");
        thread.join().expect("plc stub thread");

        assert!(
            new_did.starts_with("did:plc:"),
            "mint must produce a per-user did:plc, got {new_did}"
        );
        assert!(
            captured.lock().contains(&new_did),
            "PLC directory must receive the genesis op under the derived DID"
        );

        // Account swap: one active row, on the new DID, handle unchanged.
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT did, handle FROM pds_accounts WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_all(&pool)
        .await
        .expect("account rows");
        assert_eq!(rows.len(), 1, "old account row must be retired: {rows:?}");
        assert_eq!(rows[0].0, new_did);
        assert_eq!(rows[0].1, handle);

        // Claim registry audit-logged and finalized.
        let (staged_did, state): (String, String) = sqlx::query_as(
            "SELECT new_did, state FROM pds_did_reidentify WHERE old_did = $1",
        )
        .bind(&old_did)
        .fetch_one(&pool)
        .await
        .expect("claim row");
        assert_eq!(staged_did, new_did);
        assert_eq!(state, "done");

        // Repo re-pointed: root lives under the new DID, old root tombstoned.
        let roots: Vec<String> = sqlx::query_scalar("SELECT did FROM pds_repo_roots WHERE did = ANY(ARRAY[$1, $2])")
            .bind(&old_did)
            .bind(&new_did)
            .fetch_all(&pool)
            .await
            .expect("repo roots");
        assert_eq!(roots, vec![new_did.clone()], "old root must be tombstoned");

        // Records preserved verbatim: same rkey + CID under the new DID.
        let recs: Vec<(String, String, serde_json::Value)> = sqlx::query_as(
            "SELECT rkey, cid, value_json FROM pds_indexed_records WHERE did = $1",
        )
        .bind(&new_did)
        .fetch_all(&pool)
        .await
        .expect("indexed records");
        assert_eq!(recs.len(), 1, "record must survive the re-point: {recs:?}");
        assert_eq!(recs[0].0, rkey);
        assert_eq!(recs[0].1, old_cid, "record CID is content-addressed and must not change");
        assert_eq!(
            recs[0].2["subject"], 
            serde_json::json!(format!("at://did:plc:poster/app.bsky.feed.post/{suffix}")),
            "record value must round-trip verbatim"
        );

        // Old commit chain retired with the identity.
        let seqs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pds_firehose_seq WHERE did = $1")
            .bind(&old_did)
            .fetch_one(&pool)
            .await
            .expect("firehose seq count");
        assert_eq!(seqs, 0, "old identity's firehose history must be retired");
    }

    /// The mint is a public irreversible write: a retry must reuse the staged
    /// identity and must NOT hit the PLC directory a second time.
    #[tokio::test]
    async fn reidentify_retry_reuses_staged_identity_without_reminting() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        let suffix = crate::ap::testutil::unique();
        let (user_id, old_did, handle, _rkey, _cid) = seed_did_web_account(&pool, &suffix).await;

        // Exactly ONE accepted mint for both calls.
        let (plc_base, captured, thread) = stub_http("HTTP/1.1 200 OK", "{}", 1);

        let first = migrate_account(&pool, &plc_base, "test.bytescape.social", &old_did, &handle, user_id)
            .await
            .expect("first migrate");
        // Second call is the post-"done" resume path: returns the same DID
        // without touching the directory (a second mint would hang on the
        // exhausted stub and fail).
        let second = migrate_account(&pool, &plc_base, "test.bytescape.social", &old_did, &handle, user_id)
            .await
            .expect("resume migrate");
        thread.join().expect("plc stub thread");

        assert_eq!(first, second, "retry must return the same DID");
        assert_eq!(
            captured.lock().matches("POST ").count(),
            1,
            "exactly one public mint may ever happen per account"
        );
    }

    /// Dry-run: audit log only, nothing migrates, nothing claims.
    #[tokio::test]
    async fn supersede_dry_run_touches_nothing() {
        let Some(pool) = crate::ap::testutil::connect_pool().await else { return };
        let suffix = crate::ap::testutil::unique();
        let (_user_id, old_did, _handle, _rkey, _cid) = seed_did_web_account(&pool, &suffix).await;

        let migrated = supersede_did_web(
            &pool,
            "http://127.0.0.1:9", // unreachable — dry-run must never mint
            "test.bytescape.social",
            false,
            None,
        )
        .await
        .expect("dry-run");
        assert_eq!(migrated, 0, "dry-run must not migrate");

        let still_web: String = sqlx::query_scalar("SELECT did FROM pds_accounts WHERE did = $1")
            .bind(&old_did)
            .fetch_one(&pool)
            .await
            .expect("old account untouched");
        assert_eq!(still_web, old_did);
        let claims: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM pds_did_reidentify WHERE old_did = $1",
        )
        .bind(&old_did)
        .fetch_one(&pool)
        .await
        .expect("claim count");
        assert_eq!(claims, 0, "dry-run must not write claim rows");
    }
}
