# Proposal — add-at-identity-reidentify

> **This change documents already-shipped work (retroactive).** The subsystem was
> implemented in commits `5bfac7e` (did:web→did:plc re-identify: `pds/reidentify.rs`,
> `migrations/091_pds_did_reidentify.sql`, `pds/did_doc.rs` retirement gate, `main.rs`
> `REIDENTIFY_DID_WEB` runner) and `81d0919` (did:web retirement tombstone routes) on
> 2026-11-14, plus the review-#2 hardening batch landing 2026-11-14. These artifacts
> record the subsystem's **intended steady-state design as the hardening batch defines
> it**; they were written after the fact to close post-sprint review #2 finding R2-6
> (SC2-1: "a 580-line subsystem shipped with zero OpenSpec artifacts").

## Why

New accounts have minted `did:plc` since the realignment's group-5 resolution, but the
pre-realignment cohort still lives on minted `did:web` AT identities that never worked on
the real Atmosphere — the AppView silently drops their events
(bluesky-social/atproto#4379), so a Mastodon-login user's like of a Bluesky post saves on
Bytescape and never shows on real Bluesky. The archived realignment
(`openspec/changes/archive/2026-11-14-add-identity-realignment/proposal.md`, OQ1) recorded
"the remote fate of pre-existing did:web repos" as an open residual; this change resolves
it by retroactive migration (decision recorded in `DECISIONS.md`, 2026-11-14).

## What Changes

- **Re-identify the pre-realignment `did:web` cohort onto per-user `did:plc`** — a
  one-shot gated runner (`REIDENTIFY_DID_WEB`: absent = never runs, literal `apply` =
  execute, any other value = audit-only dry run), same posture as
  `RETIRE_MASTODON_MINTED_ACTORS`. Per account: claim registry row (migration 091) →
  mint a per-user `did:plc` (the user's own secp256k1 key as signing + rotation key,
  resolvable `at://{user}.{domain}` handle claim, `atproto_pds` service) → re-point the
  repo under the new DID as one init commit over the same records (walked from the old
  MST) → one transaction swaps every DID-keyed row → retire the old identity. Records
  keep their rkeys and values verbatim; only the commit (and its signature) is new.
- **The migration re-keys and swaps the DID by design** — the identity spec's
  non-destructive-migration clause is superseded in part for this cohort, explicitly and
  with rationale: see design.md *"Spec question: non-destructive migration"* and the
  dated note on `Requirement: Migration path is non-destructive` in the identity delta.
- **Retire the old identity honestly** — the superseded `did:web` identity stops serving
  as a live identity: its DID-document routes answer an honest 404 ("identity retired"),
  never a document describing a different DID; its repo endpoints answer RepoNotFound;
  handle resolution (`/.well-known/atproto-did`) keeps returning the account's live DID.
- **Converge cached remotes** — the AP `alsoKnownAs` cross-link swaps target at cutover,
  and an Update is fanned out to the account's known inboxes so remote caches converge.
- **Hardening steady state (review-#2 batch, landing 2026-11-14)** — atomic leased claim
  with stage-before-mint (no double public mint under concurrent runners or crash-retry),
  encrypted staged key cleared at done, rev-checked cutover (no live-write loss in the
  walk→cutover window), Update fan-out on the `alsoKnownAs` swap, a walk-completeness
  gate before the old-root drop, old-commit blocks left on the retired identity's
  attribution (never stolen or collected), and a profile seed so a repo-less account
  never migrates to a profile-less `did:plc`.

## Owner decisions vs implementation detail

- **DECIDED (evidence-backed, 2026-11-14)**: the pre-realignment `did:web` cohort is
  migrated, not preserved — those identities had no live remote state to lose (the
  AppView never indexed them), so the re-key + DID swap is adopted over the
  non-destructive-migration clause's letter. Surviving guarantees: record rkeys + values
  preserved verbatim; exactly one public mint per account (stage-before-mint); the old
  identity retired with an honest tombstone; Update fan-out so cached remotes converge.
- **IMPLEMENTATION DETAIL — as shipped/hardened**: the claim-registry shape (091);
  stage-before-mint with staged-key resume; chacha20poly1305 envelope for the staged key,
  NULLed at done; MST walk as the record source of truth (index rebuilt from the walk);
  rev-checked cutover transaction; tombstone = root drop + honest 404s; post-run host
  crawl.

## Capabilities

### New Capabilities

(none)

### Modified Capabilities

- `identity` — migration semantics: "Migration path is non-destructive" amended with a
  dated "Superseded 2026-11-14" note (the `did:web` cohort is re-keyed + swapped, by the
  recorded decision); a new requirement pins the re-identify guarantees (record
  preservation, exactly one public mint, honest tombstone, handle-resolution continuity,
  Update-fan-out convergence).
- `signin` — "One identity per person across paths" gains the re-identify continuity
  guarantee: a re-keyed DID is the same person, never a duplicate account.
- `account-lifecycle` — identity supersession federates the cross-link change (Update
  fan-out to known inboxes) and the superseded identity stops serving as a live person
  (honest tombstone), extending the capability's "federated artifacts do not outlive
  their account" rule from account death to identity death.

## Impact

- **Server**: `bytescape-server/src/pds/reidentify.rs` (580 lines incl. tests),
  `migrations/091_pds_did_reidentify.sql` (claim registry), `pds/did_doc.rs` (retirement
  tombstone gate), `pds/test_support.rs` (test-only PLC-directory stub, `#[cfg(test)]`),
  `db/mod.rs` (migration wiring), `main.rs` (gated runner + post-run host crawl).
- **Data**: one-shot migration of every active `pds_accounts` row with
  `did LIKE 'did:web:%'` (excluding the `_instance` host identity, which never migrates);
  old account rows deleted at cutover, repos re-pointed, blocks/blobs re-attributed,
  derived record index rebuilt from the walk.
- **Flags/rollout**: `REIDENTIFY_DID_WEB`, fail-closed (only the literal `apply`,
  case-insensitive, executes; read once at boot; no HTTP surface). Per-account
  irreversibility: a public PLC mint and an old-root drop.
- **Interop**: remotes converge on the new `alsoKnownAs` target via the Update fan-out;
  the retired `did:web` identity answers honest tombstones (404 / RepoNotFound class);
  the host is re-crawled so re-pointed repos re-index.

## Out of scope

- Fresh-mint `did:plc` issuance for new accounts (realignment 5.4, shipped separately).
- The residual +24h `getLatestCommit` re-check of the retired probe (realignment
  tasks 5.5 — still open, external).
- Block garbage collection (retired commit-chain blocks stay as uncollected audit
  residue) and any change to the shared-CID ownership model (documented rule:
  CID-first-writer-wins, CID-keyed reads) — the R2-8 collection half is tracked
  separately.
