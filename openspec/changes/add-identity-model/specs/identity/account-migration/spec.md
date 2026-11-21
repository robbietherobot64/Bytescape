# Spec Delta

## Purpose

Lets a user who signed up with an existing Bluesky or Mastodon identity migrate that identity
to a native bytescape.social account at will, over each protocol's own established migration
pathway, with identity continuity preserved end to end.

## ADDED Requirements

### Requirement: AT Protocol account migration to a native account
A Bluesky-signed-up account MAY migrate to a native bytescape.social account via the AT
Protocol account migration pathway: the account's repo is imported to the Bytescape PDS with
records preserved, the handle is rebound to the bytescape.social domain, and the account's
`did:plc` stays the AT identity (its PDS service endpoint becomes Bytescape), so every existing
`at://` reference keeps resolving to the same person. Migration SHALL NOT mint a second DID.

#### Scenario: Successful AT migration
- **WHEN** a Bluesky-signed-up user completes AT Protocol account migration
- **THEN** their `did:plc` resolves with its service endpoint at the Bytescape PDS, their
  records are importable/readable with rkeys and values preserved, handle resolution serves
  the rebound handle, and no new DID was minted

#### Scenario: References survive the move
- **WHEN** a remote dereferences an `at://` URI of a migrated account
- **THEN** it resolves against the Bytescape PDS to the same record set as before migration

### Requirement: ActivityPub account migration to a native account
A Mastodon-signed-up account MAY migrate to a native bytescape.social account via the
ActivityPub `Move` pathway: the account's ActivityPub identity becomes a native Bytescape
actor carrying the home-instance actor as an alias (`alsoKnownAs`), a `Move` is issued so
followers migrate, and old references to the home actor resolve to the same person through the
alias. Migration SHALL NOT create a second live fediverse person.

#### Scenario: Move migrates followers
- **WHEN** a Mastodon-signed-up user completes ActivityPub account migration
- **THEN** a `Move` from the home-instance actor to the native actor is delivered to the
  followers' inboxes, and remotes migrate followers to the native actor as they process it

#### Scenario: Alias keeps old references coherent
- **WHEN** a remote resolves either the native actor or the user's home-instance actor after
  migration
- **THEN** both resolve to the one person (the native actor carries the home actor as alias)

### Requirement: Migration is opt-in and single-identity
Migration SHALL happen only on explicit user action. A protocol sign-up that never migrates
SHALL never hold a native minted identity, and a migration SHALL NOT mint an identity for the
protocol the user did not arrive with: the person keeps exactly the identity they migrated
(dual apportioning remains reserved for users who arrived with neither).

#### Scenario: No silent migration
- **WHEN** a Bluesky- or Mastodon-signed-up user never opts into migration
- **THEN** no native identity is ever minted for them and their account keeps serving their
  own identity

#### Scenario: Migration does not dual-apportion
- **WHEN** a Bluesky-signed-up user completes AT Protocol account migration
- **THEN** no ActivityPub actor is minted for them (and symmetrically a Mastodon migrant
  receives no minted AT identity)
