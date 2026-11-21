# Spec Delta

## Purpose

Lets a user whose slot is Linked migrate that identity to become Native on their own
Bytescape account, over each protocol's own established migration pathway, with identity
continuity preserved end to end — converting the slot in place, never adding a third
identity.

## ADDED Requirements

### Requirement: AT Protocol account migration to a native account
A Bluesky-signed-up account (Linked AT slot) MAY migrate to a Native AT identity via the AT
Protocol account migration pathway: the repo is imported to the Bytescape PDS with records
preserved, the handle is rebound to the bytescape.social domain, and the `did:plc` stays the
AT identity (its PDS service endpoint becomes Bytescape) so existing `at://` references keep
resolving. Migration SHALL NOT mint a second DID or alter the account's AP slot.

#### Scenario: Successful AT migration
- **WHEN** a Bluesky-signed-up user completes AT Protocol account migration
- **THEN** their `did:plc` resolves with its service endpoint at the Bytescape PDS, their
  records are importable/readable with rkeys and values preserved, handle resolution serves
  the rebound handle, and no new DID was minted

#### Scenario: References survive the move
- **WHEN** a remote dereferences an `at://` URI of a migrated account
- **THEN** it resolves against the Bytescape PDS to the same record set as before migration

#### Scenario: AP slot untouched
- **WHEN** an account migrates its AT slot from Linked to Native
- **THEN** its ActivityPub identity (the native actor filling the AP slot) is unchanged —
  migration converts one slot only

### Requirement: ActivityPub account migration to a native account
A fediverse-signed-up account (Linked AP slot) MAY migrate to a Native AP identity via the
ActivityPub `Move` pathway: the account's ActivityPub identity becomes a native Bytescape
actor carrying the home-instance actor as an alias (`alsoKnownAs`), a `Move` is issued so
followers migrate, and old references to the home actor resolve to the same person through
the alias. Migration SHALL NOT create a second live fediverse person and SHALL NOT alter
the account's AT slot.

#### Scenario: Move migrates followers
- **WHEN** a Mastodon-signed-up user completes ActivityPub account migration
- **THEN** a `Move` from the home-instance actor to the native actor is delivered to the
  followers' inboxes, and remotes migrate followers to the native actor as they process it

#### Scenario: Alias keeps old references coherent
- **WHEN** a remote resolves either the native actor or the user's home-instance actor after
  migration
- **THEN** both resolve to the one person (the native actor carries the home actor as alias)

### Requirement: Migration is opt-in, manual-only, and slot-preserving
Migration SHALL happen only on explicit user action and SHALL be **manual only** (owner
decision, 2026-11-21): no automatic migration runs under any circumstance, and a bare native
AT posting-identity upsert for an account whose AT slot is Linked SHALL be rejected with a
4xx pointing at the manual migration flow. Migration SHALL convert only the slot it migrates
(Linked → Native in place), SHALL NOT mint or remove any identity in the other slot, and
SHALL NOT create a third identity.

#### Scenario: No automatic migration via posting upsert
- **WHEN** a user whose AT slot is Linked attempts a bare native AT posting-identity upsert
  (no linked account id supplied)
- **THEN** it is rejected with a 4xx pointing at the manual migration flow, and no
  automatic migration or identity swap occurs

#### Scenario: No silent migration
- **WHEN** a Bluesky- or fediverse-signed-up user never opts into migration
- **THEN** their Linked slot identity stays as-is and no new identity is ever minted

#### Scenario: Migration does not touch the other slot
- **WHEN** a Bluesky-signed-up user completes AT Protocol account migration
- **THEN** their native fediverse actor (AP slot) is unchanged, and symmetrically a
  fediverse migrant's native `did:plc` (AT slot) is unchanged — the person still holds
  exactly two identities
