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
users) and by kind: stories only, statuses only, or both.

#### Scenario: Person filter
- **WHEN** the user filters by person
- **THEN** only that author's group and statuses remain

#### Scenario: Kind filter
- **WHEN** the user filters by kind
- **THEN** non-matching kinds are excluded

### Requirement: Own stories management
The author SHALL see their own stories in the explorer including Never-stories
of any age, and separately the metadata of expired-deleted stories (creation
and expiry time) without resurrecting deleted media.

#### Scenario: Own active and Never-stories
- **WHEN** the author opens their own stories view
- **THEN** active and Never-stories are browsable and each shows its lifetime
  state

#### Scenario: Expired-deleted history
- **WHEN** a deadline story has been deleted post-expiry
- **THEN** only its metadata (creation and expiry time) remains listed

### Requirement: Flat sortable metadata
Explorer results SHALL expose flat sortable fields (author handle/display name,
creation time, expiry time) sourced from indexed columns.

#### Scenario: Client-side sort and filter
- **WHEN** the client sorts or filters
- **THEN** it operates on the flat fields the API returns with no nested
  payload parsing
