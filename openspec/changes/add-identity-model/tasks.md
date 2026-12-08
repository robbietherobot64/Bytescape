# Tasks

Final slot model (proposal.md): every account has an AT slot and an AP slot, each filled by
a Linked or Native identity; OQ-A/OQ-B are resolved (mint per the matrix) and no tasks are
gated on them. Owner questions 1–4 (proposal.md) are all RESOLVED (2026-11-21 delegated
answers: numeric-increment AP handle fallback; Bluesky-local-part AP handle; switcher
placement = bottom-right corner + Switch Accounts popup above logout + Add account;
replaced-identity content stays bound to the authoring identity). Migration is MANUAL ONLY
(no automatic migration) — encoded as the OQ-5 guard task 6.4.

## 1. Signup provisioning cutover (slot gates)

- [ ] 1.1 Bluesky OAuth signup stops minting the native AT identity: gate the PDS
  account/repo mint in `consume_temp_token` (`api/auth/oauth_signup.rs`) so the bluesky path
  skips it (Mastodon and email paths keep minting); seed
  `posting_identities(protocol='atproto', identity_type='linked', linked_account_id=<bluesky
  row>)`; verify with an integration test: a fresh Bluesky signup creates no `pds_accounts`
  row/repo rows and an AT post resolves to the linked `did:plc`
- [ ] 1.2 Bluesky OAuth signup KEEPS minting its native AP actor (AP slot Native —
  `bluesky_callback`'s `issue_actor_for_user` call stays); verify a fresh Bluesky signup
  ends with exactly two identities: linked `did:plc` + native `https://…/@<name>` actor with
  `alsoKnownAs` cross-link, and no third (AT) identity
- [ ] 1.3 Mastodon (and other fediverse) OAuth signup unchanged end state — linked
  home-instance actor + native `did:plc`; the AT mint in `consume_temp_token` keeps running
  for this provider; verify a fresh Mastodon signup creates exactly the two slot identities
  and no local AP actor
- [ ] 1.4 Username = arrival identity at signup (Bluesky handle; fediverse
  `user@instance` normalized), replacing generated local names; verify: signup test asserts
  `users.username` equals the arrival identifier and duplicate-signup collision is rejected
- [ ] 1.5 Email signup keeps both mints unchanged; verify existing email signup tests pass
  unmodified
- [ ] 1.6 Returning-user linkage regression (both OAuth paths key on `linked_accounts`);
  verify re-login reaches the same account with zero new identity rows
- [ ] 1.7 Refine `ap::issue::issue_actor_for_user`'s mastodon guard to the AP-slot contract:
  still blocks minting a native AP actor for fediverse-linked accounts, but never blocks
  Bluesky-linked accounts (AP slot Native) and never retro-blocks an email account that
  links Mastodon after minting; verify guard unit tests cover all four cases
- [ ] 1.8 Gate or remove the `051_backfill_posting_identities` boot re-run (it re-seeds
  `identity_type='bytescape'` posting rows for all live users at every service start);
  verify: restart the service twice and assert no shadow posting row reappears for a
  protocol-signup account
- [ ] 1.9 Native AP handle derivation helper (owner-answered 2026-11-21 defaults:
  provider-derived local part for Bluesky sign-ups; numeric-increment collision fallback)
  isolated in one function; verify unit tests for the two decided rules as recorded in
  proposal.md OQ 1–2
- [ ] 1.10 Update `wiki/design/screens/onboarding-login.md` and `wiki/design/screens/
  accounts.md` signup/username descriptions; verify the docs describe all three paths'
  identity outcomes as the tests above assert

## 2. Serving and resolution

- [ ] 2.1 Handle/username resolution serves protocol accounts from their own identity
  (WebFinger, `/.well-known/atproto-did`, `appview_did_handle` seeded from the linked DID);
  verify resolution tests for a Bluesky account return the real `did:plc` and for a
  fediverse account resolve `user@instance` to the home actor
- [ ] 2.2 Actor documents and cross-links: email cohort unchanged (minted actor,
  `alsoKnownAs` = `at://did:plc`); Bluesky cohort serves its native AP actor cross-linked to
  the real `did:plc`; fediverse cohort serves no local actor; verify actor-doc tests cover
  all three cohorts
- [ ] 2.3 Frontend surfaces (profile, onboarding, settings) display the arrival identity as
  the username; verify component tests for both identifier formats

## 3. Cohort realignment runners (repurposed to the slot end-state)

- [ ] 3.1 Bluesky-cohort deprovision runner: remove ONLY the shadow native AT identity
  (`purge_native_repo` + repo-root tombstone + `pds_accounts`/`pds_did_reidentify`/
  `posting_identities` removal + re-point posting identity to `'linked'`; env-gate posture
  `REIDENTIFY_*`-style, dry-run/apply, `allow_usernames`, audit-logged) while RETAINING the
  native AP actor (it is the cohort's AP-slot identity under the final model); verify the
  dry-run's table list shows AP tables untouched and the end-state equals the 2026-11-19
  `lovingisliving` AT-side fixture minus its AP-retirement step
- [ ] 3.2 Mastodon-cohort minted-AP retirement unchanged: extend `supersede_minted_actors`
  eligibility as already scoped (retire minted AP actors, `retired_ap_actors` staging +
  fan-out + key drop, `RETIRE_*` gate) while RETAINING the native `did:plc`/repo (AT-slot
  identity); verify dry-run/apply unit tests and that a retired actor serves a key document
  while draining and a Tombstone after
- [ ] 3.3 Realignment docs + audit-log review (runner semantics recorded in
  `wiki/developers/` and the change's spec deltas); verify dry-run output is reviewable
  before any `apply`

## 4. Same-protocol identity replacement (new)

- [ ] 4.1 Replace API: swap a Linked identity for a different identity on the SAME network
  in one operation (delete old `linked_accounts` row + insert new one, keeping
  `ensure_one_per_network`); verify integration test: replace then list shows one link per
  network and the slot's network is unchanged
- [ ] 4.2 Replace must NOT run `unlink_account`'s `subscriptions`/`bluesky_import`-follows
  cleanup and must revoke the OLD identity's stored OAuth token, then authorize the new one
  through normal OAuth; verify follows/subscriptions survive a replace and the old token is
  rejected afterward
- [ ] 4.3 Content disposition for a replaced Linked AT identity — DECIDED (owner, OQ-4
  closed 2026-11-21): authored content stays bound to the identity that authored it and
  SHALL never be rewritten when a linked identity is replaced (owner decision); replacement
  affects future posting only; in-flight interactions stay keyed to the original identity;
  migration moves history via protocol-native pathways; verify the `identity` delta records
  this disposition with no placeholder wording

## 5. Native migration (kept from the earlier draft)

- [ ] 5.1 AT pathway: repo CAR export/import for a Bluesky migrant (record-verbatim;
  abort-not-lose semantics reused from `Re-identify preserves the account's content`);
  verify import tests assert rkey/value preservation and refusal-on-incomplete-walk
- [ ] 5.2 AT pathway: handle rebind + PLC service endpoint rotation to the Bytescape PDS
  (same `did:plc`); verify resolution tests: `at://` URIs resolve via Bytescape, new handle
  resolves, no second DID exists
- [ ] 5.3 AT pathway opt-in migration flow (API + `MIGRATION_ENABLED` gate, idempotent,
  resumable); verify e2e migration test on the test server and rollback/retry behavior
- [ ] 5.4 AP pathway: native AP actor provisioning at migration opt-in (home actor in
  `alsoKnownAs`); verify actor-doc tests show one person across both actor ids
- [ ] 5.5 AP pathway: home-instance migration setup using the stored OAuth token (alias
  registration + `Move` issuance) with a manual fallback; verify against probe instances
  that the `Move` is delivered and followers migrate
- [ ] 5.6 AP pathway: inbound `Move`/`Follow` ingestion for moved followers; verify a
  follower of the home actor lands as a follower of the native actor

## 6. Multi-account switching (placement DECIDED, owner 2026-11-21 — bottom-right corner)

- [ ] 6.1 Saved accounts per device + quick-switch API (session acts as one account at a
  time; accounts NEVER cross-linked — no shared follows/identity references); verify an
  integration test: two accounts on one device switch cleanly and neither exposes the
  other's rows
  - note (2026-11-22): add-account reuses the persisted-pair-first sequence via
    `activateNewAccount` (`apps/web/src/utils/api.ts`) — stash the current pair to the
    saved list, then `setTokens` synchronously (no await between stash and landing),
    then restart into the new session; inline native add and the popup message path
    both land through it.
- [ ] 6.2 Add-account flow routes through any of the three sign-in paths onto a separate
  account (no identity merging); verify adding an account already linked elsewhere does not
  adopt or overwrite the existing account
  - note (2026-11-22): compact popup flow implemented — inline anonymous native login
    (`apiAnon`/`authApi.loginAnon`, never presenting or refreshing the active session);
    Bluesky/Mastodon OAuth in a `window.open` child (opened synchronously, popup-blocked
    toast) signaling the opener via origin- and source-restricted `postMessage`
    (`bytescape:addAccount`); the child never writes shared localStorage — the opener
    writes the private key and activates atomically; OAuth callback error branches in
    `bytescape-server/src/api/oauth.rs` now redirect to `?oauth_error=` instead of raw
    JSON (requires a server deploy; not covered by the web-only test lane).
- [ ] 6.3 Switcher UI — DECIDED placement (owner 2026-11-21): logout relocated to the
  bottom right-hand corner of the screen; a Switch Accounts button directly above it pops
  up the device's saved sessions plus an Add account entry; the Accounts screen remains the
  management surface; mobile keeps its top bar with no new bottom-nav item; remaining
  design details are delegated (best practices); verify DOM tests for switch/add
  - note (2026-11-22): Add account now opens a compact inline popup view inside the
    switcher (native credentials complete inline; Bluesky/Mastodon OAuth in a child
    window), and the Accounts screen shows platform logos beside source labels
    (`PlatformLogos.tsx`); switcher rows carry no source label so no logo there;
    DOM tests cover switch, remove, inline add, and popup messaging (add + message
    flows landed 2026-11-22).
- [ ] 6.4 OQ-5 manual-migration guard (owner decision 2026-11-21: migration is MANUAL ONLY
  — no automatic migration): in `bytescape-server/src/api/settings.rs`
  `update_posting_identity`, reject the bare upsert path (`protocol='atproto'`,
  `identity_type='native'`, no `linked_account_id`) with a clear 4xx error pointing at the
  manual migration flow when the account's AT slot is linked; the email/native path and the
  `linked_account_id`-present replace path stay unaffected; verify with a regression test:
  linked Bluesky account + bare native AT upsert → 4xx mentioning the manual migration flow,
  email/native bare upsert → 200, replace path unchanged

## 7. Connections cards (DECIDED UI, owner 2026-11-21 — cross-change note)

- [ ] 7.1 Record the card format (Line 1 `Source - Handle` dot-form AT / `@`-form AP; Line
  2 `Linked|Native - Created|Linked <YYYY-MM-DD>`; no post stats; Linked/Native replaces
  Bound/Primary) as a spec delta/decision in the `settings-account-ia` change's
  `specs/account/connections/spec.md` when its Accounts-surface tasks are written; verify
  the delta's vocabulary contains no "Bound"/"Primary" card wording
- [ ] 7.2 Rename "Primary · bound" wording in `AccountView` doc
  (`bytescape-server/src/api/accounts.rs`) and any Connections UI copy to Linked/Native
  when the cards are built; verify a code search for `Primary · bound` returns no user-
  facing hit (implementation phase — not part of this planning-only change)

## 8. Integration verification

- [ ] 8.1 E2E on test: fresh Bluesky signup = exactly two identities end-to-end (linked
  `did:plc` posting + native AP actor federating, follow, story, feed); verify row-level
  audit matches the slot matrix
- [ ] 8.2 E2E on test: fresh Mastodon signup = exactly two identities (home actor linked +
  native `did:plc`); likewise email signup = native + native
- [ ] 8.3 Realignment dry-run → apply on test; verify Bluesky cohort retains AP actor and
  loses only the shadow AT identity; Mastodon cohort retains AT identity and loses only
  minted AP actors (WebFinger, actor id, `/.well-known/atproto-did` converge on the
  surviving identities)
- [ ] 8.4 Replacement + switcher e2e: replace a Bluesky link, content survives; two accounts
  switch without cross-leakage

## Workflow follow-up

- Run `openspec validate` (and `--strict`) at each checkpoint; archive the change after the
  project's review requirements are satisfied and specs are synced.
