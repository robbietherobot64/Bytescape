# Spec Delta

## MODIFIED Requirements

### Requirement: One identity per person across paths
If a user's email, Bluesky DID, or Mastodon actor already corresponds to an existing
account, sign-in SHALL link to that account rather than creating a duplicate.

#### Scenario: Same person, two sign-in methods
- **WHEN** a user who signed in with Bluesky later signs in with Mastodon using contact
  info that resolves to the same account
- **THEN** they access the same account, not a new one

#### Scenario: Re-keyed DID is the same person
- **WHEN** a user whose account was re-identified (its `did:web` AT identity swapped to a `did:plc` — see `identity`) signs in again
- **THEN** sign-in links to the same account via the handle mapping (handle resolution returns the live DID), and no duplicate account is created for the retired DID
