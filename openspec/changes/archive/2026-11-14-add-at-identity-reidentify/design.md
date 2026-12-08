# Design

> **Retroactive document (2026-11-14)** — records the intended steady-state design of the
> already-shipped did:web→did:plc re-identify subsystem, as the review-#2 hardening batch
> defines it. See proposal.md top note.

## Context

See proposal.md — Why for motivation. Current state that shapes the approach (verified
2026-11-14 against `bytescape-server/src/pds/reidentify.rs`, `migrations/091_pds_did_reidentify.sql`,
`pds/did_doc.rs`, `main.rs`):

- The pre-realignment cohort is every active `pds_accounts` row with
  `did LIKE 'did:web:%'` — except the `_instance` host identity (the HOST identity and
  never migrates). New accounts already mint `did:plc` (realignment 5.4).
- The migration is irreversible in both directions: a public PLC mint (cannot be
  un-minted) and an old-root drop (the old MST becomes un-reconstructable once landed).
- The mint is an **irreversible public write**, so the ordering around it is the core
  correctness constraint: at most one mint per account ever, and a retry must resume
  with the same identity, never burn a second one.
- The MST is the record source of truth; `pds_indexed_records` is consumer-derived and
  can lag. Records re-point verbatim (rkey + value preserved; only the commit and its
  signature are new).
- The server and firehose consumer are live during a run (`main.rs`), so writes can land
  in the walk→cutover window.
- `serde_ipld_dagcbor`'s nested-map sorting is known-buggy (`pds/plc.rs` documents this —
  why that module round-trips through `IndexMap`), so record re-encoding must reproduce
  the stored CID exactly (nested shapes included).

## Goals / Non-Goals

**Goals:**
- Exactly one public mint per account — under concurrent runners, crash-retry, and lost
  PLC responses (stage-before-mint + staged-key resume + mint-verify).
- Never destroy a record: the old root/account are dropped only with a walk-completeness
  proof and a rev check; writes in the walk→cutover window are refused (visible error),
  never lost.
- The surviving AT identity is fully functional on the real Atmosphere: `did:plc`,
  resolvable handle, relay-crawled, records verbatim.
- Honest death for the superseded identity (tombstone), honest convergence for cached
  remotes (Update fan-out), no lingering secrets (staged key encrypted, cleared at done).

**Non-Goals:**
- Block garbage collection (retired commit-chain blocks keep the old-DID attribution as
  uncollected audit residue) and any change to the shared-CID ownership model (documented
  rule: CID-first-writer-wins, CID-keyed reads) — review #2 R2-8's collection half is
  tracked separately.
- The instance host identity (`_instance`) and any non-`did:web` rows.
- UI/protocol surface changes beyond the tombstone routes and the Update fan-out.

## Decisions

1. **Atomic leased claim, stage-before-mint.** The claim becomes a single
   `INSERT … ON CONFLICT DO NOTHING RETURNING …, xmin` — only the winner proceeds, and
   `xmin` doubles as the concurrent-runner lease (`rows_claimed == rows_affected` proves
   no second holder). The mint key is **derived before the PLC POST**
   (`plc::build_genesis_op` + `plc::derive_did`, deterministic RFC6979 signatures) and
   staged (new_did + sealed key) in its own committed transaction **before** the mint: a
   crash at ANY point resumes with the same staged key → same derived DID → idempotent
   re-POST, never a second public mint. Mint-verify on resume: GET the DID's audit log;
   a not-yet-published DID re-POSTs; HTTP 4xx without a published op aborts and releases
   the claim (`failed` state), never re-mints. Registry state machine:
   `pending | applying | done | failed`; `candidates()` excludes `failed`;
   `supersede_did_web` re-enlists stale `applying` rows whose `xmin` is older than the
   lease (crash leftovers), and per-account failure is terminal — no wedge.
   *Alternatives considered:* mint-then-stage (rejected — the crash window burns a
   second public DID, review #2 R2-2); `SELECT … FOR UPDATE` claim (rejected — held locks
   across the network call scale worse than the xmin lease and survive crashes as
   wedges).
2. **Staged key sealed with the `crate::secret` envelope and cleared at finalize;
   `new_did` retained as the audit record; migration 091 scrubs the pre-hardening
   cohort's staged keys.** `signing_key_private` stays `bytea` (no ALTER TYPE churn on
   the live install) holding the `crate::secret` envelope BYTES (`enc:v1:…` — same AEAD
   pattern as `ap/keys` + `linked_accounts`; the 091 migration comment is corrected
   accordingly). The done-transition clears ONLY `signing_key_private`; `new_did` is
   RETAINED at done as the audit record (with `user_id`/`username`/`state`/
   `finished_at`) — the key copy lives only until the migration finalizes (the promise
   091's comment already makes). 091 additionally carries an idempotent residue sweep
   (`UPDATE … SET signing_key_private = NULL WHERE state='done' AND … IS NOT NULL`) to
   scrub the pre-hardening cohort's staged keys (8 live `done` rows hold plaintext keys
   today — review #2 R2-5's live residue).
3. **Fallible walk with a completeness proof; rev-checked cutover; quiesced writes.**
   The walk is fallible (MST `get_entries`/`read_record` errors abort — the vendored
   `walk_records` unwraps and can panic on missing blocks). Completeness proof = walked
   leaf COUNT vs `MST.list(None)` (independent traversal) and vs the legacy
   `pds_indexed_records` count with the documented lag caveat; a mismatch aborts BEFORE
   any drop — the old root/account are only ever dropped with the proof. The cutover tx
   re-reads `pds_repo_roots.rev` `FOR UPDATE` and aborts if it moved past the walk (a
   write's rev would be destroyed). Writes during the walk→cutover window are REFUSED via
   a per-account in-memory quiesce lock (`pds/quiesce.rs`) checked at the three
   `*_record_internal` seams. *Trade-off (documented):* the runner is single,
   boot-gated, so an in-memory lock beats re-walk-reconcile or a minutes-long DB tx —
   refused writes surface as a retryable Conflict error, which is honest, versus silent
   loss.
4. **Update fan-out on the `alsoKnownAs` swap.** Inside the cutover tx,
   `ap::actor::fan_out_also_known_as_update(&mut tx, user_id, domain, &new_did)` delivers
   `Update(actor)` with the full re-rendered doc (`at://new_did`) to the delivery-history
   inbox set (the `ap/retire.rs` fan-out shape) so cached remotes converge on the new
   cross-link instead of resolving to a tombstoned DID. No-op for no-AP-actor /
   linked-Bluesky accounts.
4a. **Blocks: move only the surviving repo's, never steal a shared one.** The cutover
   re-attributes to the new DID only the blocks the surviving repo references; the
   retired commit chain and its MST nodes keep their old-DID attribution (uncollected
   audit residue — reads are CID-keyed, so attribution is bookkeeping), and a row whose
   CID attribution already belongs to another account (shared record CID — first writer
   wins) is left untouched. Verified by `old_commit_blocks_are_notreattributed`.
5. **Repo-less accounts keep a profile.** An account with no repo root gets a profile
   self-record write (same as `PdsAccount::mint`'s initial profile) before the init
   commit, so a migrated user never lands on a profile-less `did:plc` ("Profile not
   found" — review #2 R2-9).
6. **Old identity retired with an honest tombstone.** At cutover the old root row is
   dropped (getRepo/getLatestCommit answer RepoNotFound) and the old `pds_accounts` row
   goes with the swap; the well-known handlers (`pds/did_doc.rs`) then answer the honest
   404 tombstone for the retired `did:web` identity — never a document describing a
   different DID (the "imperfect resolution" class the AppView drops). Handle resolution
   (`/.well-known/atproto-did`) stays live and returns the account's new DID. After a
   successful `apply` run with `n > 0`, one host-level `requestCrawl` covers every
   re-pointed repo (same ping account-mint fires).

## Spec question: non-destructive migration

The identity spec's `Requirement: Migration path is non-destructive` (from
add-identity-realignment) requires migration to "NOT change, re-key, or lose the
account's existing AT identity". The re-identify does the opposite: it re-keys (fresh
keypair at the mint) and swaps the DID (`pds/reidentify.rs`, the mint + cutover).

**Resolution (adopted 2026-11-14): the re-key + swap is the design decision.**
Rationale: the migrated identities were `did:web` rows that NEVER worked on the real
Atmosphere (the AppView drops their events — bluesky-social/atproto#4379), so the
non-destructive guarantee protected identities with no live remote state to lose. The
surviving guarantees — the ones the requirement was really written for — are kept and
now pinned by `Requirement: Re-identify preserves the account's content` (identity spec):

1. **Record rkeys + values preserved verbatim** — only the commit and its signature are
   new.
2. **Exactly one public mint per account** — stage-before-mint; a retry resumes with the
   staged identity, never burns a second DID.
3. **The old identity is retired with an honest tombstone** — never a mismatched or
   silently rewritten document.
4. **An Update fan-out so cached remotes converge** on the new cross-link.

The requirement text is amended with a dated "Superseded 2026-11-14" note pointing at
this decision (see `specs/identity/spec.md`) — the original text is preserved as history,
not silently rewritten.

## Risks / Trade-offs

- **Irreversibility**: a run mints public DIDs and drops old roots. Mitigated by the
  fail-closed flag posture (`REIDENTIFY_DID_WEB` must literally be `apply`), the dry-run
  mode, `allow_usernames` as a verification hook, and the completeness/rev gates before
  any drop. Residual: blast radius — a leftover `apply` migrates the whole eligible
  cohort in one boot (review #2 R2-19).
- **Quiesce lock is in-memory**: with the boot-gated single runner this is sound, but a
  future concurrent-runner story would need a distributed lock. Documented trade-off
  (Decision 3).
- **Walk completeness is provable only against traversable state**: the proof compares
  the walk against `MST.list(None)` and the legacy index (with lag caveat). A
  corrupt-block state aborts (fallible walk) rather than migrating a partial repo —
  accepted; that account wedges visibly (`failed`/retryable) instead of silently losing
  records.
- **Nested-record re-encoding**: `serde_ipld_dagcbor` nested-map sorting is known-buggy,
  so the re-point computes every record's index CID with the SAME canonical encoder
  `format_init_commit` uses (`BlockMap::add`) rather than a re-encode, and
  `nested_subject_record_cid_preserved_across_repoint` pins index-CID = MST-leaf-CID
  for nested maps. If a divergence ever appears the account aborts, not migrates wrong.
- **Tombstone 404s are neutralized (review #2 R2-11 — fixed, not accepted)**: every 404
  out of the did:web doc routes carries one identical neutral body ("not found") across
  "retired", "deleted", and "never existed" — no migration-state oracle; no DID, handle
  mapping, or timestamp leaks. The `atproto-did` route's 200 with the live new DID for a
  migrated handle is protocol-mandated handle resolution (public-by-protocol), pinned as
  a control in `tombstone_404_body_is_identical_for_migrated_deleted_and_unknown`.
- **Follower-graph loss**: the old `did:web` identity's remote caches fade via the Update
  fan-out, but followers of the retired identity do not transfer (it had no live remote
  state anyway — see the spec question).
