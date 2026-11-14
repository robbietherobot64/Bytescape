# Spec Delta

## MODIFIED Requirements

### Requirement: Feature-flagged issuance
AP actor issuance and resolution SHALL be gated by `AP_ACTORS_ENABLED`, and SHALL issue actors only for accounts without an existing AP identity: Bluesky and email sign-ups get an issued actor; Mastodon sign-ups (who bring their home-instance actor) get none. When the flag is off, no WebFinger/actor endpoints are served and no keypairs are minted; the AT surface is unchanged.

#### Scenario: Flag off
- **WHEN** `AP_ACTORS_ENABLED` is false
- **THEN** WebFinger and actor-document endpoints do not resolve Bytescape accounts

#### Scenario: Flag on
- **WHEN** `AP_ACTORS_ENABLED` is true
- **THEN** each dual-protocol account without an existing AP identity resolves via WebFinger to a valid actor document

#### Scenario: Mastodon sign-up requests issuance
- **WHEN** account creation runs for a Mastodon-signed-up user
- **THEN** no local AP actor and no keypair are created for them

## ADDED Requirements

### Requirement: Retired actor serving
An actor id that has been retired (superseded by an existing home-instance actor) SHALL serve a tombstone/deletion document instead of a live actor document, and its WebFinger entry SHALL no longer resolve it as a live identity, while already-published activity URLs under that actor remain dereferenceable for retraction processing.

#### Scenario: Actor document after retirement
- **WHEN** the retired actor id is fetched with ActivityPub content negotiation
- **THEN** the response is a tombstone/deletion form carrying the actor id, not a live actor

#### Scenario: WebFinger after retirement
- **WHEN** the retired handle is looked up via WebFinger
- **THEN** it does not resolve to the retired actor as a live identity

#### Scenario: Published activities remain dereferenceable
- **WHEN** a remote dereferences an activity URL previously published under a retired actor (to process its retraction)
- **THEN** the stored activity payload is still served
