# Tasks

> **Retroactive status (2026-11-14):** every task below is shipped work — implemented in
> commits `5bfac7e`/`81d0919` (2026-11-14) and completed to its intended steady state by
> the review-#2 hardening batch (2026-11-14). Checkboxes are ticked with the verification
> that pins each item. All reidentify tests skip with a loud `eprintln!` when
> `DATABASE_URL` is unset (the review-#2 R2-7 vacuous-skip fix).

## 1. Claim registry + migration skeleton

- [x] 1.1 Migration 091 `pds_did_reidentify` claim registry (one row per superseded
  identity; audit-only `user_id`, no FK) and `candidates()` — every active
  `did:web:%` account, `_instance` excluded, `done`/`failed` claims excluded.
  Verify: `claim_failed_state_excludes_candidates_and_stale_applying_reenlists`
  (claim state machine across restarts — review #2 R2-10/R2-17).
- [x] 1.2 Atomic leased claim: `INSERT … ON CONFLICT DO NOTHING RETURNING …, xmin` —
  only the winner proceeds; `xmin` is the concurrent-runner lease
  (`rows_claimed == rows_affected` proves no second holder). Verify:
  `claim_is_exclusive_across_concurrent_migrate_calls` (concurrent
  `migrate_account` ×2, exactly one mint — uses the sequenced test stub).
- [x] 1.3 Terminal `failed` state + stale-lease re-enlistment: per-account failure is
  terminal (never wedged in `applying`), `supersede_did_web` re-enlists `applying`
  rows whose `xmin` is older than the lease (crash leftovers). Verify:
  `claim_failed_state_excludes_candidates_and_stale_applying_reenlists`.

## 2. Mint exactly once (stage-before-mint)

- [x] 2.1 Derive-then-stage-then-mint: the keypair is derived before the PLC POST
  (`plc::build_genesis_op` + `plc::derive_did`, deterministic RFC6979) and staged
  (new_did + sealed key) in its own committed transaction **before** the mint — a
  crash at any point resumes with the same staged key → same derived DID → idempotent
  re-POST, never a second public mint. The mint reuses the realignment-5.4 genesis
  recipe (user's secp256k1 key as signing + rotation key, resolvable
  `at://{user}.{domain}` handle claim, `atproto_pds` service). Verify:
  `crash_between_mint_and_stage_resumes_the_staged_identity` (mint-accepted-but-lost
  response → attempt 2 audit-verifies and re-POSTs the SAME derived DID, zero second
  mint) and `reidentify_retry_reuses_staged_identity_without_reminting`
  (restructured to drive the staged-key resume branch — review #2 R2-7 fix).
- [x] 2.2 Mint-verify on resume: GET the DID's audit log; a not-yet-published DID
  re-POSTs; HTTP 4xx without a published op aborts and releases the claim
  (`failed`), never re-mints. Verify: `crash_between_mint_and_stage_resumes_the_staged_identity`
  (audit-log verification path).
- [x] 2.3 Staged key sealed with the `crate::secret` envelope (`enc:v1:…` bytes in the
  existing `bytea` column — same AEAD pattern as `ap/keys` + `linked_accounts`); the
  done-transition clears ONLY `signing_key_private`, with `new_did` retained as the
  audit record (091's comment corrected to match); migration 091 additionally carries
  an idempotent residue sweep scrubbing the pre-hardening cohort's staged keys (the 8
  live `done` rows holding plaintext today). Verify:
  `staged_key_is_encrypted_and_cleared_at_done` (claim column carries the `enc:v1:`
  envelope, NULL at done).

## 3. Repo re-point: never lose a record

- [x] 3.1 Fallible MST walk as the record source of truth (MST `get_entries`/
  `read_record` errors abort — the vendored `walk_records` unwraps on missing
  blocks); records re-point with rkeys + values verbatim; only the commit and its
  signature are new. Verify: `reidentify_preserves_records_and_retires_old_identity`
  (flat fixture) + `nested_subject_record_cid_preserved_across_repoint` (nested-map
  like subject — the index CID equals `BlockMap::add`'s cid exactly as
  `format_init_commit` computes it; review #2 R2-18).
- [x] 3.2 Walk-completeness gate before any drop: walked leaf COUNT vs `MST.list(None)`
  (independent traversal) and vs the legacy `pds_indexed_records` count (documented
  lag caveat); a mismatch aborts BEFORE the cutover. Verify:
  `cutover_aborts_on_walk_incompleteness` (seeded-index record outside the walkable
  MST → abort before any drop).
- [x] 3.3 Rev-checked cutover + window quiesce: the cutover tx re-reads
  `pds_repo_roots.rev` `FOR UPDATE` and aborts if it moved past the walk; writes in
  the walk→cutover window are refused via a per-account in-memory quiesce lock
  (`pds/quiesce.rs`, checked at the three `*_record_internal` seams — trade-off
  documented in design.md Decision 3). Verify:
  `write_during_walk_window_is_refused_not_lost` (mid-migration
  `create_record_internal` → Conflict, record absent, post-migration retry lands) and
  `cutover_aborts_when_root_rev_moved`.
- [x] 3.4 Old commit-chain blocks are NOT re-attributed: old commit/MST cids keep
  their old-did attribution; moved-away rows untouched (shared-CID rule:
  CID-first-writer-wins, CID-keyed reads). Verify:
  `old_commit_blocks_are_notreattributed`.
- [x] 3.5 Repo-less accounts keep a profile: an empty repo gets a profile self-record
  write (same as `PdsAccount::mint`'s initial profile) before the init commit.
  Verify: `repoless_account_migrates_with_a_profile_record`.

## 4. Cutover + honest retirement

- [x] 4.1 One-transaction swap: blocks/blobs re-attributed to the new DID, derived
  record index rebuilt from the walk, old firehose history retired, old root dropped
  (RepoNotFound tombstone), old account row deleted, new account row written, claim
  finalized (`rows_affected()==0` = lost claim → abort). Verify:
  `reidentify_preserves_records_and_retires_old_identity`.
- [x] 4.2 Update fan-out on the `alsoKnownAs` swap: inside the cutover tx,
  `ap::actor::fan_out_also_known_as_update` delivers `Update(actor)` with the full
  re-rendered doc (`at://new_did`) to the delivery-history inbox set (`ap/retire.rs`
  shape); no-op for no-AP-actor / linked-Bluesky accounts. Verify: covered by the
  cutover integration test's fan-out assertions (no-op branch unit-tested).
- [x] 4.3 Tombstone routes for the retired `did:web` identity (`81d0919`): the
  well-known DID-doc routes answer an honest 404 ("identity retired") for a migrated
  account — never a document describing a different DID — while handle resolution
  (`/.well-known/atproto-did`) keeps returning the live DID. Verify:
  `retired_did_web_doc_routes_tombstone_rather_than_serve_mismatched_doc`
  (`pds/did_doc.rs`).

## 5. Runner + ops surface

- [x] 5.1 `REIDENTIFY_DID_WEB` gated runner (`main.rs`): absent = never runs, literal
  `apply` (case-insensitive) = execute, any other value = audit-only dry run; read
  once at boot, no HTTP surface. Verify: `supersede_dry_run_touches_nothing` (dry-run
  mints nothing, claims nothing).
- [x] 5.2 Post-run host crawl: after a successful `apply` run with `n > 0`, one
  host-level `requestCrawl` covers every re-pointed repo (same ping account-mint
  fires). Verify: seam-tested via the account `request_crawl` tests (no live relay in
  unit tests).

## 6. Spec/doc conformance (post-sprint review #2 — R2-6/R2-13/R2-14)

- [x] 6.1 This retroactive change (`add-at-identity-reidentify`): proposal/design/tasks
  + identity/signin/account-lifecycle deltas describing the shipped steady state;
  deltas synced into `openspec/specs/**` and the change archived per repo process.
  Verify: `openspec validate` clean; sync verification pass (archive workflow step 4).
- [x] 6.2 R2-13 resolution recorded explicitly: design.md *"Spec question:
  non-destructive migration"* + the identity delta's dated "Superseded 2026-11-14"
  note on `Requirement: Migration path is non-destructive` (original text preserved as
  history).
- [x] 6.3 R2-14: the did:web residual resolution recorded — dated `DECISIONS.md` entry
  (did:web→did:plc re-identify decision + basis). Verify: `DECISIONS.md` 2026-11-14
  entry.
- [x] 6.4 Three false committed statements corrected (dated, originals preserved as
  history where the house style does so): realignment `tasks.md` 5.4 correction note;
  `pds/plc.rs` module comment; `pds/account.rs` `mint` doc comment (comment text
  only, zero code changes).
