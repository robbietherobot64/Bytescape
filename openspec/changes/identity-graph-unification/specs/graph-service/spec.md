# Spec Delta — graph-service

## Purpose

The unified follow service and merged social-graph read model: one write path that routes each follow/unfollow to the target's network as the user's identity there, and one read path that merges every graph source into a single, provenance-tagged view.

## ADDED Requirements

### Requirement: Unified follow write routing
All follow and unfollow writes SHALL route through one service that selects an adapter by (caller identity, target network): AT target → `createRecord app.bsky.graph.follow`; AP target → home-REST follow when the caller is Mastodon-linked, AP `Follow` activity when the caller has a minted actor; local target → a `follows` row. Each write SHALL be recorded locally with the network and the issuing identity so undo and display are consistent.

#### Scenario: Adapter selection
- **WHEN** a follow request names a target on network X issued by a caller whose identity on X is Y
- **THEN** exactly one adapter runs, issuing the follow as Y on network X

#### Scenario: Local record accompanies every write
- **WHEN** a follow succeeds on a remote network
- **THEN** a local row records the target, network, identity used, and accepted/pending state

#### Scenario: Adapter failure is visible and attributed
- **WHEN** an adapter fails (e.g. insufficient scope, unreachable host)
- **THEN** the error is surfaced to the user and no row is attributed to a different identity

### Requirement: Merged graph read model
The graph read model SHALL return followers and following as one merged list per direction over all sources (local `follows`, inbound `followers` + remote-actor display data, live Bluesky graph, and the home-instance graph for Mastodon-linked accounts), with each entry carrying `network` and `identity_used`, deduped per target identity, paginated consistently.

#### Scenario: All sources merged
- **WHEN** a user's following list is requested
- **THEN** entries from every source appear in one list, each tagged with its network

#### Scenario: Dedupe per person
- **WHEN** the same target is visible through two sources
- **THEN** it appears once, tagged with the identity used to follow it

#### Scenario: Provenance on every row
- **WHEN** any entry is rendered
- **THEN** its `network` and `identity_used` are available to the UI (e.g. per-network badges)

### Requirement: Follower management surface
The profile's Followers tab SHALL render the merged follower list (the nav item exists today but renders nothing) with per-follower network badges, and the profile counts SHALL include inbound AP followers. The surface SHALL support removing a follower where the network permits.

#### Scenario: Followers tab renders
- **WHEN** the user opens the Followers tab on a profile
- **THEN** the merged follower list renders with names, avatars, and network badges

#### Scenario: Counts match the list
- **WHEN** the follower count is displayed next to the Followers tab
- **THEN** it matches the merged list's item count

#### Scenario: Remove a follower
- **WHEN** the owner removes a follower where the network supports it
- **THEN** the relationship is retracted on that network and the list updates

### Requirement: One-per-network connection rule (reference)
Follow graph unification SHALL NOT bypass the one-per-network connection rule in `account/connections` (`settings-account-ia`): at most one linked Bluesky account and one linked Mastodon account per Bytescape account. This service references that rule; it does not redefine it.

#### Scenario: Rule still enforced
- **WHEN** a follow write is attempted for an account with a second link of the same network
- **THEN** the attempt is rejected per `account/connections`, unchanged
