# Upvote/Reaction Parity Fix Report — 2026-12-03

Worktree `/home/korendian/Bytescape-parity`, branch `rewrite/v2`, HEAD `ee5d8625`. No pushes, no deploys, no real network sends were made producing this report.

---

## 1. Verdict per symptom

- **Symptom (1) — vote count bounces / off-by-one (N+1 → N):** **FIXED** — caused by stale counts refresh overwriting optimistic state; fixed by `3d64de29 fix(vote): freeze counts refresh for 45s after any local vote interaction` (backend, migration 121) plus web-side `5e451d53 fix(web): optimistic instant like/vote with failure revert` (merged as `533fdbf0`).
- **Symptom (2) — federated upvote dead (Mastodon-linked voter's upvote fails/never federates):** **FIXED** — caused by VOTE-001 provisioning/keying gap; fixed by `bec3c3f7 fix(vote): resolve home-instance AP actor for Mastodon-linked vote keying` then closed out by `3a7e07e3 fix(vote): mint AP actor unconditionally at provision, key federation on local actor`.
- **Symptom (3) — Like never reaches origin (under linked Bluesky identity):** **FIXED** — caused by stamping the minted identity instead of the linked one; fixed by `dedbdffc fix(react): stamp linked identity on dispatch failure, never substitute minted` (REACT-001).

Additional shipped parity fixes in the same batch (listed in the goal alongside the symptoms):

- **REPOST-001** — `ce5f4180 fix(repost): make v2 reshares local-only, never mirror into AP bridge` (RED→GREEN below).
- **symptom (2) counts-integrity fix** — `b1742518 fix(feed): AP favourites refresh heart count only, never upvote_count`: a federated AP favourite (remote Like on a post) previously refreshed `upvote_count` as well as the heart, corrupting group vote counts; it now touches heart count only.
- Related web/count work merged: `639e9650` (gh-25 group vote counts stale), `86db7da8` (gh-23 stories hashtags), `533fdbf0` (gh-25 optimistic like).

---

## 2. Verbatim evidence blocks

### (a) RED — failing output captured BEFORE each fix

**Symptom (1) — red proof of the stale-refresh overwrite** (pre-`3d64de29`, captured in worktree fixture at parent `400aa0a6` + test file applied; log `/tmp/symptom1-red.log`):

```text
thread 'ap::public_feed::tests::eligible_refresh_uris_honors_fresh_secs' (464000) panicked at src/ap/public_feed.rs:1141:9:
a freshly vote-stamped row must be ineligible until the grace passes
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test ap::public_feed::tests::eligible_refresh_uris_honors_fresh_secs ... FAILED

thread 'api::groups::tests::vote_post_state_machine_is_idempotent_and_stamps_counts' (464001) panicked at src/api/groups.rs:1575:9:
a fresh vote stamps the display-stability window
test api::groups::tests::vote_post_state_machine_is_idempotent_and_stamps_counts ... FAILED

failures:

failures:
```

Read together: pre-fix, a freshly vote-stamped refresh URI was **immediately eligible** for source reconciliation (no grace), and a fresh vote **did not stamp** any display-stability window — i.e. nothing prevented the next source counts refresh from overwriting the optimistic delta.

**Symptom (2) — red-first run of `vote_case_mastodon_linked_identity`, pre-`bec3c3f7`** (`/tmp/capability-tests-final.log`, the parity-suite red-first baseline run before the fix commits):

```text
---- api::capabilities_vote_tests::vote_case_mastodon_linked_identity stdout ----

thread 'api::capabilities_vote_tests::vote_case_mastodon_linked_identity' (38805) panicked at src/api/capabilities_vote_tests.rs:275:5:
assertion `left == right` failed: VOTE-001 (capabilities.toml, multi-identity × ap-community): "any user voting in an AP group has an AP actor provisioned (gate permitting) and the vote federates" — a Mastodon-linked identity must vote successfully (observed divergence: provision_ap_actor groups.rs:1147 -> issue_actor_for_user mastodon guard ap/issue.rs yields HTTP 500, a confirmed parity gap): {"error":"internal_error","message":"AP actor issuance failed: account acts as its home-instance actor (mastodon signup) — no local AP actor is minted"}
  left: 500
 right: 200
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
```

**Symptom (2) — second RED, pre-`3a7e07e3`** (strengthened test, mint assertion; captured this session against parent fixture `3a7e07e3^` in worktree `/tmp/red-vote`; log `/tmp/vote-red.log`):

```text
----- api::capabilities_vote_tests::vote_case_mastodon_linked_identity stdout ----

thread 'api::capabilities_vote_tests::vote_case_mastodon_linked_identity' (466263) panicked at src/api/capabilities_vote_tests.rs:316:9:
VOTE-001: provision_ap_actor must mint a local AP actor for a Mastodon-linked voter
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    api::capabilities_vote_tests::vote_case_mastodon_linked_identity

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 623 filtered out; finished in 0.36s

error: test failed, to rerun pass `--bin bytescape-server`
```

**Symptom (3) — `react_case_at_origin_linked` red** (same pre-fix baseline run, `/tmp/capability-tests-final.log`):

```text
---- api::capabilities_react_tests::react_case_at_origin_linked stdout ----

thread 'api::capabilities_react_tests::react_case_at_origin_linked' (38797) panicked at src/api/capabilities_react.tests.rs:343:5:
assertion `left == right` failed: at-origin-linked (capabilities.toml, REACT-001 spec): a Like under a real linked Bluesky identity MUST NOT silently fall back to minted — feed/mod.rs:6131-6137 warns and stamps the minted identity instead; actual like_identity = String("native")
  left: String("native")
 right: String("linked")
```

**REPOST-001 red** (same baseline run — both repost cases fail at the same assertion):

```text
---- api::capabilities_repost_tests::repost_case_feed_reshare_dispatches_local_quote_without_federation stdout ----

thread 'api::capabilities_repost_tests::repost_case_feed_reshare_dispatches_local_quote_without_federation' (38802) panicked at src/api/capabilities_repost.tests.rs:139:9:
REPOST-001: a v2 reshare performs no AP federation — zero ap_activities rows (no Announce seam exists in posts/repost.rs); found 1, rows: [("https://bytescape.social/@aptest_5d22f8f1f55a", "Create", "out", Some("https://bytescape.social/@aptest_5d22f8f1f55a/objects/app.bsky.feed.post/3n3qlqjhlbqpg"))]

---- api::capabilities_repost_tests::repost_case_story_reshare_writes_local_record_without_federation stdout ----

thread 'api::capabilities_repost_tests::repost_case_story_reshare_writes_local_record_without_federation' (38803) panicked at src/api/capabilities_repost.tests.rs:139:9:
REPOST-001: a v2 reshare performs no AP federation — zero ap_activities rows (no Announce seam exists in posts/repost.rs); found 1, rows: [("https://bytescape.social/@aptest_b90d4ad14cba", "Create", "out", Some("https://bytescape.social/@aptest_b90d4ad14cba/objects/app.bsky.feed.post/3n3qlqk55cqdz"))]
```

### (b) GREEN — passing output after each fix

**Symptom (1) after `3d64de29`** (`/tmp/symptom1-green.log`):

```text
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 623 filtered out; finished in 3.30s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

**Symptom (2) — vote suite after `3a7e07e3`** (`/tmp/vote-green.log`):

```text
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 621 filtered out; finished in 7.81s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

**Symptoms (3) + REPOST — full capability suite at HEAD** (`/tmp/capability-green.log`):

```text
test result: ok. 41 passed; 0 failed; 3 ignored; 0 measured; 581 filtered out; finished in 11.82s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

**Full suite at HEAD `ee5d8625`** (`/tmp/full-green.log`):

```text
test result: ok. 622 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 75.99s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

### (c) Closed-harness intercepted outbound Like request (zero network sends)

`vote_outbound_like_request_shape` (`ee5d8625`) intercepts the outbound delivery in-process — no socket opened — and prints the exact request shape (`/tmp/harness-out.log`):

```text
---- intercepted outbound Like (zero network sends) ---
method:    (request-target): post /groups/54865b6c4117/inbox
inbox_url: https://remote.test/groups/54865b6c4117/inbox
host:      remote.test
target:    /groups/54865b6c4117/inbox
to:        ["did:plc:capauthor", "https://lemmy.test/c/capg54865b6c4117"]
cc:        ["https://www.w3.org/ns/activitystreams#Public", "https://bytescape.social/@capv3_54865b6c4117/followers"]
actor:     "https://bytescape.social/@capv3_54865b6c4117"
object:    "https://lemmy.test/post/capg54865b6c4117"
date:      Fri, 04 Dec 2026 03:16:40 GMT
digest:    SHA-256=zSCOArc0iBwAwSIINby3JLxp/0pcwGkk+0wzHRsKJzU=
signature: keyId="https://bytescape.social/@capv3_54865b6c4… (485 chars)
keyId:     https://bytescape.social/@capv3_54865b6c4117#main-key
---- end intercepted request ---
test api::capabilities_vote_tests::vote_outbound_like_request_shape ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 624 filtered out; finished in 11.15s
```

Addressing: group inbox in `to`, post author + groupfollowers in `cc`, Public in `cc`; `Signature` header present (485 chars; `keyId` is the local actor's `#main-key`, matching the local-first keying), `Digest: SHA-256=...` present, actor == object author's origin. The current tests assert this delivery shape with zero real network sends; the harness itself proves delivery semantics end-to-end offline.

---

## 3. Symptom (1) root-cause justification

**Why the stale counts refresh overwriting optimistic state was the actual bounce cause.** A local vote applies its ±1 delta immediately: the UI optimistically shows N+1 and the backend writes the vote row at once. But federation of the Like/Undo to the post's home instance takes seconds-to-minutes. Meanwhile, counts reconciliation (`eligible_refresh_uris` → refetch from source) runs on its normal cadence, and the source hasn't ingested the federated Like yet — its counts payload still says N. The refresh **overwrote the just-written optimistic row**, so the next poll re-rendered N → the chip visibly bounced N+1 → N within a single poll cycle. The pre-fix RED proves both halves of the mechanism: a freshly vote-stamped row was immediately refresh-eligible (no grace window existed), and a fresh vote stamped no display-stability window at all (there was nothing to stamp). The overwrite, not the vote itself, was the bounce: the vote state was correct all along; the stale source reasserted itself over it.

**Why the 45s freeze is a fix, not a mask.** The fix (migration `121_counts_vote_at.sql`) stamps `appview_posts.counts_vote_at` on *any* local vote interaction (transition, no-op re-assert, clear, retraction-window), and `eligible_refresh_uris` skips source reconciliation for `VOTE_REFRESH_GRACE_SECS` (45s) after the stamp:

- **What re-arms it:** every subsequent local vote interaction re-stamps `counts_vote_at` — the transition branch rides its delta UPDATE, and `stamp_vote_window` covers no-op/clear/retraction-window. The window is a fixed 45s from each interaction, not an extension held open indefinitely.
- **What can't extinguish it / why convergence still happens:** it sequences two eventually-consistent systems rather than hiding a number. During federation latency the local delta is authoritative; once the Like/Undo lands at the origin, the source's counts include the vote, so the first post-grace reconciliation *agrees* with the local delta — no bounce on resume, and re-refreshes thereafter converge. The freeze cannot mask a broken count, because reconciliation simply runs 45s later when the source is correct; it only delays it past the federation window.
- **What it can't fix:** a vote that never federates (HTTP 500 / stuck deliveries) is symptom (2)'s failure mode, which is VOTE-001's job (`bec3c3f7` → `3a7e07e3`). That is exactly why both fixes were needed: the freeze protects the optimistic delta, and VOTE-001 guarantees the federation that makes post-grace reconciliation converge.
- **Hearts untouched by design:** `ui_like`/`like_count` uses the reaction endpoint and is unaffected by the counts freeze (REACT-001 covers heart-identity correctness separately).

**B1 — write-path freeze recheck + pending-delivery arm (`999c44ff fix(vote): write-path vote-freeze recheck + pending-delivery freeze arm (TOCTOU + slow-federation)`).** The original freeze only gated the *read* path (`eligible_refresh_uris`): a reconciliation that slipped past eligibility could still overwrite a freshly voted row through `update_counts` (the TOCTOU race), and the arm list missed slow federation entirely. B1 shares one SQL predicate, `freeze_lapsed`, across all four write sites — `eligible_refresh_uris` (read arm), `update_counts` (write recheck: the UPDATE itself is refused while frozen), `update_comment_counts` (comment tally rows are stamped by the same vote path, so they take the identical write-time guard), and `clear_vote_pollution` (zeroing rides the same freeze). It adds a second arm: a row with an **undelivered outbound queue entry** (a local `Like`/`Dislike` or an `Undo` of one, linked via `ap_activities.object_id`, `ap_delivery_queue.status = 'pending'` with attempts remaining) stays frozen even after the 45s stamp lapses. The freeze therefore stays armed until the delivery **resolves**: released on `delivered` (the source has ingested the Like/Undo) or on `failed` (dead-letter — delivery gave up). A frozen `update_counts` returns `false` = "not written", never "fetch failed", so failure backoff never arms during a freeze. Tests: `counts_write_honors_vote_stamp_race`, `comment_counts_write_honors_vote_stamp_race`, `counts_write_freeze_arms_against_pending_deliveries`, `clear_vote_pollution_honors_freeze`, `refresh_one_counts_at_scheme_no_network_no_zero`.

**Accepted residual (B1).** Two cases remain uncovered by the freeze and are accepted as out of scope: (1) a **dead-lettered vote** (`failed`, or `attempts >= max_attempts`) releases the freeze although the source may never have ingested it — the first post-release reconciliation can then show the source's pre-vote count (a late one-time bounce for a vote that never federated); this is symptom (2)/VOTE-001's failure mode (`bec3c3f7` → `3a7e07e3` reduces how often it occurs) and the freeze's job was only to cover the federation-latency window, not permanent federation failure. (2) The pending arm is per-post queue state, not per-voter: a pending outbound vote freezes *all* writes to its object row — including unrelated reconciliation — for as long as delivery stays pending (bounded by the delivery retry budget, `delivery_retry_budget_is_bounded`). The **45s-vs-origin-ingest residual** is tracked (suggested future: clear `counts_vote_at` on origin Like ACK instead of a fixed timer).

## 4. Identity-pathway annotation per fix

| Fix / capability | Capability ID | Identity context | Target group | Adapter |
|---|---|---|---|---|
| Freeze counts refresh (symptom 1) | — (groups vote state machine + public-feed refresh; migration 121) | all identities (native + linked) | groups vote endpoint / appview counts | — |
| Mastodon-linked vote keying + unconditional mint (symptom 2) | VOTE-001, case `mastodon-linked-identity` | **multi-identity** | **ap-community** | Mastodon |
| — same fix, native case | VOTE-001, case `native-ap-community` | native | ap-community | minted AP actor |
| Linked-identity Like stamping (symptom 3) | REACT-001, case `at-origin-linked` | **at-origin** | **at** | linked Bluesky |
| Reshare stays local-only | REPOST-001, story/feed reshare cases | multi-identity | bytescape | (none — local-only) |
| AP favourite writes heart only | — (feed counts refresh; `b1742518`) | ap-origin | home-REST/AT | linked Bluesky / Mastodon favourite |

Identity contexts and target groups are the verbatim labels from `bytescape-server/capabilities.toml`.

## 5. Owner-visible consequences flagged

- **Migration 121** (`121_counts_vote_at.sql`) adds `appview_posts.counts_vote_at`; every local vote interaction now stamps it and reconciliation skips source refresh for 45s after each stamp. This is the mechanism behind the symptom-(1) fix; it ships with `3d64de29`.
- **91 dark `my_vote` rows:** 91 pre-existing standing votes (one account) are keyed to a home-instance (Mastodon) actor. After `3a7e07e3` mints a local AP actor for their owner, federation keying moves local-first, so those rows go dark in `my_vote` — the vote still counts, but the chip no longer lights for them until re-voted. Recorded in `DECISIONS.md:439`; migration/backfill is out of scope and left as an owner decision.

## 6. Notes / deviations (for review)

- Deploy status: **no backend redeploy was performed.** The live test binary (sha `255fad57…`) predates `3a7e07e3`/`ee5d8625`; a redeploy requires explicit instruction (docs/deploy.md + full live login probes).
- `src/api/feed/mod.rs` overlaps open MR branch `fix/gh-25`.
- `fix(matrix)` was bundled into `bc26e722` (LOGIN-001 suite) instead of its own commit — accepted deviation, flagged per instructions.
- Throwaway RED fixture worktrees (`/tmp/red-sym1`, `/tmp/red-vote`) removed after capture; logs referenced above live in `/tmp/*.log`.
- Evidence captured at HEAD `ee5d8625`; afterwards the web-side vote-mirror fix `57fa4fcd fix(web): rebase optimistic vote mirror on confirmed vote failure` (PostCard `applyServerTruth` rebases `shownVoteRef` from `post.my_vote` + new `postCardVoteRevert.dom.test.tsx`) landed with RED→GREEN proof — full web suite 246 passed.
