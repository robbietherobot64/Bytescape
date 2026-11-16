# Spec Delta — follow-visibility

## Purpose

The user's graph-visibility preference: whether their follower/following lists are publicly visible, stored as one account-level setting and enforced per network according to what each network can actually enforce.

## ADDED Requirements

### Requirement: Single graph-visibility setting
A user's graph visibility SHALL be one account-level setting with exactly two values: `public` and `private`, stored as `users.graph_visibility` (default `public`). The setting governs the visibility of both the followers and following lists (a single toggle, not separate per-list controls — owner-reviewable default).

#### Scenario: Default is public
- **WHEN** a new account is created
- **THEN** its graph visibility is `public`

#### Scenario: One toggle governs both lists
- **WHEN** the user sets their graph visibility to `private`
- **THEN** both their followers and following lists are affected by the setting

#### Scenario: Setting persists
- **WHEN** the user changes the setting and signs in on a new device
- **THEN** the saved value is in effect

### Requirement: Enforcement on Bytescape AP actors
For accounts with a Bytescape-minted AP actor, `public` SHALL serve the `followers`/`following` collections as paginated `OrderedCollection`s with `first` on both (see `actors`), and `private` SHALL withhold them so remote servers render their native hidden state, without leaking item counts. Enforcement is exact — this surface is ours to control.

#### Scenario: Public Bytescape actor
- **WHEN** a remote server fetches a public account's collections
- **THEN** they are served paginated and visible to the remote user

#### Scenario: Private Bytescape actor
- **WHEN** a remote server fetches a private account's actor document
- **THEN** the collections are hidden and counts are not disclosed

### Requirement: Mastodon home-instance parity
For Mastodon-linked accounts, the graph-visibility preference SHALL be surfaced or proxied to the home instance's own `hide_collections` setting and SHALL NEVER silently diverge from it. Reading the home-instance value is permitted under the shipped `read` scope; proxying a change requires `write:accounts`, obtained via an instruction-focused re-link. On divergence, the UI SHALL show the home value as authoritative and link to it.

#### Scenario: Surface home-instance state
- **WHEN** a Mastodon-linked user opens the graph-visibility setting
- **THEN** the current `hide_collections` state of their home-instance account is shown, with a link to manage it there or a proxy toggle (if scope allows)

#### Scenario: Divergence disclosed, not overridden
- **WHEN** the home instance's value differs from the stored preference
- **THEN** the UI displays the home-instance value as authoritative and explains the difference

#### Scenario: Proxied change requires scope
- **WHEN** the user toggles the setting and the stored token lacks `write:accounts`
- **THEN** the UI shows the instruction-focused re-link prompt and does not pretend the change was applied

### Requirement: Bluesky enforcement is UI-only and disclosed
For the Bluesky/AT side, `app.bsky.graph.follow` records are public protocol data and cannot be hidden by this setting. The toggle SHALL affect Bytescape's UI only, and the UI SHALL disclose that the follow list remains public on the AT Protocol network and readable by other clients.

#### Scenario: Caveat shown
- **WHEN** a user with a Bluesky link sets graph visibility to `private`
- **THEN** the UI states the list remains public on the AT Protocol network and other clients can still read it

#### Scenario: No false enforcement claim
- **WHEN** the setting is applied to the Bluesky side
- **THEN** no UI copy claims the list is hidden on Bluesky

### Requirement: Follower lists public by default
Bytescape AP actors SHALL expose their follower lists publicly by default, matching Bluesky social norms, and users SHALL be able to make them private via the setting (owner-reviewable default: `public`).

#### Scenario: Default public on a fresh actor
- **WHEN** a new minted AP actor is created
- **THEN** its collections are served publicly

#### Scenario: User opts into private
- **WHEN** the user sets graph visibility to `private`
- **THEN** their AP collections become hidden as specified above
