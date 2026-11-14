# Spec Delta — identity

## Purpose

Every Bytescape account is a citizen of both networks at once: an AT Protocol identity
(Bluesky-compatible) and an ActivityPub actor (fediverse-compatible), cross-linked. This
is the foundation sign-in, feed population, and later federation all build on. Modeled on
Wafrn's unified account: one account row carries both protocol identities; local vs
remote is just a routing detail.

## ADDED Requirements

### Requirement: Dual-protocol account
A Bytescape account SHALL carry both an AT Protocol identity and an ActivityPub actor
identity, cross-referenced so each resolves to the same person. The account's AP actor
document SHALL include the AT identity in `alsoKnownAs` (e.g. `at://did:plc:...`), and the
AT identity's DID document SHOULD reference the AP actor where the protocol allows.

#### Scenario: Account created via any sign-up path
- **WHEN** a user signs up via Bluesky, Mastodon, or email+password
- **THEN** the resulting account has both an AT identity and an AP actor, cross-linked via
  `alsoKnownAs`

#### Scenario: Bluesky sign-up links to existing DID
- **WHEN** a user signs in with Bluesky
- **THEN** their existing `did:plc` is their AT identity, and an AP actor is minted whose
  `alsoKnownAs` contains `at://did:plc:...`

#### Scenario: Mastodon sign-up links to existing actor
- **WHEN** a user signs in with Mastodon
- **THEN** their existing AP actor is retained, and an AT identity (native `did:web`) is
  minted whose reference is cross-linked to that AP actor

#### Scenario: Email sign-up mints both
- **WHEN** a user signs up with email+password
- **THEN** a native AT identity (`did:web`) and a fresh AP actor are both minted and
  cross-linked

### Requirement: One account, one person
A single user SHALL NOT appear as two separate people across the two protocols. When both
protocol identities are present, content and follows attributed to either SHALL resolve to
the one Bytescape account.

#### Scenario: Identity resolution across protocols
- **WHEN** a follow, post, or story references either the AT identity or the AP actor of a
  Bytescape user
- **THEN** it resolves to the same account, not two

### Requirement: Migration path is non-destructive
Adding the AP actor to an existing (already-shipped) AT-only account SHALL NOT change,
re-key, or lose the account's existing AT identity, posts, follows, or stories. The
account gains an AP actor; its AT side is untouched.

#### Scenario: Existing Bluesky account gains AP actor
- **WHEN** an already-deployed AT-only account is upgraded to dual-protocol
- **THEN** its `did`, posts, follows, and stories are unchanged and it additionally has an
  AP actor

### Requirement: Feature-flagged rollout
The AP actor issuance SHALL be gated by `AP_ACTORS_ENABLED`. When the flag is off, accounts
are AT-only exactly as today (no AP actor is minted, no AP surface is exposed), and the
shipped app behaves identically to the pre-change build.

#### Scenario: Flag off
- **WHEN** `AP_ACTORS_ENABLED` is false
- **THEN** no AP actors are created and the existing AT sign-in/feed/stories are unchanged

#### Scenario: Flag on, rollback
- **WHEN** `AP_ACTORS_ENABLED` is switched from true to false
- **THEN** AP actor issuance stops and the app continues on its AT surface without
  regression (existing AP actor records may remain inert)
