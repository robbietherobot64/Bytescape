# Spec Delta — user-interests

## Purpose

Interests as a living, revisable setting: the same interest picker used at
onboarding becomes a Settings section where the user can change their topic
selection at any time, with persistence that survives sessions and devices.

## ADDED Requirements

### Requirement: Interests editable in Settings
Settings → Interests SHALL present the interest picker (the same topic
selection used at onboarding) pre-populated with the user's current interests,
and allow adding and removing selections.

#### Scenario: Open the section
- **WHEN** the user opens Settings → Interests
- **THEN** their current interests are shown selected in the picker

#### Scenario: Change interests
- **WHEN** the user adds and removes interests and saves
- **THEN** the stored interests reflect exactly the saved selection

### Requirement: Interest changes take effect on the feed
Saved interests SHALL drive the user's interest-based feed subscriptions: new
selections add their topic subscriptions, removed selections stop contributing
content, consistent with the onboarding behavior.

#### Scenario: Add an interest
- **WHEN** the user saves a newly added interest
- **THEN** its topic content starts appearing in their feed (via the same
  subscription mechanism as onboarding)

#### Scenario: Remove an interest
- **WHEN** the user saves with an interest removed
- **THEN** that topic stops contributing feed content

### Requirement: Interest persistence is account-stored
The user's interest selection SHALL be stored on the account and be the source
of truth across sessions and devices. A client-side cache (e.g. a
`bytescape_interests` localStorage mirror) MAY exist for fast startup but SHALL
reconcile to the account-stored selection on load.

#### Scenario: New device reflects saved interests
- **WHEN** the user signs in on a new device
- **THEN** Settings → Interests shows their account-stored interests without
  any prior local state
