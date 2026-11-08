# Spec Delta — actors

## Purpose

ActivityPub actor issuance and resolution — the protocol mechanics that make each
Bytescape account a real, addressable fediverse actor. WebFinger for discovery, actor
documents for identity, `alsoKnownAs` cross-links to the AT identity, and per-user RSA
keypairs so signed delivery is possible in Phase C. Feature-flagged so the shipped AT app
is unaffected when disabled.

## ADDED Requirements

### Requirement: WebFinger discovery
The server SHALL answer WebFinger (`/.well-known/webfinger`) for each Bytescape account's
AP actor, resolving a `user@domain` handle to the actor's `self` link (ActivityPub
`application/activity+json`).

#### Scenario: Remote server resolves our user
- **WHEN** a remote ActivityPub server looks up `@alice@bytescape.social` via WebFinger
- **THEN** it receives a JRD whose `self` link points to Alice's AP actor document

### Requirement: AP actor document
Each account with AP enabled SHALL have an actor document (`application/activity+json`)
carrying `id`, `inbox`, `outbox`, `preferredUsername`, `alsoKnownAs` (containing the AT
identity `at://...`), and public key material. The actor `id` is stable and dereferenceable.

#### Scenario: Actor document dereference
- **WHEN** a remote server fetches a Bytescape actor's `id`
- **THEN** it receives a valid actor document with inbox, outbox, and `alsoKnownAs`

### Requirement: Per-user keypair
Each AP actor SHALL have an RSA keypair used to sign outbound activities and (in Phase C)
HTTP signatures. The private key is stored server-side and never exposed.

#### Scenario: Keypair present
- **WHEN** an AP actor is created
- **THEN** it has an RSA keypair with a published public key in its actor document

### Requirement: alsoKnownAs cross-link
The AP actor's `alsoKnownAs` SHALL include the account's AT identity (`at://did:...`), so
the two protocol identities are discoverably the same person (the Wafrn unified model).

#### Scenario: Cross-link present
- **WHEN** an AP actor document is fetched
- **THEN** `alsoKnownAs` contains the account's `at://` identity

### Requirement: Feature-flagged issuance
AP actor issuance and resolution SHALL be gated by `AP_ACTORS_ENABLED`. When off, no
WebFinger/actor endpoints are served and no keypairs are minted; the AT surface is
unchanged.

#### Scenario: Flag off
- **WHEN** `AP_ACTORS_ENABLED` is false
- **THEN** WebFinger and actor-document endpoints do not resolve Bytescape accounts

#### Scenario: Flag on
- **WHEN** `AP_ACTORS_ENABLED` is true
- **THEN** each dual-protocol account resolves via WebFinger to a valid actor document

### Requirement: Remote actor resolution
The server SHALL resolve a remote `user@instance` (Mastodon/Pixelfed) to its AP actor
document via WebFinger, for use by Phase B feed population and follow surfaces.

#### Scenario: Resolve a Mastodon handle
- **WHEN** the server resolves `@bob@mastodon.example`
- **THEN** it obtains Bob's AP actor document (inbox, outbox, public key) from that instance
