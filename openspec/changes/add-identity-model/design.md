# Design — Identity model: two identity slots (Linked or Native)

## Context

See proposal.md for the owner's final model (2026-11-21) and the audited current behavior
(2026-11-19, test). Constraints that shape the approach:

- Provisioning mints from three call sites: `api/auth.rs::signup` (email), `api/oauth.rs`
  (Bluesky/Mastodon OAuth — `bluesky_callback` mints the AP actor, `consume_temp_token` in
  `api/auth/oauth_signup.rs` mints the AT/PDS account for BOTH providers unconditionally),
  and `ap::issue::issue_actor_for_user` (the single AP-issuance chokepoint, which today
  hard-rejects any user with `provider='mastodon'` in `linked_accounts`).
- The 2026-11-14 realignment gated the AP mint for Mastodon sign-ups
  (`oauth_complete`: mint only `if linked.provider != "mastodon"`); under the final model
  Bluesky sign-ups KEEP the AP mint (fills their AP slot) and Mastodon sign-ups KEEP the AP
  skip but keep their native AT mint (fills their AT slot).
- Cohort-realignment precedent is the house style: `add-identity-realignment` shipped
  `supersede_minted_actors` (retire minted AP actors for a cohort, `RETIRE_MASTODON_MINTED_
  ACTORS` gate, dry-run/apply, audit-logged) and `pds::reidentify::supersede_did_web`
  (`REIDENTIFY_DID_WEB`), with staged key material and tombstone semantics
  (`ap/retire.rs`).
- `api/accounts.rs` already: synthesizes native rows (`id: "pds:{did}"`) before linked rows
  in `GET /api/accounts`; enforces one link per network (`ensure_one_per_network`); unlink
  deletes the `linked_accounts` row AND cleans `subscriptions` by source and
  `follows WHERE follow_type='bluesky_import'`; never unlinks native rows. Account deletion
  (`DELETE /api/accounts/:id`, ~717-821) retires the fediverse actor first, removes
  story/status records for both native and linked DIDs, leaves `app.bsky.feed.post` records
  for linked accounts, wipes the native repo separately, and cleans `chat_messages` by
  linked ids.
- No switcher/identity-menu component exists yet: `apps/web/src/` has
  `screens/AccountScreen.tsx` and no `AccountSwitcher`/identity-menu code (grepped
  2026-11-21). The switcher is net-new UI. Its placement is decided (owner, 2026-11-21):
  bottom right-hand corner — logout relocated there, Switch Accounts button popping up the
  device's saved sessions directly above it, Add account alongside; the top-bar
  identity-menu dropdown proposal is superseded.
- `openspec/changes/settings-account-ia/specs/account/connections/spec.md` exists and
  specifies only the Connections list, unlink, and one-per-network — no card format, no
  Bound/Primary vocabulary — so the 2026-11-21 card-format decision does not conflict with
  it (cross-change note only).

## Goals / Non-Goals

**Goals:**
- Every account holds exactly two identity slots (AT, AP), each filled by exactly one
  identity: Linked (user's own, OAuth-connected) or Native (minted on the bytescape host).
- Signup provisioning implements the sign-up matrix precisely (no Bluesky triple-identity;
  Mastodon keeps native AT; email unchanged).
- Same-protocol identity replacement (swap a Linked identity) without destroying account
  content.
- Native migration via each protocol's established pathway (kept from the earlier draft).
- Multi-account switching with strictly separate accounts (placement decided 2026-11-21:
  bottom-right corner — see decision 8).
- Existing cohorts realigned with established runner machinery; teardown always via the
  deletion path.

**Non-Goals:**
- AT↔AP content bridging: slots are per-network identities, never bridges of each other.
- Cross-linking between a user's multiple Bytescape accounts (explicitly forbidden).
- Changes to feed ingestion, follows, import pipeline, email signup provisioning.
- PLC directory semantics beyond migration/tombstone needs.
- Frontend IA beyond what's specified here (Accounts surface cards live in
  `settings-account-ia`; this change records the 2026-11-21 decision as a cross-change note).

## Decisions

1. **Slot model as the provisioning contract.** A per-provider gate decides, at signup,
   which slot is Linked and which is Native (matrix in proposal.md). Bluesky: skip the AT/
   PDS mint in `consume_temp_token`'s bluesky path (keep the Mastodon and email mints);
   keep `bluesky_callback`'s AP actor mint. Mastodon/other fediverse: keep the AP-mint skip
   (AP slot Linked) and keep the native `did:plc` mint (AT slot Native). Email: both mints,
   unchanged. Alternative — keep today's Bluesky triple-identity — is exactly the shadow the
   owner ordered removed (audit: `lovingisliving`, 2026-11-19).
2. **Username = arrival identity on protocol paths.** `users.username` carries the user's
   own identity (Bluesky handle; `user@instance` normalized — lowercased host, leading `@`
   stripped, raw form kept for display). Email sign-ups keep the locally chosen name;
   migrated accounts adopt a native handle at migration. The identity IS the username
   (owner requirement); rejecting "keep a local username and display the identity only on
   the profile".
3. **Linked posting identity seeding.** A Bluesky sign-up seeds
   `posting_identities(protocol='atproto', identity_type='linked', linked_account_id=
   <bluesky row>)`; AT-visible writes go out via the real account's OAuth (established
   linked-account acting pattern). Same shape for fediverse-linked AP posting against the
   home actor where applicable. The schema already supports `identity_type='linked'` with
   the `linked_identity_requires_account` check.
4. **`issue_actor_for_user`'s Mastodon guard is refined, not removed.** It continues to
   block minting a NATIVE AP actor for accounts whose AP slot is Linked
   (`provider='mastodon'`, and later other fediverse providers) — that guard IS the AP-slot
   contract at the issuance chokepoint. What changes: (a) Bluesky-linked users pass through
   (their AP slot is Native); (b) an email account that later links Mastodon must not be
   retro-blocked from an already-minted native actor, nor re-minted — slot state at signup
   governs, and later linking does not re-run provisioning. `ap_identity_for_user` keeps
   resolving Mastodon-linked users to their home actor (Linked slot) and others to
   `user.ap_actor_id`.
5. **Native handle rules (owner-answered 2026-11-21 defaults).** AT: existing
   numeric-suffix uniqueness loop (observed in `bluesky_callback` base-username derivation)
   reused for native minting. AP: desired local part = provider-derived (Bluesky: local part
   of the Bluesky handle; fediverse-linked paths don't mint AP) with deterministic
   numeric-increment fallback on collision (`name2`, `name3`, …). Both rules are decided
   answers (proposal.md OQ 1–2) and are isolated in one handle-derivation helper so a
   future change only touches that helper.
6. **Replacement = unlink + link in one slot, content preserved.** A replace flow fills a
   slot with a new identity of the SAME network: delete the old `linked_accounts` row,
   insert the new one, keep the one-per-network invariant. Two separations from raw unlink
   are required: (a) replace MUST NOT run `unlink_account`'s `subscriptions`/
   `bluesky_import`-follows cleanup (that cleanup belongs to genuine unlink); (b) replace
   revokes the stored OAuth authorization for the old identity (token revocation on
   unlink/replace), and the new link goes through the normal OAuth authorization. What
   happens to posts authored through the old linked identity is decided (owner, OQ-4 closed
   2026-11-21): authored content stays bound to the identity that authored it, never
   rewritten — replacement affects future posting only; no content deletion happens
   implicitly.
   Alternative — allow cross-network slot swaps — rejected: violates one-per-network and
   the slot's protocol identity.
7. **Migration = each protocol's established pathway (unchanged from the earlier draft).**
   AT: CAR export (`com.atproto.sync.getRepo`) → record-verbatim import to the Bytescape
   PDS (reusing `Re-identify preserves the account's content` walk/abort machinery), PLC
   service endpoint rotation (same `did:plc`), handle rebind to bytescape.social; no second
   DID, ever. AP: native actor provisioned at opt-in with home actor in `alsoKnownAs`;
   home-instance alias registration + `Move` issuance via the stored OAuth token, manual
   fallback retained; inbound `Move`/`Follow` ingestion so moved followers land. Migration
   converts a Linked slot to Native — it never mints the other slot and never creates a
   second live person. Migration is **manual only** (owner decision 2026-11-21): no
   automatic migration; the bare native AT posting upsert path in `update_posting_identity`
   is guarded (OQ-5) — it rejects with a 4xx pointing at the manual migration flow when the
   account's AT slot is Linked.
8. **Multi-account switching: accounts are isolated units.** Saved accounts per device
   (session tokens per account, device-local list), quick-switch list, add-account flow
   (routes through any of the three sign-in paths onto a separate account). NEVER
   cross-linked: switching changes which account the session acts as; no shared state,
   follows, or identity references between accounts. Placement is decided (owner,
   2026-11-21): the bottom right-hand corner of the screen — logout relocated there, a
   Switch Accounts button directly above it popping up the device's saved sessions, Add
   account alongside (this supersedes the top-bar identity-menu dropdown proposal; the
   Accounts screen remains the management surface; mobile keeps its top bar with no new
   bottom-nav item); remaining design details are delegated (best practices).
9. **Cohort realignment = one-shot gated runners, repurposed to the final end-state.**
   - Bluesky cohort (provisioned with the extra native AT identity): deprovision runner
     removes the shadow native AT identity (`purge_native_repo` + repo-root tombstone +
     `pds_accounts`/`pds_did_reidentify`/`posting_identities` removal + username already =
     arrival identity) and re-points posting rows to `'linked'` — but RETAINS the native AP
     actor (under the final model it is their AP-slot identity). The 2026-11-19/20 test
     teardown is the reference fixture for the AT-side rows only; its AP-side retirement
     step is NOT part of this runner.
   - Mastodon cohort (pre-2026-11-14 minted AP actors): unchanged — retire minted AP actors
     via extended `supersede_minted_actors` eligibility; RETAIN the native `did:plc`/repo
     (it is their AT slot under the final model). The 2026-11-14 realignment's own cohort
     (no local mint at all) needs no AP work.
   - Runner posture: `dry-run`/`apply`, `allow_usernames`-limited, audit-logged, `RETIRE_*`/
     `REIDENTIFY_*` env-gate style. Pre-amendment minted-DID PLC ops are public residue:
     documented; tombstones only where account-deletion semantics already issue them.
10. **Teardown is deletion-path reuse, never new code.** Every identity/actor/repo removal
    (replace cleanup, cohort deprovision, migration abort teardown if any) runs the
    `account-lifecycle` machinery (`stage_actor_retirement`, `purge_native_repo`,
    `on_account_gone`) so retractions, fan-out and tombstones are identical to account
    death.

## Risks / Trade-offs

- [Owner OQ defaults (AP handle collision form; Bluesky-derived AP handle; switcher
  placement; linked-AT-replacement content disposition)] → all closed 2026-11-21 with the
  recorded answers (numeric increment; Bluesky-derived local part; bottom-right corner;
  content stays bound to the authoring identity); each is isolated (handle derivation in
  one helper; placement is UI-only; OQ-4 gates only the replace flow's content behavior) so
  a verdict changes one seam.
- [Bluesky cohort AP actor double-count during realignment] → the deprovision runner must
  NOT touch AP rows; dry-run output lists affected tables explicitly so a reviewer can
  confirm AP retention before apply.
- [Replacement destroying content via the raw unlink path] → decision 6 separates replace
  from unlink; integration test asserts follows/subscriptions survive a replace.
- [Username churn on the existing cohort (URLs, activity ids keyed on old usernames)] →
  row ids and actor URLs stay stable (retirement registry keeps old actor ids answering
  with tombstones); username change is display/lookup level; add a resolution alias window.
- [Migration fidelity bugs silently lose records] → bound by the already-shipped
  `Re-identify preserves the account's content` guarantees; acceptance tests reuse its
  verbatim-preservation suite; abort-not-lose semantics carry over.
- [Public PLC ops of retired minted DIDs remain resolvable] → inherent to the PLC log;
  documented residue; tombstones only where account-deletion semantics already do.
- [Return-user sign-in during realignment window] → runners staged (registry first, purge
  second); sign-in keyed on `linked_accounts` is unaffected by minted-row removal.
- [Boot-time backfill re-seeds shadow posting rows] → `051_backfill_posting_identities`
  re-inserts `identity_type='bytescape'` rows for all live users at every start (observed
  2026-11-19 re-seeding the cleaned QA account); the provisioning cutover must gate/remove
  that backfill and the cohort runner re-points existing rows to `'linked'`.
- [Slot rule vs. later linking (email account links Bluesky later)] → later links fill
  nothing retroactively: an existing identity in a slot is not replaced by linking (the
  one-per-network rule and slot occupancy both block a second identity); replacement is the
  explicit path and is same-network only.

## Migration Plan

1. **Cutover (BREAKING)**: ship the per-provider signup slot gates (skip AT mint for
   Bluesky; keep AP mint for Bluesky; keep both for Mastodon/email) plus username =
   arrival identity to test first; verify against fresh Bluesky and Mastodon signups (the
   `lovingisliving`/`xxlovingislivingxx` QA shapes, now expecting TWO identities each).
2. **Cohort realignment**: run the repurposed runners in `dry-run`, audit-log, then `apply`
   on test; prod after review. AP rows retained for the Bluesky cohort; AT rows retained for
   the Mastodon cohort.
3. **Replacement + migration + switcher** behind `MIGRATION_ENABLED` (and their own UI
   gates); AT migration path first, then AP `Move` destination, then switcher (placement
   decided 2026-11-21: bottom-right corner; migration itself is manual-only).
4. **Rollback**: revert the binary for step 1 (new signups already provisioned stay valid);
   runner effects are idempotent, audit-logged, and the retirement registry is append-safe.

## Open Questions

All owner questions are RESOLVED (2026-11-21):
1. Native fediverse handle collision default → **numeric increment suffix** (`name2`,
   `name3`, …).
2. Bluesky sign-up's native fediverse handle local part → **local part of the Bluesky
   handle**, falling back to Q1's rule.
3. Account switcher placement → **bottom-right corner of the screen**: logout relocated
   there, Switch Accounts button popping up the device's saved sessions directly above it,
   Add account alongside (supersedes the top-bar identity-menu dropdown proposal; Accounts
   screen remains the management surface; mobile top bar persists, no new bottom-nav item).
4. Content disposition for a replaced Linked AT identity → **authored content stays bound
   to the identity that authored it, never rewritten**; replacement affects future posting
   only; in-flight interactions stay keyed to the original identity; migration moves
   history via protocol-native pathways.
5. (OQ-5) **Migration is manual only** — no automatic migration; the bare native AT posting
   upsert in `update_posting_identity` rejects with a 4xx pointing at the manual migration
   flow when the account's AT slot is Linked (see risks below).

Defer-safe (UI/spec-level, not blocking): exact display formatting of `user@instance`
usernames in the frontend; whether migrated Bluesky accounts keep a secondary alias on their
old handle (DNS-dependent; default no).
