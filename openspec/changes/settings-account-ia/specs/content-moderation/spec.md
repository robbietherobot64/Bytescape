# Spec Delta — content-moderation

## Purpose

The user's content-safety controls: a three-state NSFW preference (exclude /
blur / show) and management of muted and blocked accounts — all in Settings →
Moderation & content.

## ADDED Requirements

### Requirement: Three-state NSFW preference
The user's NSFW preference SHALL have exactly three states: `exclude` (NSFW
content hidden entirely), `blur` (NSFW content shown blurred behind a
reveal), and `show` (NSFW content shown normally). New accounts default to
`exclude`. The preference persists per account.

#### Scenario: Default for new users
- **WHEN** a new account is created
- **THEN** its NSFW preference is `exclude`

#### Scenario: Blur state
- **WHEN** the preference is `blur` and NSFW content appears in a feed
- **THEN** it renders blurred with a user action to reveal it

#### Scenario: Show state
- **WHEN** the preference is `show`
- **THEN** NSFW content renders without blur or hiding

#### Scenario: Exclude state
- **WHEN** the preference is `exclude`
- **THEN** NSFW content is omitted from feeds entirely

### Requirement: NSFW preference migration
Existing boolean `show_nsfw` values SHALL migrate losslessly: `false` maps to
`exclude`, `true` maps to `show`. No user's visible content policy changes
except the intended introduction of `blur` as a new opt-in state.

#### Scenario: Existing false migrates to exclude
- **WHEN** a user whose `show_nsfw` was `false` loads after migration
- **THEN** their preference is `exclude` — same visible behavior as before

#### Scenario: Existing true migrates to show
- **WHEN** a user whose `show_nsfw` was `true` loads after migration
- **THEN** their preference is `show` — NSFW content visible as before

### Requirement: NSFW preference is a setting, not enforcement
This preference SHALL be readable by the feed/serve-path NSFW policy (the
in-flight quote-label folding + serve-path enforcement consumes this value).
This spec defines the preference's states, migration, and surface; it does not
define the enforcement rules themselves.

#### Scenario: Enforcement consumes the preference
- **WHEN** the feed serves content to a user with a given NSFW preference
- **THEN** the enforcement layer reads this single preference value to decide
  hide / blur / show

### Requirement: Muted and blocked accounts management
Settings → Moderation & content SHALL list the user's muted and blocked
accounts with per-row removal (unmute / unblock). Muting and blocking from
other surfaces (e.g. post actions) writes the same state that this list
manages.

#### Scenario: View the lists
- **WHEN** the user opens Moderation & content
- **THEN** muted and blocked accounts are listed with their state and date

#### Scenario: Unmute
- **WHEN** the user removes a muted account from the list
- **THEN** the account is unmuted and removed from the list

#### Scenario: Unblock
- **WHEN** the user removes a blocked account from the list
- **THEN** the account is unblocked and removed from the list

#### Scenario: Consistent with quick actions
- **WHEN** a user mutes an account from a post action and then opens
  Moderation & content
- **THEN** that account appears in the muted list
