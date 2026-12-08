# Spec Delta

## ADDED Requirements

### Requirement: Account switcher placement
The account switcher SHALL live in the bottom right-hand corner of the screen (owner
decision, 2026-11-21, superseding the top-bar identity-menu dropdown proposal): logout
relocated there, a Switch Accounts button directly above it popping up the accounts the
device has saved sessions for, and an Add account entry alongside. The Accounts screen
remains the management surface; mobile keeps its top bar with no new bottom-nav item.

#### Scenario: Switcher opens saved accounts
- **WHEN** a user opens the account switcher
- **THEN** it shows the accounts the device has saved sessions for, plus an Add account
  entry, anchored at the bottom-right corner above the logout button

#### Scenario: Accounts never cross-link
- **WHEN** a user adds or switches to a second account
- **THEN** it is a fully separate, never cross-linked account with no identity, follow, or
  content references to the first (see `identity`)

## MODIFIED Requirements

### Requirement: Three sign-in paths
The sign-in surface SHALL offer: (1) "Sign in with Bluesky" (OAuth), (2) "Sign in with
Mastodon" (OAuth), and (3) email + password (native). Each path SHALL land on the account
type defined in `identity` with its two identity slots filled per the slot model: the
network a user arrives through fills that slot Linked, the other slot Native (email:
both Native).

#### Scenario: Sign in with Bluesky
- **WHEN** a user chooses "Sign in with Bluesky"
- **THEN** they authenticate via Bluesky OAuth and land on an account whose AT identity and
  username are their existing `did:plc`/handle (Linked), whose AP slot is a minted Native
  fediverse actor, and with NO minted AT identity — exactly two identities

#### Scenario: Sign in with Mastodon
- **WHEN** a user chooses "Sign in with Mastodon"
- **THEN** they authenticate via their Mastodon instance's OAuth and land on an account
  whose ActivityPub identity and username are their existing home-instance actor (Linked)
  and whose AT slot is a minted Native `did:plc`, with no local fediverse actor created

#### Scenario: Sign up with email
- **WHEN** a user provides email + password
- **THEN** a native account is created with a Native AT identity and a Native fediverse
  actor

#### Scenario: Add-account via any path
- **WHEN** a user adds another account from the account switcher through any of the three
  paths
- **THEN** a separate account is created/entered with its own two slots — the new account
  is never cross-linked to the existing one

### Requirement: Existing Bluesky flow unchanged
The "Sign in with Bluesky" path SHALL continue to work as a flow — OAuth authentication and
returning-user linkage — landing on the slot model of `identity` (own identity as username,
no minted AT identity, native fediverse actor minted). When `AP_ACTORS_ENABLED` is off, the
sign-in surface is Bluesky + email only (no Mastodon option).

#### Scenario: Flag off
- **WHEN** `AP_ACTORS_ENABLED` is false
- **THEN** the Mastodon sign-in option is hidden and Bluesky/email sign-in are unchanged

#### Scenario: Returning Bluesky user
- **WHEN** a user with an existing linked Bluesky identity signs in again
- **THEN** they reach the same account via the existing-DID linkage, with no new identity
  minted on either protocol
