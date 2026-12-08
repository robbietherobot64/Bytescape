# Proposal — Identity model: two identity slots (Linked or Native), replacement, migration, multi-account

## Why

One person should be one account with exactly one identity per network — no shadow
identities, no empty networks. Earlier drafts of this change proposed that anyone who
arrives with their own identity gets *nothing* minted at all, and two questions were left
open. The owner's final model (clarified 2026-11-21) replaces that with a simpler rule: every
account has two identity slots and both are always filled.

## The final model (owner decision, 2026-11-21)

Every Bytescape account has exactly two identity slots: one for the **AT network** (the
Bluesky/atproto side) and one for the **ActivityPub network** (the fediverse side). Each
slot is always filled by exactly one identity, which is either:

- **Linked** — the person's own existing identity on that network, connected to Bytescape
  through that network's OAuth sign-in; or
- **Native** — an identity Bytescape creates for them on the bytescape host (a `did:plc`
  with a repo on the Bytescape PDS for the AT side; a `@…@bytescape` actor for the fediverse
  side).

No account ever holds more than one identity per slot, and no account ever has an empty
slot.

### Which slot gets what, by sign-up path

| Sign-up path | AT slot | ActivityPub slot |
|---|---|---|
| Bluesky OAuth | **Linked** — their real `did:plc`/handle | **Native** — fediverse actor minted on the bytescape host |
| Mastodon OAuth | **Native** — `did:plc` + repo on the Bytescape PDS | **Linked** — their home-instance actor |
| Any other fediverse OAuth (e.g. Pixelfed) | **Native** | **Linked** — their instance actor |
| Email + password | **Native** | **Native** (unchanged) |

A Bluesky sign-up therefore no longer gets a *third*, extra identity: the native AT
identity that today's code also mints is removed (their linked `did:plc` is the AT slot),
while the native fediverse actor it already mints stays — it fills the AP slot. A Mastodon
sign-up keeps exactly what shipped after the 2026-11-14 realignment plus the native AT
identity the earlier draft of this change would have removed: linked home-instance actor
+ native `did:plc`. Email sign-ups are untouched.

### Replacement (same network only)

A **Linked** identity can be swapped for a different identity **on the same network**: the
new identity fills the same slot, so no extra identities ever accumulate (one link per
network remains the rule). Unlinking revokes Bytescape's stored OAuth authorization for the
old identity. Replacement must not destroy account content — today's unlink path deletes
imported follows/subscriptions, which the design records as something the replacement flow
must handle (see design.md).

### Migration (preserved from the earlier draft)

A person who arrived **Linked** may migrate their *own* identity to become native at any
time, using each network's established migration pathway:

- **AT Protocol account migration**: repo moves to the Bytescape PDS, same `did:plc`
  (every existing `at://` reference keeps resolving), handle rebound to bytescape.social.
- **ActivityPub `Move`**: a native Bytescape actor is created carrying the home actor as
  alias, a `Move` is issued, followers migrate.

Migration is opt-in, never silent, **manual only** (no automatic migration — owner
decision 2026-11-21), and never creates a second person on either network.

### Multiple accounts

A person may hold more than one Bytescape account (for example, one per identity). Accounts
are fully separate — never cross-linked to each other — and are reached through an account
switcher: saved accounts on the device, a quick-switch list, and an add-account flow.

**Placement (owner decision, 2026-11-21 — supersedes the earlier top-bar identity-menu
dropdown proposal):** the switcher lives in the **bottom right-hand corner of the screen**.
The logout button is relocated there, with a **Switch Accounts** button directly above it
that pops up the accounts the device has saved sessions for, plus an **Add account** entry
alongside. Remaining design details are delegated (best practices). The Accounts screen
remains the management surface (link / replace / migrate / remove); mobile keeps its top bar
with no new bottom-nav item.

### Supersession record (dated)

- **2026-11-14 realignment ("Mastodon signups act as their home-instance actor, no local
  mint"):** retained for the ActivityPub side only — a Mastodon sign-up's AP slot stays
  Linked and no local fediverse actor is minted for them. **Superseded on 2026-11-21** in
  that "no local mint" no longer covers the AT side: Mastodon sign-ups DO receive a native
  AT identity under the slot rule.
- **This change's earlier provisional draft** ("protocol sign-ups are single-identity; dual
  apportioning is email-only") is superseded by the slot model above, and this change's
  earlier provisional placement ("top-bar identity-menu dropdown") plus its open questions
  1–4 are superseded 2026-11-21: the switcher placement is the bottom-right corner (see
  "Multiple accounts" above), open questions 1–4 are closed with the delegated answers
  recorded below, and OQ-5 (migration is manual only) is a new owner decision closing any
  automatic-migration path.

### Resolved open questions (were blocking; now closed)

- **OQ-A (do Mastodon sign-ups get a native AT identity?) → Yes — minted.** Their AT slot is
  Native; their AP slot stays Linked.
- **OQ-B (does a Bluesky sign-up get a fediverse actor?) → Yes — a native AP actor is
  minted.** It is a Native identity filling the AP slot (not a bridge of the Bluesky
  identity; one person, cross-referenced).

## Decided UI — Connections cards (owner steering, 2026-11-21)

Recorded here as **DECIDED UI, not an open question**:

- Every card in the Account → Connections section uses one uniform format:
  - **Line 1 — `Source - Handle`**: the network plus the handle — dot-form for the AT side
    (e.g. `alice.test.bytescape.social`), `@`-form for the fediverse side (e.g.
    `alice@instance.url`).
  - **Line 2 — `Linked|Native - Created|Linked <YYYY-MM-DD>`**: Native identities show their
    creation date ("Native - Created 2026-11-21"); Linked identities show the date they
    were linked ("Linked - Linked 2026-11-21").
- **No post statistics** on the cards.
- Vocabulary: **Linked / Native** replaces any "Bound / Primary" wording on these cards
  (owner-mandated). Shipped code still says "Primary · bound" in the `AccountView` doc
  (`bytescape-server/src/api/accounts.rs`) — that wording is superseded for the cards; the
  code/UI rename happens with implementation.
- Cross-change note: `settings-account-ia`'s Connections spec delta currently specifies only
  the list, the unlink action, and the one-link-per-network rule — nothing about card format
  or vocabulary, so there is **no conflict**; the card format should be recorded in that
  change when the Accounts surface is built.

## What changes (versus today's shipped behavior)

- **Bluesky OAuth sign-up**: stops minting the extra native AT identity/repo (today it ends
  up with three identities — audited 2026-11-19 on test: linked `did:plc` + minted
  `did:web…`/`did:plc` + minted AP actor). End state: linked `did:plc` (AT slot) + native
  AP actor (AP slot). Username surfaces their own Bluesky handle.
- **Mastodon / other fediverse OAuth sign-up**: unchanged end state (linked instance actor
  + native `did:plc`), but now **specified positively** as the slot model rather than as an
  exception, and the native AT mint is confirmed as intended (it was provisional under
  OQ-A). Username surfaces their `user@instance` actor.
- **Email sign-up**: unchanged — native + native.
- **New capabilities**: same-protocol identity replacement, native migration pathways
  (kept from the earlier draft), and multi-account switching (placement decided:
  bottom-right corner).

## Capabilities

### New Capabilities
- `identity/account-migration`: opt-in migration of a Linked identity to a native
  bytescape.social identity over each protocol's established pathway (AT Protocol account
  migration — PDS move/repo import + handle rebind; ActivityPub `Move` — alias redirect +
  follower migration), with identity continuity preserved.

### Modified Capabilities
- `identity`: `Dual-protocol account` and `One account, one person` reframed as the two-slot
  model (every account: one AT identity + one AP identity, each Linked or Native; the
  sign-up matrix above); new same-protocol replacement rule; username still surfaces the
  arrival identity on protocol paths; supersession of superseded minted actors kept for
  replaced/retired identities.
- `signin`: the three sign-in paths land on the slot outcomes of the matrix; sign-in keeps
  working as a flow (returning users, flag-off surface); the account switcher placement is
  fixed to the bottom-right corner.

## Resolved questions for the owner (all closed 2026-11-21)

1. **Native fediverse handle collision default → RESOLVED: numeric increment suffix**
   (`name2`, `name3`, …).
2. **Native fediverse handle for Bluesky sign-ups → RESOLVED: the local part of their
   Bluesky handle** (e.g. `alice.bsky.social` → `alice@…`), falling back to question 1's
   suffix rule on collision.
3. **Account switcher placement → RESOLVED: bottom-right corner** (see "Multiple accounts"
   above): logout relocated to the bottom-right, Switch Accounts button popping up
   device-saved sessions directly above it, Add account alongside; Accounts screen stays the
   management surface.
4. **Replacing a Linked AT identity — content disposition → RESOLVED: authored content
   stays bound to the identity that authored it, never rewritten.** Replacing a linked
   identity affects future posting only; in-flight interactions stay keyed to the original
   identity; migration moves history via protocol-native pathways.

**OQ-5 (manual-only migration guard).** Migration is manual only — no automatic migration.
Consequence: the bare native AT posting-identity upsert
(`protocol='atproto', identity_type='native'`, no `linked_account_id`) in
`update_posting_identity` SHALL reject with a clear 4xx pointing at the manual migration
flow when the account's AT slot is Linked, closing the path where user actions could
recreate a native AT posting slot for a Bluesky-linked account without provider validation.

## Impact

- **Provisioning**: `api/auth.rs::signup`, `api/oauth.rs` (Bluesky/Mastodon sign-up paths —
  the AP-mint condition and the `consume_temp_token` PDS-mint gate become per-provider slot
  gates), `ap::issue::issue_actor_for_user` (its Mastodon guard stays for the AP side but
  must not mis-block native AT provisioning), PDS account/repo issuance,
  `posting_identities` seeding, `AP_ACTORS_ENABLED` gating.
- **Resolution/serving**: `users.username` semantics, handle resolution
  (`/.well-known/atproto-did`, WebFinger), `appview_did_handle`, actor-doc `alsoKnownAs`
  cross-links, frontend username surfaces.
- **Replacement (new)**: link/unlink paths in `api/accounts.rs` (`ensure_one_per_network`,
  `unlink_account`) gain a replace flow that preserves content and revokes the old OAuth
  token.
- **Migration machinery (new)**: AT repo import + PLC endpoint rotation + handle rebind;
  ActivityPub `Move`/alias; interaction with `account-lifecycle` deletion and actor
  retirement.
- **Existing cohort**: accounts provisioned under earlier models are realigned with the
  established one-shot runner machinery — Bluesky-cohort shadow native AT identities are
  deprovisioned (their minted AP actor is KEPT under the final model; the 2026-11-19 test
  teardown remains the reference only for the AT side), pre-realignment Mastodon-cohort
  minted AP actors are retired as before (their minted AT identity is KEPT).
- **Not affected**: feed ingestion, follows, import pipeline UI (`import/signup-integration`),
  content models.
