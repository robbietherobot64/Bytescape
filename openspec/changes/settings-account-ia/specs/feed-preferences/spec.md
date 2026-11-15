# Spec Delta — feed-preferences

## Purpose

Persistent feed behavior preferences: the default sort mode and the source mix
(the content-source filter) saved per account so the feed opens the way the
user wants it without re-configuring each visit.

## ADDED Requirements

### Requirement: Default sort preference
The user's default feed sort (e.g. newest-first vs engagement-ordered) SHALL be
a saved preference that the feed applies when a request does not specify a
sort. Changing it in Settings → Feed & sources persists per account.

#### Scenario: Saved sort applies
- **WHEN** a user whose saved default is newest-first opens the feed
- **THEN** the feed loads ordered newest-first without the user selecting a
  sort

#### Scenario: Explicit sort overrides for the session
- **WHEN** the user selects a different sort in the feed UI
- **THEN** the feed re-orders immediately and the saved default is unchanged
  until they save a new default

### Requirement: Source-mix preference
The user's content-source mix (which sources feed the stream — e.g. all, or a
subset of Bluesky and Mastodon/fediverse content) SHALL be a saved preference
that scopes feed requests by default. The preference feeds the existing feed
source-category filtering; a feed request may still override it for the
session.

#### Scenario: Saved mix scopes the feed
- **WHEN** a user whose saved source mix excludes one network opens the feed
- **THEN** the feed is scoped to the saved mix without the user setting a
  filter

#### Scenario: Saved on Account storage
- **WHEN** the user saves a source mix in Settings → Feed & sources and signs
  in on a new device
- **THEN** the feed opens scoped to the saved mix
