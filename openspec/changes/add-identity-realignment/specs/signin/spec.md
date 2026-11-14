# Spec Delta

## MODIFIED Requirements

### Requirement: Three sign-in paths
The sign-in surface SHALL offer: (1) "Sign in with Bluesky" (OAuth), (2) "Sign in with Mastodon" (OAuth), and (3) email + password (native). Each path SHALL produce the same account type defined in `identity`, carrying the provider-appropriate protocol identities: reuse where the user already has one, issue where they do not.

#### Scenario: Sign in with Bluesky
- **WHEN** a user chooses "Sign in with Bluesky"
- **THEN** they authenticate via Bluesky OAuth and land on the same account model as other paths (AT identity = their `did:plc`, AP actor minted)

#### Scenario: Sign in with Mastodon
- **WHEN** a user chooses "Sign in with Mastodon"
- **THEN** they authenticate via their Mastodon instance's OAuth and land on the account model where their existing home-instance actor is their ActivityPub identity and no local AP actor is created

#### Scenario: Sign up with email
- **WHEN** a user provides email + password
- **THEN** a native account is created with both an AT identity and an AP actor

## ADDED Requirements

### Requirement: Mastodon sign-in carries the home actor forward
Completing "Sign in with Mastodon" SHALL record the user's home-instance actor as the account's ActivityPub identity (so later interactions resolve to it), alongside the authorization needed to act as that actor.

#### Scenario: Account records its home actor
- **WHEN** a Mastodon OAuth sign-in completes
- **THEN** the account resolves its ActivityPub identity to the user's home-instance actor, and none to a local minted actor

#### Scenario: Returning Mastodon user
- **WHEN** a user with an existing linked Mastodon identity signs in again
- **THEN** they reach the same account, with the same home-instance actor identity (see `One identity per person across paths`)
