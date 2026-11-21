# Tasks

Provisional model (design.md decisions 3–4): Mastodon signups keep no minted AT identity and
Bluesky signups keep no AP actor until native migration. Tasks gated on the owner's OQ-A/OQ-B
verdicts are marked `[OQ-A]`/`[OQ-B]`; group 6.4 closes the gates.

## 1. Signup provisioning cutover (protocol retention)

- [ ] 1.1 Bluesky OAuth signup stops minting a native AT identity (skip PDS account/repo
  issuance in `api/oauth.rs` signup path) and seeds
  `posting_identities(protocol='atproto', identity_type='linked', linked_account_id=<bluesky
  row>)`; verify with an integration test: a fresh Bluesky signup creates no `pds_accounts`
  row, no repo rows, and an AT post resolves to the linked `did:plc`
- [ ] 1.2 Mastodon OAuth signup stops minting a native AT identity; verify with an
  integration test: a fresh Mastodon signup creates no `pds_accounts`/`pds_repo_roots` rows
  and no `did:plc` mint is attempted (PLC mock untouched)
- [ ] 1.3 Username = arrival identity at signup (Bluesky handle; Mastodon
  `user@instance`, normalized), replacing generated local names; verify: signup test asserts
  `users.username` equals the arrival identifier and duplicate-signup collision is rejected
- [ ] 1.4 Email signup keeps dual apportioning unchanged (minted `did:plc` + AP actor,
  cross-linked); verify existing email signup tests pass unmodified
- [ ] 1.5 Returning-user linkage regression (both OAuth paths key on `linked_accounts`);
  verify re-login reaches the same account with zero new identity rows
- [ ] 1.6 Gate or remove the `051_backfill_posting_identities` boot re-run (it re-seeds
  `identity_type='bytescape'` posting rows for all live users at every service start);
  verify: restart the service twice and assert no shadow posting row reappears for a
  protocol-signup account
- [ ] 1.7 Update `wiki/design/screens/onboarding-login.md` and `wiki/design/screens/
  accounts.md` signup/username descriptions; verify the docs describe all three paths'
  identity outcomes as the tests above assert

## 2. Serving and resolution

- [ ] 2.1 Handle/username resolution serves protocol accounts from their own identity
  (WebFinger, `/.well-known/atproto-did`, `appview_did_handle` seeded from the linked DID);
  verify resolution tests for a Bluesky account return the real `did:plc` and for a
  Mastodon account resolve `user@instance` to the home actor
- [ ] 2.2 Actor documents and cross-links: email cohort unchanged (minted actor,
  `alsoKnownAs` = `at://did:plc`); protocol cohorts serve no local actor; verify actor-doc
  tests cover all three cohorts `[OQ-B]`
- [ ] 2.3 Frontend surfaces (profile, onboarding, settings) display the arrival identity as
  the username; verify component tests for both identifier formats

## 3. Cohort realignment runners

- [ ] 3.1 Extend `supersede_minted_actors` eligibility to the Bluesky-signup cohort (retire
  minted AP actors: `retired_ap_actors` staging + fan-out + key drop, `allow_usernames`
  verification hook); verify dry-run/apply unit tests and that a retired actor serves a
  key document while draining and a Tombstone after
- [ ] 3.2 Add the minted-AT-identity deprovision runner (same env-gate posture:
  dry-run/apply, `allow_usernames`, audit-logged): `purge_native_repo` + repo-root tombstone
  + `pds_accounts`/`pds_did_reidentify`/`posting_identities` removal + re-point posting
  identity to `'linked'` + username rebind to the arrival identity; verify the runner's
  end-state equals the 2026-11-19/20 `lovingisliving` test fixture (shadow AP rows gone
  after the owner-authorized cascade cleanup of 2026-11-20, snapshots in `audit/`; users row
  AP fields cleared, `linked_accounts`, `appview_did_handle` intact)
- [ ] 3.3 Realignment docs + audit-log review (runner semantics recorded in
  `wiki/developers/` and the change's spec deltas); verify dry-run output is reviewable
  before any `apply`

## 4. Native migration — AT Protocol pathway

- [ ] 4.1 Repo CAR export/import for a Bluesky migrant (record-verbatim; abort-not-lose
  semantics reused from `Re-identify preserves the account's content`); verify import tests
  assert rkey/value preservation and refusal-on-incomplete-walk
- [ ] 4.2 Handle rebind + PLC service endpoint rotation to the Bytescape PDS (same
  `did:plc`); verify resolution tests: `at://` URIs resolve via Bytescape, new handle
  resolves, no second DID exists
- [ ] 4.3 Opt-in migration flow (API + `MIGRATION_ENABLED` gate, idempotent, resumable);
  verify e2e migration test on the test server and rollback/retry behavior

## 5. Native migration — ActivityPub Move pathway

- [ ] 5.1 Native AP actor provisioning at migration opt-in (alias carries the home actor in
  `alsoKnownAs`); verify actor-doc tests show one person across both actor ids
- [ ] 5.2 Home-instance migration setup using the stored OAuth token (alias registration +
  `Move` issuance) with a manual fallback; verify against probe instances that the `Move`
  is delivered and followers migrate
- [ ] 5.3 Inbound `Move`/`Follow` ingestion for moved followers; verify a follower of the
  home actor lands as a follower of the native actor

## 6. Integration verification

- [ ] 6.1 E2E on test: fresh Bluesky signup = one identity end-to-end (post, follow, story,
  feed) with no minted rows anywhere; verify row-level audit matches the amended model
- [ ] 6.2 E2E on test: fresh Mastodon signup likewise `[OQ-A]`
- [ ] 6.3 Realignment dry-run → apply on test; verify no second person per account
  (WebFinger, actor id, `/.well-known/atproto-did` all converge on the surviving identity)
- [ ] 6.4 Close the owner gates: record the OQ-A (Mastodon AT-presence loss) and OQ-B (AP
  actor for Bluesky signups) verdicts in the change; if either reverses the provisional
  model, amend the `identity`/`signin` deltas and adjust groups 2/3 before archive

## Workflow follow-up

- Run `openspec validate` (and `--strict`) at each checkpoint; archive the change after the
  project's review requirements are satisfied and specs are synced.
