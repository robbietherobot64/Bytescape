# Design — Identity model amendment: protocol signup retention + native migration pathways

## Context

See proposal.md — Why for motivation and the audited current behavior (2026-11-19, test).
Constraints that shape the approach:

- Provisioning today mints from three call sites: `api/auth.rs::signup` (email),
  `api/oauth.rs` (Bluesky/Mastodon OAuth), and `feed::provision_ap_actor` (AP actor issuance,
  `AP_ACTORS_ENABLED`-gated); the PDS side mints `pds_accounts` + repo at
  `com.atproto.server.createAccount`, and `posting_identities` is seeded `identity_type=
  'bytescape'`. The schema already supports `identity_type='linked'` with
  `linked_account_id` (`posting_identities` check `linked_identity_requires_account`) — the
  linked-identity posting path exists but is not seeded for protocol signups.
- Precedent for cohort realignment exists and is the house style: `add-identity-realignment`
  (2026-11-14) shipped `supersede_minted_actors` (eligibility =
  `linked_accounts.provider='mastodon'`, `allow_usernames` verification hook, gated by
  `RETIRE_MASTODON_MINTED_ACTORS`) and `pds::reidentify::supersede_did_web`
  (`REIDENTIFY_DID_WEB`), both dry-run/apply, audit-logged, with staged key material and
  tombstone semantics (`ap/retire.rs`, `account-lifecycle`, `actors` specs).
- The manual 2026-11-19 teardown of the audited `lovingisliving` shadow account on test is
  the reference end-state: minted-actor retirement staged via `retired_ap_actors` (frozen
  Delete fan-out, full-embed `Undo` retractions), repo purged via
  `com.atproto.repo.deleteRecord` per record (bridge `after_delete` retracts bridged
  Creates) + `purge_native_repo` tail (repo-root tombstone), identity rows removed, the
  linked real-DID rows (users row, `linked_accounts`, `appview_did_handle`) preserved.
- Return-user lookup for Bluesky already keys on
  `linked_accounts(provider='bluesky', external_id=<did>)` (`api/oauth.rs`); Mastodon likewise
  on its `linked_accounts` row. Username uniqueness for arrival identities is global by
  construction (bsky handles, `user@instance`).

## Goals / Non-Goals

**Goals:**
- One identity per person at signup: the user's own, surfaced as their username.
- Email signups keep dual apportioning (minted AT + AP), unchanged.
- Opt-in migration to a native `bytescape.social` account over each protocol's established
  pathway (AT PDS move / repo import + handle rebind; AP `Move` + alias).
- Existing dual-apportioned cohort realigned with the established supersession machinery,
  no second person left on either network.
- Reuse the deletion/retirement paths (`stage_actor_retirement`, `purge_native_repo`,
  tombstone registry) for all teardown; no parallel teardown code.

**Non-Goals:**
- AT↔AP content bridging for cohorts that lose a protocol surface (OQ-A/OQ-B pending owner).
- Changes to email signup, feed ingestion, follows, import pipeline.
- PLC directory semantics beyond what migration/tombstone needs.
- Frontend IA work beyond username display (tracked separately in `settings-account-ia`).

## Decisions

1. **Username = arrival identifier.** `users.username` carries the user's own identity
   (Bluesky handle, Mastodon `user@instance`), normalized (lowercased host, leading `@`
   stripped) with the raw form kept for display. Alternative — keep a local username and
   display the identity only on the profile — rejected: the owner's requirement is that the
   identity IS the username. Email signups keep the locally chosen name; migrated accounts
   adopt a native handle (`{name}.bytescape.social`) at migration.
2. **Bluesky signup: no minted AT identity; the linked DID is the posting identity.** Skip
   PDS account/repo minting at signup; seed `posting_identities(protocol='atproto',
   identity_type='linked', linked_account_id=<bluesky row>)`. AT-visible writes go out via
   the real account's OAuth (the established linked-account acting pattern). Alternative —
   keep the minted repo as "Bytescape presence" — is exactly the shadow the owner ordered
   removed (audit: `lovingisliving`).
3. **Mastodon signup: no minted AT identity.** The account has no AT presence until it
   migrates (provisional; see OQ-A). The alternative (keep minting `did:plc`) contradicts the
   binding decision quote ("the only user apportioned both identities should be those who did
   not have either in the first place").
4. **Bluesky signup: no AP actor until migration** (provisional; see OQ-B). `AP_ACTORS_ENABLED`
   continues to gate the email cohort only. If OQ-B resolves the other way, the minted actor
   for this cohort must be visually and semantically derived from the real account (single
   person, `alsoKnownAs` = `at://did:plc`), never presented as a second profile.
5. **AT migration = PDS move, identity preserved.** Export the account's repo (CAR via
   `com.atproto.sync.getRepo`), import to the Bytescape PDS (record-verbatim, reusing the
   `Re-identify preserves the account's content` guarantees and its walk/abort machinery),
   rotate the PLC service endpoint to Bytescape (same DID, same or rotated signing key per AT
   migration semantics), and rebind the handle to `{name}.bytescape.social` (the old
   host-bound handle stops resolving; `at://` URIs keep resolving by DID). Alternative —
   mint a new native `did:plc` and tombstone the old — is NOT the AT migration pathway and
   breaks every `at://did:plc:` reference the person ever earned; rejected by the owner's
   "use the established migration pathways" instruction.
6. **AP migration = `Move` destination + alias.** Bytescape provisions the native AP actor
   (this is the minted-identity moment the user opts into), carries the home actor in
   `alsoKnownAs`, and — using the stored home-instance OAuth token (the
   `Stored home-instance authorization` pattern) — completes the home instance's own
   migration setup (alias registration + `Move` issuance) so followers migrate; a fully
   manual path (user configures their home instance themselves) remains available. The
   migration handler ingests inbound `Move`/`Follow` so moved followers land correctly.
   Alternative — Bytescape issues the `Move` on the home instance's behalf without the
   instance's migration API — would forge migration state; rejected.
7. **Cohort realignment = one-shot gated runners, house style.** Extend
   `supersede_minted_actors` eligibility to the Bluesky cohort (retire minted AP actors;
   tombstone registry) and add a deprovision runner for minted AT identities
   (`purge_native_repo` + repo-root tombstone + `pds_accounts`/`posting_identities` removal +
   re-point `posting_identities` to `'linked'` + rebind username to the arrival identity),
   both `dry-run`/`apply`, `allow_usernames`-limited, audit-logged — the exact shape of the
   manual 2026-11-19 test cleanup. Runner names follow the existing
   `RETIRE_*`/`REIDENTIFY_*` env-gate posture. The pre-amendment minted-DID PLC ops are
   public residue: document, and issue PLC tombstone ops only via the account-deletion
   semantics where already established.
8. **Teardown is deletion-path reuse, never new code.** Every removal of an identity/actor/
   repo runs the `account-lifecycle` machinery (`stage_actor_retirement` staging + drain,
   `purge_native_repo`, `on_account_gone`) so retractions, fan-out and tombstones are
   identical to account death.

## Risks / Trade-offs

- [OQ-A: Mastodon cohort loses AT presence (posts invisible to Bluesky side, no native
  handle)] → flagged for the owner as an explicit open question; provisional model accepts
  the loss until native migration. If reversed, `identity` delta reverts for that cohort and
  the deprovision runner skips it — no other design change.
- [OQ-B: Bluesky cohort loses fediverse reach until migration] → same posture; if reversed,
  decision 4's derived-actor variant is specified and the runner's AP retirement for this
  cohort becomes mint-with-cross-link instead of retire.
- [Username churn on the existing cohort (URLs, activity ids keyed on old usernames)] →
  row ids and actor URLs stay stable (retirement registry keeps old actor ids answering with
  a tombstone); username change is display/lookup level; add a resolution alias window.
- [Migration fidelity bugs silently lose records] → bound by the already-shipped
  `Re-identify preserves the account's content` guarantees; migration acceptance tests reuse
  its verbatim-preservation suite; abort-not-lose semantics carry over.
- [Public PLC ops of retired minted DIDs remain resolvable] → inherent to the PLC log;
  tombstone ops issued only where account-deletion semantics already do; documented residue.
- [Return-user sign-in during realignment window] → runners are staged (registry first,
  purge second) exactly like `add-identity-realignment`; sign-in keyed on `linked_accounts`
  is unaffected by minted-row removal.
- [Boot-time backfill re-seeds shadow posting rows] → the migration runner re-runs every
  migration at boot, and `051_backfill_posting_identities` re-inserts
  `identity_type='bytescape'` posting rows for all live users (observed 2026-11-19
  re-seeding the cleaned QA account on each of two restarts); the provisioning cutover must
  gate/remove that backfill and the cohort runner re-points existing rows to `'linked'`.
  Until then, a `'linked'` row carrying the linked real DID is the only stable manual
  end-state (the backfill's `ON CONFLICT DO NOTHING` skips existing rows).

## Migration Plan

1. **Cutover (BREAKING)**: ship signup provisioning gates (no mint on protocol paths;
   username = arrival identity) to test first; verify against a fresh Bluesky and Mastodon
   signup (the `lovingisliving`/`xxlovingislivingxx` QA shapes).
2. **Cohort realignment**: run the two one-shot runners in `dry-run`, audit-log, then
   `apply` on test; prod after review. The manual 2026-11-19 `lovingisliving` cleanup is the
   expected end-state fixture.
3. **Migration features** behind `MIGRATION_ENABLED` (email cohort unaffected); AT path
   first (PDS move + handle rebind), then AP `Move` destination.
4. **Rollback**: revert the binary for step 1 (new signups already provisioned stay valid —
   they hold only real identities); runner effects are idempotent, audit-logged, and the
   retirement registry is append-safe.

## Open Questions

- **OQ-A — Mastodon signups' loss of minted AT identity** (owner decision gate; see
  proposal.md). Provisional: accept; migrate for AT presence.
- **OQ-B — AP actor for Bluesky signups: federated reach vs none until migration** (owner
  decision gate; see proposal.md). Provisional: none until migration.
- Defer-safe: exact display formatting of `user@instance` usernames in the frontend (UI
  detail, no spec impact); whether migrated Bluesky accounts may keep a secondary alias on
  their old handle (DNS-dependent; default no).
