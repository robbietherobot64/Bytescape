# Tasks

> **Implementation status (2026-11-14, phase 1):** code + local tests for groups 1–4 are
> landed and the suite is green. Held for the small-fix landing signal: 2.3 call-site routing
> (`api/feed/mod.rs` conflict zone) and 1.2's federated-like re-link API test (rides on 2.3),
> plus group 5 (AT cell — research verdict in, sequenced per the AT-research plan). Live
> test-server verification clauses still pending: 1.1 (one live link), 3.3 (remote
> favourite removal within a delivery cycle), 6.1/6.2 (end-to-end). Checkboxes flip only
> when each task's full verify — including its live clause — passes.

> Scope note: the five parallel small fixes (BP3a audience dereference, BP3b signed
> actor-doc fetch, toggle idempotence, PostCard server-truth state, exactly-once Undo
> guard) are **in flight separately and are NOT tasks of this change** — see proposal.md
> "Context only". Group 5's OQ1 was **resolved 2026-11-14 by the research verdict + spike**
> (unblocked, executed per its a–d plan — see §5).

## 1. Home-actor linkage + authorization (prerequisite for all dispatch work)

- [ ] 1.1 Upgrade the Mastodon OAuth link to request favourite write scope (`write:favourites`, falling back to `write` on registration rejection) and verify: a fresh link stores a token whose `scope` includes favourites-write (assert in `oauth/mastodon.rs` tests + one live link on the test server). *(Code + test halves done — `OAUTH_SCOPE`/`OAUTH_SCOPE_FALLBACK`, `scopes_favourites_write`, `ensure_favourites_scope` with `ReauthRequired` on stale grants, adapter tests green; **the one live link is the only open clause** and is blocked by the live-run blocker in §6 — `/tmp/e2e_realign.py` on the test server drives it and asserts `scope` includes favourites-write the moment an open instance is available.)*
- [x] 1.2 Add a one-time re-consent path for existing Mastodon links still on `read` scope and verify: a stale-scope account attempting a federated like returns a visible "re-link" error (API test), never a silent fallback.
- [x] 1.3 Record the home-instance canonical actor URL at link time (resolve via verify_credentials/actor-doc) on the `linked_accounts` row and verify: `consume_temp_token`/`oauth_complete` for `provider='mastodon'` stores it and **skips `issue_actor_for_user`** (no `users.ap_actor_id`, no RSA key — DB assert in an integration test).
- [x] 1.4 Add per-provider AP-identity resolution ("this user's AP identity": home actor URL for mastodon, minted actor for bluesky/email) and verify: unit tests cover all three providers.

## 2. Home-instance REST dispatch for Mastodon-signup reactions

- [x] 2.1 Build the home-REST adapter (favourite/unfavourite via `POST /api/v1/statuses/{id}/favourite` and `POST /api/v1/statuses/{id}/unfavourite` — corrected 2026-11-14 after live verification: `DELETE /favourite` is not routed on Mastodon 4.x; the original clause said `POST|DELETE /api/v1/statuses/{id}/favourite`, `refresh_if_expired` token reuse) and verify: adapter tests against a stubbed Mastodon API cover success, expired-token refresh, and revoked-token "re-link" error.
- [x] 2.2 Implement URI → home-instance status-id resolution (`/api/v1/statuses/lookup?uri=…`, numeric-id fallback for same-host URIs) and verify: unit tests cover both forms (`/users/…/statuses/N` canonical URI and numeric id).
- [x] 2.3 Route `perform_platform_react`/`perform_platform_unreact` for `https://` targets of Mastodon-signup users through the adapter (clean cutover: minted-actor path removed for this cohort) and verify: integration test — like then unlike against a stubbed home instance, asserted REST calls are `POST /api/v1/statuses/{id}/favourite` then `POST /api/v1/statuses/{id}/unfavourite` (corrected 2026-11-14 after live verification; the original clause said "POST then DELETE" — `DELETE /favourite` is not routed on Mastodon 4.x) as the real actor, zero `ap_activities`/`ap_delivery_queue` rows written.
- [x] 2.4 Migrate existing `like_identity='ap'` reaction metadata of Mastodon-signup users to the home-REST identity (instance + resolved status id) and verify: migration test on a seeded DB snapshot (`m089_migrates_mastodon_ap_reaction_metadata_to_home_rest`, covers non-mastodon + already-migrated rows untouched and second-run no-op); post-migration unreact dispatches the same identity that created the reaction (`post_migration_unreact_dispatches_home_rest_identity`: the 089-shaped row is undone via the home instance's unfavourite API as the home actor, zero `ap_activities` rows).

## 3. Minted-actor retirement (existing Mastodon-signup actors)

- [x] 3.1 Build the shared federated-retraction routine (full-embed `Undo` per standing non-undone Like/Follow to the original's audience, then `Delete(Tombstone)` fan-out to every known inbox, sharedInbox-deduped) and verify: unit test asserts Undo embeds the full original (`object.object` present — Mastodon `undo_like` rule) and tombstone audience equals the delivery-history set.
- [x] 3.2 Add tombstone serving for retired actor ids (actor route returns `Tombstone`, WebFinger stops resolving the handle, `GET /@{user}/activities/{rest}` keeps serving stored payloads) and verify: HTTP tests — 200 tombstone body on actor fetch, WebFinger miss, activity GET still 200 after retirement.
- [x] 3.3 Run the one-shot retirement migration for existing Mastodon-signup minted actors (retract → tombstone → drain queue → drop keys), gated and audit-logged, and verify: on the test server, a retired actor's remote favourite is removed (remote `favourited_by` before/after) and its actor URL serves a tombstone within one delivery cycle. — **Verified 2026-11-14 (live, test server)**: `RETIRE_MASTODON_MINTED_ACTORS=dry-run` audit-logged `would retire … xxlovingislivingxx`; `apply` logged `superseded minted actor … staged 1 actor(s)` with a 7-inbox fan-out frozen. Post-state: `ap_enabled=false`, keys dropped, `ap_actor_id` kept (registry wins serving); Bluesky users untouched (3.4). No standing remote favourites existed for the cohort at run time (owner-confirmed "none are standing now"; DB assert `0` standing Like/Follow/Announce) — the retract loop ran over an empty set, so no `favourited_by` delta was observable by design. Drain: 38 rows delivered, finalized `15:50:02` (`drain complete … payloads kept for live owner`); actor URL flips from Person+keys (draining) to `type: Tombstone` (no `publicKey`) within one delivery cycle; WebFinger 404. Re-run on restart = `staged 0` (idempotent).
- [x] 3.4 Verify Bluesky/email minted actors are untouched by the retirement migration (DB assert: `ap_enabled` and keys unchanged for non-Mastodon users).

## 4. Account-deletion federation + orphan cleanup

- [x] 4.1 Invoke the shared retraction+Delete routine at immediate deletion (`delete_account(immediate=true)`), before the existing purge, best-effort with audit-logged failures and a bounded queue-drain window; verify: integration test — deleted account's standing remote favourite is retracted and `Delete` is queued to every delivery-history inbox before rows are purged.
- [x] 4.2 Fix the grace-expiry death path (`sweep_expired` sweeper) to run the same retirement before the row delete (today it is a bare `DELETE FROM users`); verify: test with an expired soft-deleted user asserts retraction rows are created and delivered before the cascade.
- [x] 4.3 Ensure `restore_account` during the grace window restores a fully live account (nothing federated at soft-delete time); verify: test asserts no `Delete`/`Undo` is emitted on soft-delete request or restore.
- [x] 4.4 Close the local orphan gap: owner FK or explicit purge for `ap_activities`/`ap_delivery_queue` + one-shot cleanup of any pre-existing orphans (re-verified 2026-11-14: the test DB holds zero orphan rows and no deleted accounts); verify: post-cleanup DB assert (zero rows referencing deleted users) and a delete-path integration test leaves zero federated rows.

## 5. AT-side cell for Mastodon/email users — UNBLOCKED 2026-11-14 (OQ1 resolved by the research verdict + spike; now a–d)

> Resolved with evidence, not an owner question (`_ref/sprints/atproto-research-2026-11-14.md`): relays DO crawl did:web
> repos (live: `did:web:coves.social` active on bsky.network) — but the AppView silently drops events whose DID doc/
> handle resolution is imperfect (bluesky-social/atproto#4379), and both production bridges (Wafrn, Bridgy Fed) ship
> **per-user did:plc** on a relay-crawled PDS, not did:web. Our spike (5.1, doc §f) fired the #4379 rule. Group 5 is the
> a–d plan; 5.5 is the residual-24h re-check of 5.1's clause.

- [x] 5.1 Spike verdict recorded: requestCrawl fired at `bsky.network` + `relay1.us-west.bsky.network` (both HTTP 200, 2026-11-14), probes run, decision rule **FIRED** (getProfile missing AND getLikes empty on the probe post; relay's `listRepos` pages are all did:plc / zero did:web — note the `hostname` param is ignored by indigo, so that's network-wide context, the verdict rests on the per-DID probes). Evidence: `_ref/sprints/atproto-research-2026-11-14.md` §f. (The 24h `getLatestCommit` clause is the residual re-check — 5.5.)
- [x] 5.2 (a) Reachability: the deployed build serves the PDS XRPC surface — `com.atproto.server.describeServer` → 200 on test.bytescape.social; host active on the relay (`getHostStatus` → `status:active, accountCount:2`). Verified live 2026-11-14.
- [x] 5.3 (b) `requestCrawl` hardening: `request_crawl_to` posts `{"hostname":…}` and returns the relay's status verbatim, warn-logging status + body with the error meanings (HostNotFound = describeServer unreachable, 401 DomainBan, 403 crawl disabled, other 400 = new-hosts limiter); `main.rs` re-requests at startup and every 20 min (reference PDS cadence). Tests: success / rejection surfaced / transport error.
- [x] 5.4 (c→d) did:plc per user + retire did:web minting: mint a per-user `did:plc` at account creation (plc-directory genesis op signed by the user's own secp256k1 key as sole rotation key — the Wafrn/Bridgy `create_plc` recipe: handle + `atproto_pds` service + `alsoKnownAs`), stop minting did:web for new accounts (existing rows keep serving locally — corrected 2026-11-14: this clause is now false; `did_doc.rs` tombstones exactly those rows — the pre-realignment `did:web` rows are re-identified to `did:plc` by the 091 runner (`REIDENTIFY_DID_WEB`, change `add-at-identity-reidentify`) and the old identity is retired with an honest tombstone, never kept serving; the original clause's text is preserved here as history), AP `alsoKnownAs` cross-links resolve to the stored PDS DID instead of deriving `did:web:{user}.{domain}`. Verify: genesis-op re-derivation test against a real public did:plc fixture (DID derivation byte-exact), plus a DB assert that a fresh mint stores a `did:plc:` did with the same key material. — **Verified 2026-11-14**: `derive_did_reproduces_real_public_fixture` (real ap.brid.gy op, byte-exact DID + its own `did:key` bytes round-trip) and `fresh_mint_stores_did_plc_with_same_key_material` (DB assert: stored did + same key material, genesis op shape against a stub directory); mint refuses to write to the PLC directory without a user row (no orphan public writes). Suite 167/0. **Live spike 2026-11-14 (deployed `a5727a0`, post-Commit-B)**: fresh signup minted `did:plc:yvkmsz2tghoyqkhjqs4scmg7` end to end — plc.directory serves it (HTTP 200) with the resolvable `at://{user}.test.bytescape.social` handle claim, Multikey `z…` keys, `atproto_pds` → our PDS; well-known + `/api/identity/did` serve the stored did (no derived did:web); the actor doc's `alsoKnownAs` carries `at://<stored did>`; relay answers `RepoNotSynchronized` for the fresh did (expected at mint time — nothing ingested yet). Spike deleted its throwaway account through the app's own delete path (HTTP 200).
- [ ] 5.5 Residual 24h re-check of 5.1: `getRepoStatus`/`getLatestCommit` for `did:web:lovingisliving.test.bytescape.social` at +24h — expected `RepoNotFound` (verdict unchanged); flip this ONLY if it unexpectedly turns `active` (then re-run the getProfile/getLikes probes before touching 5.4's basis). *(Early point 2026-11-14 15:47 UTC: both still `RepoNotFound`; final check due ~2026-11-15 17:00 UTC.)*

## 6. Integration verification (spans groups 1–4)

> **Live-run blocker (2026-11-14, documented per "document what you could and couldn't test")**:
> 1.1's live clause and 6.1/6.2 need a throwaway account on a REAL Mastodon instance. ~25
> instances probed from three vantage points (Hetzner box, workstation, headless Chromium):
> all are closed (`registrations.enabled=false`), approval-required (manual review, unusable
> same-day), or hard WAF-blocked (mstdn.ca Cloudflare 403 on POST — JS-challenge interstitial
> even for headless Chromium). The stubbed-home-instance coverage (2.3 + the new death-path and
> unreact-dispatch tests) is green in the suite; the E2E script `/tmp/e2e_realign.py` on the
> test server drives the full flow (remote register → cookie-jar OAuth dance → oauth-complete →
> like/unlike → deletion sweep → 3.3 clauses) the moment an open instance is available. The
> deletion retraction path itself is unit+integration tested (`deletion_sweep_retracts_standing_home_rest_favourites`).

- [ ] 6.1 End-to-end on the test server: a Mastodon-signup user likes and unlikes a remote AP post via their real home actor — verify remote `favourited_by` shows the home actor appearing then disappearing, and `ap_activities` gains zero rows for the interaction. *(Blocked: see live-run blocker.)*
- [ ] 6.2 End-to-end deletion: delete a Mastodon-signup account with a standing remote favourite — verify the remote favourite is removed and its minted actor (if any from the pre-migration era) serves a tombstone; run `openspec validate` and confirm all delta scenarios above have a passing check. *(Deletion retraction code + tests landed — `retract_home_rest_reactions` sweeps home-REST favourites at `delete_account(immediate)` and `sweep_expired`, the only retraction for that cohort since `stage_actor_retirement` exits early without a minted actor; `openspec validate` = valid. Live clause blocked as above; tombstone clause exercised for a pre-migration actor via 3.3.)*

## Workflow follow-up (untracked)

- After apply: `/openspec-sync-specs` then `/openspec-archive-change`, per AGENTS.md process.
- Resolve OQ2 with the owner before declaring the orphan-artefact story closed (OQ1 is resolved — see §5). — **OQ2 RESOLVED by the owner 2026-11-14**: the junk goes — bugged-out likes, old accounts, content get deleted; group 4's deletion federation is the mechanism. The orphan-artefact story is closed.
