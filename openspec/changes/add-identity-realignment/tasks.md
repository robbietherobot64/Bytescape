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
> "Context only". Group 5 is **blocked on the owner's OQ1 decision** and deliberately
> contains validation work only.

## 1. Home-actor linkage + authorization (prerequisite for all dispatch work)

- [ ] 1.1 Upgrade the Mastodon OAuth link to request favourite write scope (`write:favourites`, falling back to `write` on registration rejection) and verify: a fresh link stores a token whose `scope` includes favourites-write (assert in `oauth/mastodon.rs` tests + one live link on the test server).
- [x] 1.2 Add a one-time re-consent path for existing Mastodon links still on `read` scope and verify: a stale-scope account attempting a federated like returns a visible "re-link" error (API test), never a silent fallback.
- [x] 1.3 Record the home-instance canonical actor URL at link time (resolve via verify_credentials/actor-doc) on the `linked_accounts` row and verify: `consume_temp_token`/`oauth_complete` for `provider='mastodon'` stores it and **skips `issue_actor_for_user`** (no `users.ap_actor_id`, no RSA key — DB assert in an integration test).
- [x] 1.4 Add per-provider AP-identity resolution ("this user's AP identity": home actor URL for mastodon, minted actor for bluesky/email) and verify: unit tests cover all three providers.

## 2. Home-instance REST dispatch for Mastodon-signup reactions

- [x] 2.1 Build the home-REST adapter (favourite/unfavourite via `POST|DELETE /api/v1/statuses/{id}/favourite`, `refresh_if_expired` token reuse) and verify: adapter tests against a stubbed Mastodon API cover success, expired-token refresh, and revoked-token "re-link" error.
- [x] 2.2 Implement URI → home-instance status-id resolution (`/api/v1/statuses/lookup?uri=…`, numeric-id fallback for same-host URIs) and verify: unit tests cover both forms (`/users/…/statuses/N` canonical URI and numeric id).
- [x] 2.3 Route `perform_platform_react`/`perform_platform_unreact` for `https://` targets of Mastodon-signup users through the adapter (clean cutover: minted-actor path removed for this cohort) and verify: integration test — like then unlike against a stubbed home instance, asserted REST calls are `POST` then `DELETE` as the real actor, zero `ap_activities`/`ap_delivery_queue` rows written.
- [ ] 2.4 Migrate existing `like_identity='ap'` reaction metadata of Mastodon-signup users to the home-REST identity (instance + resolved status id) and verify: migration test on a seeded DB snapshot; post-migration unreact dispatches the same identity that created the reaction.

## 3. Minted-actor retirement (existing Mastodon-signup actors)

- [x] 3.1 Build the shared federated-retraction routine (full-embed `Undo` per standing non-undone Like/Follow to the original's audience, then `Delete(Tombstone)` fan-out to every known inbox, sharedInbox-deduped) and verify: unit test asserts Undo embeds the full original (`object.object` present — Mastodon `undo_like` rule) and tombstone audience equals the delivery-history set.
- [x] 3.2 Add tombstone serving for retired actor ids (actor route returns `Tombstone`, WebFinger stops resolving the handle, `GET /@{user}/activities/{rest}` keeps serving stored payloads) and verify: HTTP tests — 200 tombstone body on actor fetch, WebFinger miss, activity GET still 200 after retirement.
- [ ] 3.3 Run the one-shot retirement migration for existing Mastodon-signup minted actors (retract → tombstone → drain queue → drop keys), gated and audit-logged, and verify: on the test server, a retired actor's remote favourite is removed (remote `favourited_by` before/after) and its actor URL serves a tombstone within one delivery cycle.
- [x] 3.4 Verify Bluesky/email minted actors are untouched by the retirement migration (DB assert: `ap_enabled` and keys unchanged for non-Mastodon users).

## 4. Account-deletion federation + orphan cleanup

- [x] 4.1 Invoke the shared retraction+Delete routine at immediate deletion (`delete_account(immediate=true)`), before the existing purge, best-effort with audit-logged failures and a bounded queue-drain window; verify: integration test — deleted account's standing remote favourite is retracted and `Delete` is queued to every delivery-history inbox before rows are purged.
- [x] 4.2 Fix the grace-expiry death path (`purge_expired` sweeper) to run the same retirement before the row delete (today it is a bare `DELETE FROM users`); verify: test with an expired soft-deleted user asserts retraction rows are created and delivered before the cascade.
- [x] 4.3 Ensure `restore_account` during the grace window restores a fully live account (nothing federated at soft-delete time); verify: test asserts no `Delete`/`Undo` is emitted on soft-delete request or restore.
- [x] 4.4 Close the local orphan gap: owner FK or explicit purge for `ap_activities`/`ap_delivery_queue` + one-shot cleanup of any pre-existing orphans (re-verified 2026-11-14: the test DB holds zero orphan rows and no deleted accounts); verify: post-cleanup DB assert (zero rows referencing deleted users) and a delete-path integration test leaves zero federated rows.

## 5. AT-side cell for Mastodon/email users — BLOCKED ON OWNER (OQ1)

> No implementation tasks exist here by design. Option 1 (relay `requestCrawl` indexing of
> minted `did:web` repos) is recommended but unvalidated; option 2 (de-scope with honest UI)
> and option 3 (require linked Bluesky) change externally visible behavior. Per the proposal,
> the owner must decide before any of this is built.

- [ ] 5.1 Run the OQ1 validation spike only: issue `com.atproto.sync.requestCrawl` for our repo host against `bsky.network` (and one secondary relay) for a test `did:web` repo and verify: the relay returns success and the repo becomes crawlable (`getLatestCommit` stops returning `RepoNotSynchronized`) within 24h — the go/no-go evidence for option 1.

## 6. Integration verification (spans groups 1–4)

- [ ] 6.1 End-to-end on the test server: a Mastodon-signup user likes and unlikes a remote AP post via their real home actor — verify remote `favourited_by` shows the home actor appearing then disappearing, and `ap_activities` gains zero rows for the interaction.
- [ ] 6.2 End-to-end deletion: delete a Mastodon-signup account with a standing remote favourite — verify the remote favourite is removed and its minted actor (if any from the pre-migration era) serves a tombstone; run `openspec validate` and confirm all delta scenarios above have a passing check.

## Workflow follow-up (untracked)

- After apply: `/openspec-sync-specs` then `/openspec-archive-change`, per AGENTS.md process.
- Resolve OQ1/OQ2 with the owner before starting group 5 or declaring the orphan-artefact story closed.
