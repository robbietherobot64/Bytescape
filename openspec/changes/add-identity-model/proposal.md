# Proposal — Identity model amendment: protocol signup retention + native migration pathways

## Why

The identity model apportions a minted dual identity (native AT identity + minted AP actor) to
every signup, including users who arrive with an identity of their own. A Bluesky OAuth signup
today ends up with **three** identities: their real `did:plc` (linked), a minted native AT
identity, and a minted AP actor. Audited on test 2026-11-19 (`lovingisliving` QA signup):
the flow minted `did:web:lovingisliving.test.bytescape.social` (re-identified to a per-user
`did:plc`) with its own PDS repo, plus `https://test.bytescape.social/@lovingisliving` whose
`alsoKnownAs` cross-links the real account — a second AT person and a second fediverse person
for one human, violating `One account, one person` even though `identity`'s own scenario
("Bluesky sign-up links to existing DID") already says the existing `did:plc` **is** the AT
identity. Owner decision (binding, 2026-11-19):

> "If you sign up with a bluesky account, you don't need a bluesky account. Just like if you
> sign up with a mastodon account, you don't need a mastodon account. We should enable the
> option to migrate accounts from mastodon or bluesky to a bytescape.social account for either
> actors if they so wish. This would use the established migration pathways for each protocol.
> But the only user apportioned both identities should be those who did not have either in the
> first place."

### Current behavior (as-found, audited 2026-11-19 on test)

- **Mastodon signup** (post-`add-identity-realignment`): retains their home-instance AP actor
  as their ActivityPub identity (via the `linked_accounts` row; no local AP actor) **and**
  receives a minted native AT identity (`did:plc`, the OQ1 verdict of 2026-11-14) with a
  native handle (`{username}.test.bytescape.social` form at mint). Evidence: test user
  `xxlovingislivingxx` (linked `lovingisliving@indieweb.social` + minted
  `did:plc:yjdwwzmeuo7o4c2n3oq7jnzc`).
- **Bluesky signup**: links the real account (`linked_accounts.external_id` = the real
  `did:plc`, OAuth tokens against the real PDS) **and additionally mints** a native AT
  identity — `did:web:{username}.test.bytescape.social` at signup, superseded to a per-user
  `did:plc` by the `REIDENTIFY_DID_WEB` runner — with a full local PDS repo, plus a minted AP
  actor cross-linked to the real DID via `alsoKnownAs`, and `posting_identities` seeded as
  `identity_type='bytescape'` (the minted identity is the posting identity; re-pointed to
  `'linked'` on 2026-11-19 during teardown). Evidence: test
  user `lovingisliving` (linked `did:plc:qqjfb22jzrhijwsuiqjqntdl` = `lovingisliving.bsky.social`
  + minted `did:web:lovingisliving.test.bytescape.social` → `did:plc:qa4nnieqp6k5bf4j7s6mu2i3`
  + minted `https://test.bytescape.social/@lovingisliving`).
- **Email signup**: mints both a native AT identity and an AP actor (unchanged, correct).

### Audit evidence (test DB, 2026-11-19/20)

Full sweep queries in the change's audit trail (`audit/CLEANUP.md`, snapshots
`audit/cleanup-snapshot-*.sql`). Rows keyed to the shadow user
`6b5fc31c-c823-4945-8ede-cdf390e255e8` / actor
`https://test.bytescape.social/@lovingisliving` at audit time:

| Table | Rows | Disposition |
|---|---|---|
| `ap_activities` (authored / object-id matches) | 7 / 19 | deleted (cascade cleanup) |
| `ap_delivery_queue` | 4 | deleted |
| `follows` (`follower_id` / `followed_actor`) | 240 / 3 | deleted |
| `follow_requests` | 14 | kept (account-level) |
| `reactions` | 24 | kept |
| `refresh_tokens` | 547 | kept |
| `subscriptions` | 239 | kept |
| `linked_accounts` | 1 | kept (real Bluesky linkage) |
| `posting_identities` | 1 (`linked`) | kept, re-pointed 2026-11-19 |
| `retired_ap_actors` | 1 | kept as tombstone (`ap/retire.rs`) |
| `ap_inbox_rejections` | 293 | kept (log evidence) |

Post-cleanup verified: `users.ap_actor_id = NULL`, `ap_enabled = f`, shadow
`ap_activities = 0`; real linkage (`linked_accounts`, `appview_did_handle`,
`/.well-known/atproto-did`) untouched and still serving.

## What Changes

- **Protocol signups surface their own identity as their username.** The account's username/
  handle is the identity they arrived with (Bluesky: their handle/`did:plc`; Mastodon: their
  `user@instance` actor), not a minted local handle. **BREAKING** for signup provisioning and
  username resolution.
- **No parallel mint for the protocol they arrived through.** A Bluesky signup gets no minted
  AT identity (they already have one — their real `did:plc` is their AT identity, resolving
  the gap between `identity`'s stated scenario and shipped behavior). A Mastodon signup gets
  no minted AP actor (already true post-realignment).
- **Dual apportioning reserved for email signups.** Only a user with neither identity (email
  sign-up) is apportioned both a minted AT identity and a minted AP actor.
- **Optional native migration via each protocol's established pathway.** A protocol signup MAY
  migrate to a native `bytescape.social` account at will: via AT Protocol account migration
  (PDS move / repo import + handle rebind) or the ActivityPub `Move` (alias redirect,
  followers migrate). Until they migrate, they hold no native identity. This is the only route
  by which a protocol signup acquires a minted identity.
- **Bluesky signups and AP actor minting — OPEN QUESTION (see below).** Provisional model in
  this change: no AP actor for Bluesky signups (they federate on the AT side; fediverse
  presence arrives only via native migration or a later decision).
- Existing accounts that were apportioned both identities (the pre-amendment cohort, e.g. the
  audited `lovingisliving` QA account) are realigned using the established supersession
  machinery (minted-actor retirement, native identity teardown) or their choice of the
  migration pathways.

### Open questions for the owner (explicit, blocking final model)

- **OQ-A — What Mastodon signups LOSE without a minted AT identity.** With no minted
  `did:plc`/native repo, a Mastodon signup has no AT-side presence: no posts in the Bluesky
  atmosphere (firehose/AppView), no AT-native follows/stories, no native handle
  (`{user}.test.bytescape.social`) to hand out — Bytescape's AT surfaces must render them
  from their home actor instead. Confirm this is acceptable, or scope an AT-side bridge for
  this cohort. (Options: accept the loss until native migration; grant AT read-only presence;
  keep minting AT identities for Mastodon signups — which contradicts the decision quote.)
- **OQ-B — AP actor for Bluesky signups: federated reach vs none until migration.** Does a
  Bluesky signup get a (single, clearly-derived) AP actor for fediverse reach — as
  `identity`'s current scenario prescribes (`alsoKnownAs` containing their `at://did:plc`) —
  or no AP identity at all until they opt into native migration? The decision quote ("the only
  user apportioned both identities…") points to none-until-migration; the fediverse-reach
  argument points to a bridged actor. This change assumes none-until-migration.

## Capabilities

### New Capabilities
- `identity/account-migration`: opt-in migration of a protocol signup's identity to a native
  `bytescape.social` account over each protocol's established migration pathway (AT Protocol
  account migration — PDS move/repo import + handle rebind; ActivityPub `Move` — alias
  redirect + follower migration), including post-migration identity guarantees.

### Modified Capabilities
- `identity`: `Dual-protocol account` and `One account, one person` amended — protocol signups
  are single-identity (their own), dual apportioning is email-only, username surfaces the
  arrival identity; affected scenarios rewritten for Bluesky/Mastodon signup paths.
- `signin`: `Three sign-in paths` and `One identity per person across paths` amended — the
  signup paths land on the arrival identity as the account identity/username; no minting on
  protocol paths.

## Impact

- **Provisioning**: `api/auth.rs::signup`, `api/oauth.rs` (Bluesky + Mastodon OAuth signup/
  return paths), `feed::provision_ap_actor`, PDS account/repo issuance (`pds::` createAccount
  path, `pds_accounts` handle form), `posting_identities` seeding, `AP_ACTORS_ENABLED` gating.
- **Resolution/serving**: `users.username` semantics, handle resolution
  (`/.well-known/atproto-did`, WebFinger), `appview_did_handle`, actor-doc `alsoKnownAs`
  rendering, frontend profile/onboarding username surfaces.
- **Migration machinery (new)**: AT Protocol repo import + PLC/`did:plc` handle rebind;
  ActivityPub `Move`/alias (actor doc `alsoKnownAs`, follower migration); interaction with
  `account-lifecycle` deletion and `Retirement of superseded minted actors`.
- **Existing cohort**: accounts already carrying both minted identities need a realignment
  pass (supersession/teardown or migration), mirroring `add-identity-realignment`'s one-shot
  runners; the audited `lovingisliving` QA account was torn down manually on test
  2026-11-19 (AT side + posting re-point) with the AP-side residual rows completed
  2026-11-20 by the owner-authorized cascade cleanup — snapshots in `audit/` — as the
  reference end-state.
- **Not affected**: feed ingestion, follows, import pipeline UI (`import/signup-integration`),
  content models.
