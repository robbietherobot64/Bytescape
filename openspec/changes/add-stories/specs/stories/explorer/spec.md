# Spec Delta — stories/explorer

## Purpose

Defines the global Stories explorer: the one surface where users freely sort and
filter stories by person, kind, and status — the flexible browsing the rail
deliberately does not provide.

## ADDED Requirements

### Requirement: Explorer entry and scope
The Stories explorer SHALL be reachable from the Feed screen and list all
currently active story groups and statuses for the user's circle, beyond the
rail's head-limited ordering, each showing author, story age, and remaining
lifetime.

#### Scenario: Explorer opens
- **WHEN** a user opens the explorer
- **THEN** they see all currently active story groups for their circle with
  author, age, and remaining lifetime per group

### Requirement: Sorting
The explorer SHALL support sorting by most recent story and by author name.

#### Scenario: Sort applies
- **WHEN** the user picks a sort
- **THEN** the listing re-orders immediately with stable results

### Requirement: Filtering
The explorer SHALL support filtering by person (search over followed/matched
users) and by kind: media stories, text status cards, or both.

#### Scenario: Person filter
- **WHEN** the user filters by person
- **THEN** only that author's items remain

#### Scenario: Kind filter
- **WHEN** the user filters by kind
- **THEN** items of non-matching kinds are excluded

### Requirement: Own stories management
The author SHALL see their own stories in the explorer across all states:
active, scheduled (not yet live), Never-stories of any age, and archived
(expired) items with reshare and permanent-delete affordances per
stories/archive.

#### Scenario: Own stories across states
- **WHEN** the author opens their own stories view
- **THEN** active, scheduled, Never, and archived stories are browsable, each
  showing its lifetime and state, with reshare-from-archive and permanent
  deletion available on archived items

### Requirement: Flat sortable metadata
Explorer results SHALL expose flat sortable fields (author handle/display name,
creation time, expiry time) sourced from indexed columns.

#### Scenario: Client-side sort and filter
- **WHEN** the client sorts or filters
- **THEN** it operates on the flat fields the API returns with no nested
  payload parsing
