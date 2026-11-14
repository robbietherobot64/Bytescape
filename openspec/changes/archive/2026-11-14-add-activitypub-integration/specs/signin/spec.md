# Spec Delta — signin

## Purpose

Sign-in expands from "Sign in with Bluesky" to three equivalent paths — Bluesky, Mastodon,
and email+password — each producing the same dual-protocol account (see `identity`). This
is how Mastodon users and Facebook-migrators (no Bluesky account) join Bytescape. The
existing Bluesky flow keeps working unchanged.

## ADDED Requirements

### Requirement: Three sign-in paths
The sign-in surface SHALL offer: (1) "Sign in with Bluesky" (OAuth), (2) "Sign in with
Mastodon" (OAuth), and (3) email + password (native). Each path SHALL produce the same
dual-protocol account type defined in `identity`.

#### Scenario: Sign in with Bluesky
- **WHEN** a user chooses "Sign in with Bluesky"
- **THEN** they authenticate via Bluesky OAuth and land on the same account model as other
  paths (AT identity = their `did:plc`, AP actor minted)

#### Scenario: Sign in with Mastodon
- **WHEN** a user chooses "Sign in with Mastodon"
- **THEN** they authenticate via their Mastodon instance's OAuth and land on the same
  account model (their AP actor retained, AT identity minted)

#### Scenario: Sign up with email
- **WHEN** a user provides email + password
- **THEN** a native account is created with both an AT identity and an AP actor

### Requirement: Mastodon OAuth is instance-agnostic
"Sign in with Mastodon" SHALL accept a user@instance handle or instance URL and perform
OAuth against that user's own Mastodon server (not a single hardcoded instance).

#### Scenario: Sign in from a specific instance
- **WHEN** a user enters `@alice@mastodon.example`
- **THEN** OAuth runs against `mastodon.example` and their account there is linked

### Requirement: Existing Bluesky flow unchanged
The current "Sign in with Bluesky" path SHALL continue to work exactly as it does today
for users who do not opt into the AP surface. When `AP_ACTORS_ENABLED` is off, the sign-in
surface is Bluesky + email only (no Mastodon option), matching today's behavior.

#### Scenario: Flag off
- **WHEN** `AP_ACTORS_ENABLED` is false
- **THEN** the Mastodon sign-in option is hidden and Bluesky/email sign-in are unchanged

### Requirement: One identity per person across paths
If a user's email, Bluesky DID, or Mastodon actor already corresponds to an existing
account, sign-in SHALL link to that account rather than creating a duplicate.

#### Scenario: Same person, two sign-in methods
- **WHEN** a user who signed in with Bluesky later signs in with Mastodon using contact
  info that resolves to the same account
- **THEN** they access the same account, not a new one
