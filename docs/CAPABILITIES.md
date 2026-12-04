# Bytescape Capability Index

Authoritative capability index (DECISIONS.md:434). The machine-readable twin
is [`capabilities.toml`](../bytescape-server/capabilities.toml); the drift-guard test in
`bytescape-server/src/api/capabilities_react.tests.rs` fails if a capability
ID appears in one and not the other.

Annotation standard: AGENTS.md (`/home/korendian/Bytescape/AGENTS.md:156-166`).
Every capability statement here names its **capability ID**, **identity
context**, and **target group**; anything not yet evidenced says
"undetermined" rather than being omitted.

## Parity invariant

For every capability below, the semantic state Bytescape records (DB rows,
outbound activity structure, acting identity, inbound landing rows) must be
identical regardless of which identity context or adapter carried the
request. Tests assert semantic state — never an adapter's own success
response. Where current code diverges from this contract, the suite failure
**is** the confirmed parity gap; assertions are not weakened to match it.

## Definitions

- **Capability ID** — `<VERB>-NNN`, unique, uppercase, zero-padded. Listed in
  the index table below and as `[[capability]]` ids in `capabilities.toml`.
- **Identity contexts** — the identity a request acts as:
  - `native` — Bytescape-native user (email signup; minted Bytescape PDS DID
    or minted AP actor, no linked accounts required).
  - `at-origin` — identity originates in AT Protocol (linked Bluesky
    account; actions act as that linked account).
  - `ap-origin` — identity originates in ActivityPub (linked Mastodon
    account; actions act as the linked account, e.g. via home-REST).
  - `multi-identity` — user has (or may be provisioned with) identities in
    more than one context; the capability's contract states which wins.
- **Target groups** — where the action lands:
  - `bytescape` — local Bytescape rows only (no federation).
  - `at` — AT Protocol network (Bytescape PDS or external Bluesky PDS).
  - `ap-social` — AP social platforms (adapter: Mastodon).
  - `ap-community` — AP community platforms (adapters: Lemmy, PieFed).

## Capability index

| Capability | Name | Identity contexts | Target groups | Evidence |
|---|---|---|---|---|
| IMPORT-001 | Mastodon archive import | native | bytescape | `src/api/import_mastodon.rs:922` |
| POST-001 | Composer post identity selection | native, at-origin | at, bytescape | `src/api/posts/create.rs:108` |
| REACT-001 | Post reaction across identity contexts | native, at-origin, ap-origin, multi-identity | at, ap-social, bytescape | `src/api/feed/mod.rs:6087` |
| VOTE-001 | Group vote federation | multi-identity | ap-community | `src/api/groups.rs:1139` |
| FOLLOW-001 | Follow adapter dispatch | native, at-origin, ap-origin | at, ap-social, ap-community | `src/api/follow.rs:105` |
| COMMENT-001 | Reply federation | multi-identity | bytescape | `src/api/feed/mod.rs:5375` |
| REPOST-001 | Repost federation | multi-identity | bytescape | `src/api/posts/repost.rs:114` |
| LOGIN-001 | Login & signup parity | native | at, ap-social, bytescape | `src/api/auth.rs:336` |
| TRANSPORT-001 | Outbound transport + provider wire contracts | native, at-origin, ap-origin | at, ap-social | `src/ap/delivery.rs:158` |
| SMOKE-001 | External smoke (designed, env-gated, NOT run) | native | at, ap-social | `src/capabilities/smoke.tests.rs` (Phase D branch) |

## Capability contracts

### IMPORT-001 — Mastodon archive import
- **Contexts**: `native` × `bytescape`.
- **Contract**: an uploaded archive is re-materialized as local posts for
  the importing user; the import step itself performs no federation —
  `posts.is_imported = true` tied to a completed `import_sessions` row, the
  archive owner identity stored, zero `ap_activities` /
  `ap_delivery_queue` rows (parse phase is ZIP-only, no network —
  `import_mastodon.rs:936`).
- **Suite**: `src/api/capabilities_import.tests.rs`
  (`test_module = "capabilities_import_tests"`, one case, drift guard);
  route `POST /api/import/mastodon` (`import_mastodon.rs:1068` →
  `import_mastodon_archive` `:1090`), core `import_mastodon_archive_from_path`
  (`:922`).
- **Evidence**: `src/api/import_mastodon.rs:922` (core),
  `:1069` (route), `:1090` (handler).

### POST-001 — Composer post identity selection
- **Contexts**: `native` × `at`/`bytescape`; `at-origin` × `at`.
- **Suite**: `src/api/capabilities_post.tests.rs`
  (`test_module = "capabilities_post_tests"`, three cases, drift guard).
- **Identity selection**: `posting_identities` decides the pathway —
  AT identity with `identity_type = "bytescape"` → local PDS write
  (`create.rs:114-116`); `identity_type = "linked"` and platforms include
  bluesky → external PDS write via the linked account's OAuth+DPoP token
  (`create.rs:189-197`); no `pds_accounts` row on the native path → stored
  locally **with** a warn, never reported as federated (`create.rs:116-143`).
- **Contract**: the response's reported pathway matches the row actually
  written; no silent substitution between linked and minted.
  - `native × at, pds-create-record`: the post lands as a PDS record —
    `posts.ap_object_id` carries the `at://` URI written by
    `create_record_internal` (`create.rs:138-145`), not a silent local-only
    fallback; `cross_posts`/`errors` empty for an unrequested platform.
  - `at-origin × at, linked-bluesky`: both the linked branch
    (`create.rs:189-197`) and the cross-post tail (`create.rs:284-345`)
    dispatch `createRecord` through the linked account's OAuth+DPoP token
    (two external writes); `cross_posts` reports `ok:true` with the
    external `at://` URI and the Bytescape PDS write is skipped —
    `posts.ap_object_id` stays NULL.
  - `native × bytescape, no pds row`: stored locally with a warn
    (`create.rs:153-160`) — never reported as federated: no record
    association, no `cross_posts` entries, no errors claiming a platform
    post, zero AP rows (AP federation delivery was removed from create).

### REACT-001 — Post reaction (like/unlike)
- **Contexts**: all four × `at`/`ap-social`/`bytescape`. Cases are the five
  `[[capability.case]]` entries keyed `native-bytescape-at`,
  `native-bytescape-ap`, `at-origin-linked`, `ap-origin-home-rest`,
  `negative-local-only` in `capabilities.toml`.
- **Identity selection** (`perform_platform_react`, `feed/mod.rs:6087-6167`):
  - negative emoji (`NEGATIVE_REACTIONS`, `:5573`) → local-only, no
    platform call (`:6098-6101`);
  - AP target + linked Mastodon → home-REST favourite first
    (`:6104-6110`), else `provision_ap_actor` + `bridge::ui_like` →
    `like_identity="ap"` (`:6114-6118`);
  - AT target → CID resolution (`:6120-6126`), linked Bluesky first
    (`:6129-6130`), else minted native (`:6138-6160`).
- **Retry/undo rules**: undo dispatches on the stamped `like_identity`
  (`perform_platform_unreact`, `:6176-6262`); home-REST undo reuses the
  stored numeric `home_status_id` before re-resolving; AP minted rows with
  no enabled actor report "not federated" rather than erroring.
- **Contract vs. current behavior**: contract-conforming (green). The
  linked-Bluesky AT path no longer substitutes a minted identity on
  dispatch failure: a failed `like_post` keeps the reaction local-only and
  stamps `like_identity="linked"` for the selected identity
  (`feed/mod.rs:6131-6137`), so identity-substitution stays forbidden and
  the `at-origin-linked` case asserts `like_identity="linked"` against
  observed behavior.
- **Reaction lexicon note**: REACT-001 AT-target reactions are not
  expressible on AT until a ratified lexicon exists. Tracked candidate =
  `community.lexicon.interaction.reaction` (Atmosphere discourse topic
  1467, draft 2026-11; prior art: Tangled `org.tangled.feed.reaction`
  Unicode enum, `community.lexicon.interaction.like`). **Change rule**:
  when a reaction lexicon is ratified, add AT reaction targets for it.

### VOTE-001 — Group vote federation
- **Contexts**: `multi-identity` × `ap-community` (Mastodon/Lemmy/PieFed).
- **Contract**: `vote_post` provisions the AP actor unconditionally
  (`groups.rs:1147`) before federating, so any identity context votes as
  the AP identity on the AP target; the vote state machine's idempotency
  and count stamps hold across contexts.
- **Contract vs. current behavior**: contract-conforming (green).
  `provision_ap_actor` (`feed/mod.rs`) mints unconditionally through the
  guard-bypassing `issue_actor_for_provision` (`ap/issue.rs`), so the
  Mastodon-linked identity gets a local AP actor at vote time and its
  Like federates under that verifiable local identity; `actor_for_user`
  (`ap/bridge.rs`) prefers the minted local actor (home-actor fallback
  only for pre-provision legacy rows), so `ui_vote_state` keys standing
  votes on the same identity the Like was stored under. The
  `mastodon-linked-identity` case asserts 200 + `my_vote` + a stored Like
  authored by the minted local actor.

### LOGIN-001 — Login & signup parity
- **Contexts**: `native` × `bytescape` (Matrix login, email login,
  invite-gated signup); `native` × `ap-social` (Mastodon OAuth start);
  `native` × `at` (Bluesky OAuth signup).
- **Contract**: all five login surfaces enforce their contract statuses —
  Matrix `/_matrix/client/v3/login` accepts only `org.matrix.login.jwt`
  (400 otherwise) and maps missing/invalid tokens to 401 (`matrix.rs:44-84`);
  email `POST /api/auth/login` is an indistinguishable 401 for unknown
  email vs. bad password (`auth.rs:519-616`); with `require_invite_code` on,
  `POST /api/auth/signup` gates before any account creation — missing code
  400 "Invite code required", invalid/expired 400 "Invalid or expired invite
  code", valid code consumed and 200 `status: active` with tokens
  (`auth.rs:336-409`); `POST /api/auth/mastodon/start` rejects a
  non-normalizable instance with 400 and maps an unreachable instance's
  app-registration failure to 502 `oauth_upstream_error` with a clean
  actionable message — transient transport/5xx failures retried with
  bounded backoff, 429 answered with an honest wait-a-minute message, no
  request internals or OAuth mapping keywords in any message
  (`oauth.rs:866-899`, retry helper `oauth/mastodon.rs:185-289`);
  `POST /api/auth/oauth-signup/bluesky` applies the
  same invite gate and maps an unreachable PAR endpoint to 502
  `oauth_upstream_error` naming "Bluesky PAR failed"
  (`oauth.rs:575-636`, error mapping `error.rs:54-63`).
- **Suite**: `capabilities_login_tests`
  (`src/api/capabilities_login_tests.rs`), route oneshot over the real
  auth/oauth/matrix routers; the Mastodon and Bluesky upstream-failure
  cases are deterministic offline (closed-loopback instance via the
  `BYTESCAPE_MASTODON_APPS_BASE` seam / `BYTESCAPE_
  BLUESKY_PAR_BASE` env seam), no network in CI.

### FOLLOW-001 — Follow adapter dispatch
- **Contexts**: `at-origin` × `at`; `ap-origin` × `ap-social`; `native` ×
  `ap-community`; plus `local` targets (LocalRow).
- **Identity selection** (`pick_adapter`, `follow.rs:105-111`): linked
  Bluesky → `AtCreateRecord`; linked Mastodon → `ApHomeRest`; AP target
  without link → `ApMinted`; AT target without link → hard `NotFound`
  ("No Bluesky account linked") — never a silent minted substitute.
- **Undo**: unfollow mirrors the same adapter (`follow.rs:404-416`).
- **Suite**: `capabilities_follow_tests`
  (`src/api/capabilities_follow_tests.rs`), route `POST /api/feed/follow`
  (`feed/mod.rs:648` → `feed_follow` `feed/mod.rs:6311` →
  `api::follow::follow`), asserted level: route oneshot.
- **Contract vs. current behavior**:
  - AT target, no link → 404 `NotFound` naming the missing link, zero rows
    of any type — matches spec (green).
  - AP target, no link → `ApMinted` — minted AP actor's Follow is enqueued
    for delivery — matches spec (green).
  - AP target, linked Mastodon → `ApHomeRest` — lookup + follow run against
    the linked home instance (`follow.rs:108`), row records
    `mastodon_import` — matches spec (green).
  - AT target, linked Bluesky → `AtCreateRecord`: spec expects 200 + a
    `bluesky_import` row — matches spec (green). The former gap was
    seam-blocked: `resolve_handle` (`src/oauth/bluesky.rs:1884`)
    hardcoded `https://api.bsky.app` with no offline seam and
    `follow.rs:261-263` mapped the connection failure to HTTP 500. The
    base now reads the `BYTESCAPE_BLUESKY_RESOLVE_BASE` seam
    (production default unchanged) and the case serves both outbound hops
    from a loopback stub, asserting the spec-expected 200 strictly offline.

### COMMENT-001 — Reply federation
- **Contexts**: `multi-identity` × `bytescape`.
- **Suite**: `src/api/capabilities_comment_tests.rs`
  (`test_module = "capabilities_comment_tests"`, four cases, drift guard).
- **Dispatch**: route `POST /api/feed/comments` → `create_reply`
  (`feed/mod.rs:5375`), `CreateReplyReq { content, post_id, source, ... }`
  (`feed/mod.rs:5371-5372`).
- **Contract**: a reply federates under the same identity-selection rules
  as POST-001 — no silent minted substitute, no silent local-only success
  claimed as federated:
  - AP target → dispatched through `create_reply`: local reply row written,
    `comment_count` incremented (migration `097_ap_groups.sql:46`),
    an `ap_activities` Create row enqueued for delivery.
  - AT story target (`at://…/app.bsky.feed.post/…`, `source="story"`) →
    local reply written without federation: `appview_posts.reply_parent`
    records the parent, zero AP rows.
  - `source="bluesky"` with NO linked Bluesky account → hard `NotFound`
    "No Bluesky account linked" (`feed/mod.rs:5468-5469`) before any
    network — never a silent minted substitute.
  - Unsupported `source` → `BadRequest` "Unsupported source: X"
    (`feed/mod.rs:5562-5565`), rejected before dispatch.

### REPOST-001 — Repost federation
- **Contexts**: `multi-identity` × `bytescape`.
- **Contract**: a repost dispatches through `repost_handler`
  (`posts/repost.rs:114`) as a **local-only** quote reshare under the user's
  native AT identity: `at://` story target → `message = "Story reshared"` +
  a new `appview_posts` row + original `repost_count` bump; `https://` feed
  target → `reshare_appview_original` (`:37`), `message = "Reshared"` with
  the same local observables. v2 reshares have **no federation**: the handler
  contains no AP Announce/Boost outbound seam — documented product gap, not a
  dispatch. The reshare's own quote-post record write is local-only: the
  federate flag gates `ap::bridge::after_write`, so no generic outbound
  `Create` mirrors from a reshare (no `Announce` is ever produced).
- **Suite**: `src/api/capabilities_repost.tests.rs`
  (`test_module = "capabilities_repost_tests"`, two cases, drift guard).
- **Evidence**: `src/api/posts/repost.rs:114` (handler),
  `:37` (feed reshare), route `posts/mod.rs:26`.

### TRANSPORT-001 — Outbound transport + provider wire contracts
- **Contexts**: `native` × `ap-social`/`at`; `at-origin` × `at`;
  `ap-origin` × `ap-social`.
- **Contract**: every outbound seam shapes a contract-conforming wire
  request (spec-expected behavior; no live remote call is asserted — all
  three suites run against local stubs or a recorded sender):
  - **AP delivery** (`ap-outbound-delivery-signed`, suite
    `capabilities_ap_outbound_tests` on the Phase D branch): the delivery
    worker (`ap/delivery.rs:158`) posts the queued activity verbatim —
    host/path derived from the inbox URL, `Digest` over the exact body,
    `Signature` keyId `<actor>#main-key` verifying under the actor's
    published key, queue row records `delivered`.
  - **AT crawl ping** (`at-outbound-crawl-ping`, suite
    `capabilities_at_outbound_tests`): `request_crawl_to`
    (`pds/account.rs:19`) POSTs `/xrpc/com.atproto.sync.requestCrawl`
    naming the local hostname; relay answers 200.
  - **AT linked write** (`at-outbound-linked-create-record`, suite
    `capabilities_at_outbound_tests`): `BlueskyApiClient::create_record`
    (`oauth/bluesky.rs:1194`) POSTs `/xrpc/com.atproto.repo.createRecord`
    DPoP-bound with `repo` = linked DID and collection
    `app.bsky.feed.post`; the PDS's AT URI is returned to the caller.
  - **Mastodon provider contracts** (`mastodon-favourite-contract`,
    `mastodon-lookup-contract`, `mastodon-resolve-contract`, suite
    `capabilities_provider_contract_tests`): favourite dispatches
    `POST /api/v1/statuses/{id}/favourite` Bearer-authenticated and
    reports the home instance's favourited state;
    lookup dispatches `GET /api/v1/statuses/lookup?uri=…` with the remote
    URI query-encoded and returns the home-local id; resolve tries lookup
    first and falls back to `GET /api/v2/search?q=…&resolve=true` on 404,
    in that order, without loose-match guessing.
- **Suites**: `src/capabilities/{ap_outbound,at_outbound,provider_contract}.tests.rs`
  (`test_module` per case, six cases, Phase D branch; the suites mount at
  `src/capabilities/mod.rs` so each module path's last segment equals its
  `test_module`).
- **Evidence**: `src/ap/delivery.rs:158`, `src/pds/account.rs:19`,
  `src/oauth/bluesky.rs:1194`, `src/oauth/mastodon.rs:546,657,733`.

### SMOKE-001 — External smoke (designed, env-gated, NOT run)
- **Contexts**: `native` × `at`/`ap-social`.
- **Contract**: env-gated live checks against real external endpoints,
  designed but **not exercised** in the Phase D baseline
  (`docs/limitations.md` on the Phase D branch): every case is
  `#[ignore]`, an absent env var prints a visible `SMOKE <key>: NOT-RUN`
  sentinel and returns early — never a silent pass — and a
  contract-conforming endpoint prints `SMOKE <key>: PASS`, which
  `parity_report --smoke-log` consumes (anything else stays NOT-RUN/FAIL
  in the report, never pass):
  - `smoke-mastodon-instance`: `GET /api/v2/instance` (needs
    `BYTESCAPE_SMOKE_MASTODON_BASE`) reports a version.
  - `smoke-bluesky-describe-server`: `GET /xrpc/com.atproto.server.describeServer`
    (needs `BYTESCAPE_SMOKE_BSKY_PDS`) returns a server description object.
  - `smoke-ap-actor-document`: the AP actor document (needs
    `BYTESCAPE_SMOKE_AP_ACTOR_URL`) fetches 2xx under the activity
    `Accept` header and carries an id.
- **Suite**: `src/capabilities/smoke.tests.rs`
  (`test_module = "capabilities_smoke_tests"`, three cases, Phase D
  branch); each case's `skip_reason` in `capabilities.toml` names its
  env var — the per-case source of what is not yet covered.
- **Evidence**: `src/capabilities/smoke.tests.rs`, `docs/limitations.md`
  (Phase D branch; `src/capabilities/` does not exist on
  `rewrite/parity-c` until the branches merge).

## Change rules

1. Manifest and this index move together: add/edit a `[[capability]]` or
   case in `capabilities.toml` and the matching row/contract here in the
   same change; the drift-guard test enforces ID bidirectional coverage.
2. Evidence is `file:line` from **this worktree only** (branch `rewrite/v2`);
   paths are relative to `bytescape-server/` (the crate root), regardless of
   this document's own location under repo-root `docs/`;
   line numbers from other branches must be re-located before citing, and
   unverifiable claims are marked `[INFERENCE]`.
3. `expectation` fields state spec-expected behavior, never observed
   behavior. A suite failure against a correct expectation is reported as a
   confirmed parity gap — assertions are never weakened to match code.
4. Cases with `test_module = ""` must carry a `skip_reason` naming the
   phase and the undetermined piece; "undetermined" is preferred over
   omission.

## Phase D limitations pointer

Scope limits, unverifiable findings, and open questions for this baseline
are tracked in the Phase D limitations document (pending — see the Phase D
plan); until it exists, `skip_reason` fields in `capabilities.toml` are the
per-case source of what is not yet covered.
