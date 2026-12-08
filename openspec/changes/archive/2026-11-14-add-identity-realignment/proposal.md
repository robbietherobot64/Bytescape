# Proposal — add-identity-realignment

## Why

The 2026-11-14 cross-protocol diagnosis (`_ref/sprints/xp-diagnosis-2026-11-14.md`) shows the
reaction failures trace to the identity model, not to isolated bugs: Mastodon-signed-up users
act through a **minted local AP actor** instead of their real home-instance actor. That makes a
second fediverse person per account ("one account, one person" violation), routes their
interactions through a fragile cross-server AP path (silently dropped Undo/audience failures),
and leaves orphaned remote artefacts when accounts die — a deleted test account's favourite is
still standing on aus.social today. The owner's binding decision (2026-11-14): **Mastodon-signed-up
users act AS THEIR EXISTING MASTODON ACTOR via their home instance's REST API with the stored
OAuth token** (the linked-account pattern, symmetric to how Bluesky users act via their real bsky
account). No second fediverse identity for Mastodon users. Bluesky users keep their minted AP
actor as fediverse presence per spec.

## What Changes

- **Identity realignment (owner decision, binding, 2026-11-14).**
  - *Mastodon signups*: **BREAKING** — stop minting a local AP actor. The account's ActivityPub
    identity **is** their existing home-instance actor (carried via the `linked_accounts` row).
    Their AP-target interactions (likes/unlikes first) are dispatched through their home
    instance's REST API with the stored OAuth token, as their real actor — no cross-server AP
    Like/Undo for this cohort, no second fediverse identity.
  - *Bluesky signups*: unchanged — the minted AP actor remains their fediverse presence and its
    delivery path stays in use (its own fixes ship separately, see context below).
  - *Email signups*: derived consequence, not a new decision — they have no existing AP actor to
    reuse, so their minted AP actor remains their fediverse presence (same model as Bluesky
    signups).
  - **Minted-actor fate/migration story**: every existing Mastodon-signup minted actor
    (`https://{domain}/@{username}`, its RSA keys, WebFinger entry) is retired so remotes no
    longer treat it as a live person: the actor id starts serving an AP `Tombstone`/`Delete`,
    WebFinger resolution stops, and their queued/stored outbound activities stay dereferenceable
    long enough for remotes to process retraction. Reaction metadata (`like_identity: "ap"`
    rows created by Mastodon-signup users) migrates to the home-REST identity model. The retired
    account's AT side (minted `did:web` PDS identity) is governed by the open question below.
  - **Orphan-artifact cleanup gap** (schema defect; re-verified against the test DB 2026-11-14):
    `ap_activities` and `ap_delivery_queue` have no FK to `users`, so hard-deleted accounts leave
    activity/queue rows behind (transient orphan rows were observed during the 2026-11-14
    incident; the test DB currently holds zero and every named test account is alive), and their
    remote artefacts — favourites/follows applied under a dead minted actor — persist forever
    when the signing keys are destroyed with the user row. This change closes the gap going forward: federated
    artifacts must not outlive their account, and deletion must retract federated interactions
    before the keys go away (see account lifecycle below). Artefacts from accounts **already**
    deleted are covered by open question OQ2.
- **Account-deletion federation (new lifecycle feature, tied to the identity story).** Account
  deletion (immediate and the 30-day soft-delete expiry) federates outward before the identity
  dies: an AP `Delete(Tombstone)`/`Delete(actor)` is delivered to every inbox we have ever
  delivered to for that account (accepted followers + `ap_remote_actors` inboxes +
  `ap_delivery_queue` history, sharedInbox-deduped), and any standing outbound `Like`/`Follow`
  is retracted (full-`Undo` embedding the original, per the Mastodon `undo_like` resolution rule)
  so remotes never keep favourites or follows from a dead account — the aus.social orphan-favourite
  class ends here. Locally, `ap_activities`/`ap_delivery_queue` rows are purged (or FK-cascaded)
  with the account.

### Context only — parallel small fixes, in flight (NOT work items of this change)

- BP3a audience dereference: resolve a Like target's author via the object's `attributedTo` (never the status-URL fallback) — small fix, in flight.
- BP3b signed actor-doc fetches on the delivery-resolution path (reuse `load_fetch_signer`, as `ui_follow` does) — small fix, in flight.
- Toggle idempotence: unlike with no reaction row is a no-op, never a re-like (T5/T8b) — small fix, in flight.
- PostCard trusts server `user_reaction`/`undo_queued` instead of optimistic local state — small fix, in flight.
- Exactly-once Undo guard (2 originals / 2 Undos violation) — small fix, in flight.

## Owner decisions vs implementation detail

- **DECIDED — binding (owner, 2026-11-14)**: Mastodon-signed-up users act as their existing
  Mastodon actor via their home instance's REST API + stored OAuth token (linked-account
  pattern). No minted local AP actors for Mastodon signups. Bluesky users keep their minted AP
  actor. "One account, one person."
- **IMPLEMENTATION DETAIL — proposed here, reversible**: REST verb mapping for favourite/
  unfavourite; home-actor reference storage shape; Tombstone as the retirement mechanism
  (vs. alias-redirect — see design for the rationale); reaction-metadata migration mechanics;
  FK/purge for `ap_activities`/`ap_delivery_queue`; Undo-retraction fan-out set on deletion.
- **OPEN — needs the owner (see below)**: the AT-side interaction cell for Mastodon users
  (finding 2), and the fate of remote artefacts from accounts already deleted.

## OPEN QUESTIONS FOR THE OWNER

- **OQ1 — AT-side cell for Mastodon/email users (finding 2): RESOLVED 2026-11-14 — mint
  per-user `did:plc`.** The recorded spike (`_ref/sprints/atproto-research-2026-11-14.md` §a–§f)
  fired the pre-registered #4379 decision rule (probe post `getLikes: []` + `getProfile` missing
  for the did:web account despite an active relay crawl; relay-served repo pages are did:plc-only),
  and both production bridges (Wafrn, Bridgy Fed) ship per-user `did:plc` on a relay-crawled PDS.
  So: mint a per-user `did:plc` at account creation (genesis op signed by the user's own
  secp256k1 key as sole rotation key; `alsoKnownAs` claims the resolvable `at://{user}.{domain}`
  handle), retire did:web minting for new accounts (existing rows keep serving locally), and keep
  the PDS registered with relays via `com.atproto.sync.requestCrawl` (startup + 20-min cadence).
  Options 2/3 below are dropped. Residual external dependencies: the 24h `getLatestCommit`
  re-check (tasks 5.5) and the remote fate of pre-existing did:web repos. Original options
  retained for the record:
  1. ~~Keep the minted PDS identity (`did:web`) + add relay indexing~~ — rejected by the spike:
     relays crawl did:web, but the AppView silently drops the events (bluesky-social/atproto#4379).
  2. ~~De-scope Mastodon-user→Bluesky interactions~~ — dropped.
  3. ~~Require a linked Bluesky account for AT-side interactions~~ — dropped.
- **OQ2 — remote artefacts of already-deleted accounts** (the class is real — transient orphan
  rows were seen during the 2026-11-14 incident — but re-verified 2026-11-14 against the test DB:
  `xxlovingislivingxx` is ALIVE with its signing keys intact, its remote artefacts were already
  corrected by a signed Undo, and zero hard-deleted accounts exist): accept any future such
  artefacts as permanent test-incident artefacts (recommended — this
  change prevents recurrence), or attempt manual remote-side cleanup via instance admins?

## Capabilities

### New Capabilities

- `account-lifecycle` — federated account retirement: deletion federates `Delete`/`Tombstone` to
  known inboxes and retracts standing federated interactions (likes/follows) before the identity
  dies; local federated artifacts cannot outlive their account.

### Modified Capabilities

- `identity` — the dual-protocol account becomes per-provider on the AP side: Mastodon signups
  reuse their existing home-instance actor (no minted local AP actor), Bluesky/email signups keep
  the minted AP actor; existing Minted actors for Mastodon signups are retired; "one account, one
  person" is enforced across both protocols.
- `signin` — "Sign in with Mastodon" lands on the linked-account identity model: the account's AP
  identity is its existing Mastodon actor; no local AP actor is minted.
- `actors` — AP actor issuance is narrowed (no issuance for Mastodon signups); retired minted
  actors stop resolving as live actors (Tombstone), WebFinger/actor-doc behavior updated.

## Impact

- **Server**: signup (`auth/oauth_signup.rs`, `api/auth.rs`, `api/oauth.rs`) stops
  `issue_actor_for_user` for `provider = "mastodon"` and stores the home-actor reference; a home-
  instance REST adapter (favourite/unfavourite first) backs `perform_platform_react`/
  `perform_platform_unreact` for Mastodon-signup users on `https://` targets (reusing
  `refresh_if_expired` token handling); reaction metadata migrates per above; the deletion path
  (`api/accounts.rs::delete_account`) gains Delete/Tombstone fan-out + interaction retraction +
  artifact purge (FK/cascade); migration retires existing minted actors of Mastodon-signup users.
- **Frontend**: no change in this change (the reaction-UI truth fixes ship in the parallel
  small-fix pass).
- **Flags/rollout**: additive and reversible — the home-REST dispatch and the retirement fan-out
  sit behind the existing `AP_ACTORS_ENABLED` posture; old minted-actor dispatch for the
  Mastodon cohort is removed at cutover (clean cutover, no dual-write shim).
- **Interop**: remotes stop seeing a second actor per Mastodon user (visible via Tombstone);
  deleted accounts stop leaving standing favourites/follows behind.

## Out of scope

- The five parallel small fixes listed above (they ship independently; see context).
- The AT-side cell implementation behind OQ1 — **resolved 2026-11-14** (evidence verdict, §5) and
  implemented as the group-5 a–d plan (5.4 mints per-user `did:plc`); only the residual 5.5
  24h re-check of the retired `did:web` probe remains.
- Outbound publishing, events/groups federation, and the Bluesky-user minted-actor delivery
  fixes (BP3a/BP3b) — unchanged here.
