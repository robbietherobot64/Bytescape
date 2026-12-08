# Spec Delta

## ADDED Requirements

### Requirement: Two identity slots per account
Every Bytescape account SHALL hold exactly two identity slots — one AT identity and one
ActivityPub identity — each filled by exactly one identity: **Linked** (the user's own
identity on that network, connected via OAuth sign-in) or **Native** (issued by Bytescape
on the bytescape host — a `did:plc` with a repo on the Bytescape PDS, or a native
fediverse actor). No account SHALL hold more than one identity per slot or have an empty
slot.

#### Scenario: Slot outcomes by sign-up path
- **WHEN** a user signs up via Bluesky OAuth, Mastodon (or other fediverse) OAuth, or
  email+password
- **THEN** the account ends with exactly two identities: Bluesky → Linked `did:plc` + Native
  fediverse actor; Mastodon/fediverse → Native `did:plc` + Linked home-instance actor; email
  → Native AT identity + Native fediverse actor

#### Scenario: No third identity for a Bluesky sign-up
- **WHEN** a user completes Bluesky OAuth sign-up
- **THEN** NO native AT identity is minted for them (their linked `did:plc` fills the AT
  slot) and they hold exactly the two slot identities — never three

### Requirement: Own identity is the surfaced username
A protocol sign-up's account SHALL surface the user's own identity as its username/handle
(Bluesky: their handle; fediverse: their `user@instance` actor), not a generated local name
or a minted native handle. Only an email sign-up receives a locally chosen username, and a
migrated account (`identity/account-migration`) adopts a native handle at migration.

#### Scenario: Bluesky sign-up username
- **WHEN** a user completes Bluesky OAuth sign-up
- **THEN** their account username/handle is their Bluesky handle (e.g.
  `alice.bsky.social`), not a `{name}.test.bytescape.social` form

#### Scenario: Fediverse sign-up username
- **WHEN** a user completes Mastodon OAuth sign-up
- **THEN** their account username is their home-instance actor (e.g. `alice@mastodon.example`),
  not a locally minted name

### Requirement: Same-protocol identity replacement
A **Linked** identity in a slot MAY be replaced by a different identity **on the same
network**: the new identity fills the same slot, the one-link-per-network rule remains in
force, and replacement SHALL NOT destroy the account's content (imported follows,
subscriptions, and authored content survive the swap). Replacement SHALL revoke Bytescape's
stored OAuth authorization for the replaced identity. A replacement SHALL NOT change either
slot's network.

#### Scenario: Replace a linked Bluesky identity
- **WHEN** the user replaces their linked Bluesky account with a different Bluesky account
- **THEN** the new identity fills the AT slot, the old link row is gone (exactly one Bluesky
  link remains), the old OAuth token is revoked, and the account's follows/subscriptions and
  content are unchanged

#### Scenario: Replacement stays on one network
- **WHEN** the user attempts to replace a linked AT identity with a fediverse identity
  (or vice versa)
- **THEN** the request is rejected — replacement is same-network only, and each slot's
  network never changes

#### Scenario: Replacing a native identity is not a replacement
- **WHEN** the user wants a different identity in a slot that is Native
- **THEN** that is a migration path (`identity/account-migration`) or remains as-is — the
  replacement flow applies only to Linked identities

### Requirement: Content disposition of a replaced Linked identity
Authored content SHALL stay bound to the identity that authored it and SHALL never be
rewritten when a linked identity is replaced (owner decision, OQ-4 closed 2026-11-21).
Replacement affects future posting only; in-flight interactions that were created under the
original identity remain keyed to that identity; migration moves history via protocol-native
pathways.

#### Scenario: Replace does not rewrite authored content
- **WHEN** a user replaces a linked Bluesky identity in their AT slot with a different
  Bluesky identity
- **THEN** posts authored through the old identity remain attributed to it unchanged, new
  posting uses the new identity, and no content is rewritten or deleted

#### Scenario: In-flight interactions keep their identity
- **WHEN** a follow or other interaction is in flight at the moment of replacement
- **THEN** it remains keyed to the original identity that created it

### Requirement: Native AP handle derivation
A native fediverse (ActivityPub) handle SHALL be derived from the owner's resolved defaults
(2026-11-21): the local part is provider-derived — for a Bluesky sign-up the local part is
the local part of their Bluesky handle (e.g. `alice.bsky.social` → `alice@…`) — and
collisions SHALL fall back to a numeric increment suffix (`name2`, `name3`, …).
Derivation SHALL be deterministic.

#### Scenario: Bluesky sign-up native AP handle
- **WHEN** a Bluesky sign-up mints its native fediverse actor
- **THEN** the actor's handle local part is the local part of their Bluesky handle

#### Scenario: Handle collision fallback
- **WHEN** the desired native AP handle is already taken
- **THEN** provisioning falls back to a numeric increment (`name2`, `name3`, …)

## MODIFIED Requirements

### Requirement: Dual-protocol account
A Bytescape account SHALL carry one AT identity and one ActivityPub identity — its two
slots, each Linked or Native per the slot model — with sign-up determining which slot is
which: a Bluesky sign-up's AT identity is its existing `did:plc` (Linked) and its
ActivityPub identity is a Native Bytescape actor; a fediverse sign-up's ActivityPub identity
is its existing home-instance actor (Linked) and its AT identity is a Native `did:plc`; an
email sign-up receives both identities Natively. When an account holds two identities they
SHALL be cross-referenced so each resolves to the same person.

#### Scenario: Account created via any sign-up path
- **WHEN** a user signs up via Bluesky, Mastodon, or email+password
- **THEN** the resulting account has exactly its two slot identities, with the protocol
  they arrived through Linked and the other Native (email: both Native), cross-referenced

#### Scenario: Bluesky sign-up links to existing DID
- **WHEN** a user signs in with Bluesky
- **THEN** their existing `did:plc` is their AT identity and surfaced username (Linked), a
  Native fediverse actor is minted for their AP slot, and NO native AT identity is minted

#### Scenario: Mastodon sign-up reuses the existing actor
- **WHEN** a user signs in with Mastodon
- **THEN** their existing home-instance actor is their ActivityPub identity and surfaced
  username (Linked), NO local fediverse actor is created, and a Native `did:plc` AT
  identity is minted for their AT slot

#### Scenario: Email sign-up mints both
- **WHEN** a user signs up with email+password
- **THEN** a native AT identity (`did:plc`) and a native fediverse actor are both minted
  and cross-linked (unchanged)

#### Scenario: Existing did:web account is re-identified
- **WHEN** an account created before the did:plc verdict is migrated (the pre-realignment
  `did:web` cohort)
- **THEN** its AT identity becomes a per-user `did:plc` for the same account and handle, its
  content is preserved (see `Re-identify preserves the account's content`), and the
  cross-links resolve to the new identity

### Requirement: One account, one person
A single user SHALL NOT appear as two separate people across the two protocols. Content and
interactions attributed to any of the account's identities SHALL resolve to the one Bytescape
account, and the user SHALL act on each network as exactly one actor — the identity filling
that slot (their existing actor where Linked, the Bytescape actor where Native). An identity
SHALL be issued only to fill an empty slot at provisioning or migration — never alongside an
existing identity in the same slot.

#### Scenario: Identity resolution across protocols
- **WHEN** a follow, post, or story references either the AT identity or the AP identity of
  a Bytescape user
- **THEN** it resolves to the same account, not two

#### Scenario: No second fediverse identity for Mastodon users
- **WHEN** a Mastodon-signed-up user performs an ActivityPub-visible interaction
- **THEN** it is attributed to their home-instance actor (their Linked AP-slot identity),
  never to a second, Bytescape-minted actor

#### Scenario: One AT identity for Bluesky users
- **WHEN** a Bluesky-signed-up user performs an AT-visible action (post, follow, story)
- **THEN** it is attributed to their real `did:plc` (their Linked AT-slot identity), never
  to a second, Bytescape-minted AT identity — while their Native fediverse actor fills the
  AP slot as the same person (cross-referenced)

#### Scenario: Re-keyed DID continuity
- **WHEN** an account's AT identity is re-keyed and swapped (the `did:web` → `did:plc`
  re-identify)
- **THEN** the account, handle, and content continue as the same person — no duplicate
  account is created and identity resolution across protocols still converges on the one
  account

### Requirement: Retirement of superseded minted actors
A minted AP actor that is superseded (its user's AP slot is Linked instead — their
home-instance actor for a fediverse sign-up) SHALL be retired so remotes no longer treat it
as a live person: its actor id SHALL serve a deletion/tombstone form instead of a live actor
document, and its WebFinger/actor discovery SHALL stop resolving it as live. A Native
identity that correctly fills a slot SHALL NOT be retired (e.g. a Bluesky sign-up's native
fediverse actor is a slot identity, not superseded).

#### Scenario: Cross-links after retirement
- **WHEN** a superseded minted actor is retired
- **THEN** the account's cross-links point at the surviving slot identities only

#### Scenario: Remote fetches a retired actor
- **WHEN** a remote server dereferences a retired minted actor's id
- **THEN** it receives a tombstone/deletion form, not a live actor document

#### Scenario: Remote looks up the retired handle
- **WHEN** a remote server WebFingers the retired actor's handle
- **THEN** resolution no longer yields the retired actor as a live identity

#### Scenario: Slot-filling native actor is not retired
- **WHEN** an account's native fediverse actor fills its AP slot (e.g. a Bluesky sign-up)
- **THEN** that actor remains live — retirement applies only to actors superseded by a
  Linked identity

## Superseded prior decisions (dated records)

- **2026-11-14 realignment** ("Mastodon signups act as their home-instance actor, no local
  mint"): retained for the AP side only (a fediverse sign-up's AP slot stays Linked, no
  local fediverse actor minted); **superseded 2026-11-21** in that fediverse sign-ups DO
  receive a Native AT identity under the slot model.
- **This change's earlier provisional model** ("protocol sign-ups are single-identity; dual
  apportioning is email-only"; OQ-A/OQ-B): superseded 2026-11-21 by the two-slot model —
  OQ-A resolved (fediverse sign-ups mint a native AT identity), OQ-B resolved (Bluesky
  sign-ups mint a native fediverse actor).
- **This change's proposed account-switcher placement** ("top-bar identity-menu dropdown")
  and provisional open questions 1–4: superseded 2026-11-21 by the owner's bottom-right
  switcher placement (logout in the bottom-right corner, Switch Accounts popup above it,
  Add account alongside) and the resolved delegated answers — numeric-increment native AP
  handle fallback, Bluesky-local-part native AP handle, authored content stays bound to the
  identity that authored it. Migration is manual only (no automatic migration).
