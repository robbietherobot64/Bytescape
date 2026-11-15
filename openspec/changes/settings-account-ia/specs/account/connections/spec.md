# Spec Delta — account/connections

## Purpose

The Account → Connections surface: linked Bluesky/Mastodon account management
under a one-per-network rule that keeps each Bytescape account to exactly one
link per network.

## ADDED Requirements

### Requirement: Connections surface on Account
The Account screen SHALL present a Connections section listing the user's
linked external accounts (Bluesky, Mastodon) with their identity and an unlink
action — the existing linked-account management surface.

#### Scenario: View links
- **WHEN** the signed-in user opens Account → Connections
- **THEN** each linked account shows its network and identity, with an unlink
  action

#### Scenario: Unlink
- **WHEN** the user confirms unlinking a linked account
- **THEN** the link is removed and the Connections list updates

### Requirement: One link per network
A Bytescape account SHALL have at most one linked Bluesky account and at most
one linked Mastodon account. Attempting to link a second account of a network
that already has a link SHALL be rejected by the API with a clear error.

#### Scenario: Second Bluesky link rejected
- **WHEN** the user already has a Bluesky link and attempts to link another
  Bluesky account
- **THEN** the request is rejected and no second link is created

#### Scenario: Both networks can be linked
- **WHEN** the user has one Bluesky link and links a Mastodon account
- **THEN** the Mastodon link succeeds — the rule is per network, not per
  account total

#### Scenario: Re-link after unlink
- **WHEN** the user unlinks their only Bluesky account and then links a
  different Bluesky account
- **THEN** the new link succeeds
