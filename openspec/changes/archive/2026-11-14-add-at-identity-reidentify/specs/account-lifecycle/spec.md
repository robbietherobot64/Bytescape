# Spec Delta

## ADDED Requirements

### Requirement: Identity supersession federates the cross-link change
When an account's federated cross-link changes because one of its identities is superseded (the `did:web` → `did:plc` AT re-identity), the change SHALL be federated before/with the supersession completing: an Update of the account's ActivityPub actor document — carrying the new cross-link — SHALL be delivered to every inbox the account has delivered to, so remote caches converge and never resolve the account to a tombstoned identity.

#### Scenario: Cross-link swap at re-identity
- **WHEN** an account with a federated presence is re-identified and its `alsoKnownAs` target swaps to the new AT identity
- **THEN** an Update(actor) carrying the re-rendered document is delivered to the account's known inboxes (deduplicated by shared inbox)

#### Scenario: Account with no federated presence
- **WHEN** an account with no AP actor (or whose AP identity is its home-instance actor / linked Bluesky account) is re-identified
- **THEN** nothing is fanned out — the swap is a local identity change only
