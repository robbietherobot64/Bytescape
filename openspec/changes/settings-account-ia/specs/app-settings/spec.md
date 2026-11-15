# Spec Delta — app-settings

## Purpose

The Settings section is the authenticated user's preference surface: one left-nav
entry hosting Appearance, Moderation & content, Interests, and Feed & sources,
saving through a uniform section-based API. Account identity and data actions do
not live here (see `account/connections` and `account/data-controls`).

## ADDED Requirements

### Requirement: Settings is a first-class navigation entry
A Settings entry SHALL exist on the desktop left navigation and in the mobile
More sheet, opening a full-screen Settings tab alongside the existing tabs.

#### Scenario: Open Settings from desktop nav
- **WHEN** the signed-in user clicks the Settings item in the left navigation
- **THEN** a Settings tab opens showing the Settings sections, and it joins the
  open-tab set like any other tab

#### Scenario: Open Settings on mobile
- **WHEN** the signed-in user opens the mobile More sheet and taps Settings
- **THEN** the Settings screen opens as the active tab

### Requirement: Settings sections (v1)
The Settings screen SHALL present exactly these v1 sections in this order:
Appearance, Moderation & content, Interests, Feed & sources. Notification
preferences, accessibility, and language are out of scope for v1 and SHALL NOT
appear as functional sections.

#### Scenario: Section order
- **WHEN** the Settings screen renders
- **THEN** the four v1 sections appear in the stated order and each is reachable

### Requirement: Section-scoped preference saves
Each Settings section SHALL save its preferences atomically via a section-scoped
update (`PATCH /api/settings/{section}` with sections `appearance`,
`moderation`, `interests`, `feed`), returning the updated preference state. A
failed save SHALL leave the user's local edits intact and surface an error.

#### Scenario: Save appearance
- **WHEN** the user saves the Appearance section
- **THEN** one request updates the section's fields and the response reflects
  the saved values

#### Scenario: Save failure keeps local state
- **WHEN** a section save fails
- **THEN** the UI shows an error and the unsaved edits remain in the form

### Requirement: Account actions are not Settings
Account identity and data actions (connections, import/export, deletion) SHALL
NOT appear in the Settings screen; they belong to the Account surface
(see `account/connections`, `account/data-controls`).

#### Scenario: No account actions in Settings
- **WHEN** the user browses every Settings section
- **THEN** no connection management, data export, or account deletion controls
  are present
