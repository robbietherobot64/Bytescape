# Spec Delta — stories/ingestion

## Purpose

Defines how story and status records enter and leave the AppView derived index:
firehose ingestion into flat sortable storage, interaction indexing, and the
expiry transition into the private archive.

## ADDED Requirements

### Requirement: Firehose ingestion of story records
The AppView consumer SHALL index `com.bytescape.story` create/update/delete
operations from the relay firehose into a stories index whose sortable keys
(author, creation time, expiry time, scheduled start, pinned) are flat
columns, never JSONB-only.

#### Scenario: Story appears in the index
- **WHEN** a story record is created or updated on any PDS the relay serves
- **THEN** the stories index reflects it within a bounded delay (minutes)

#### Scenario: Story deletion
- **WHEN** a story record is deleted
- **THEN** it is removed from the index

### Requirement: Firehose ingestion of status records
The AppView consumer SHALL index `app.bsky.actor.status` records (one
self-keyed record per account) into a status index carrying author, status
text, computed expiry, and any embedded external link (music links such as
SoundCloud/Bandcamp).

#### Scenario: Status set or cleared
- **WHEN** an account sets or clears its status
- **THEN** the status index reflects the change within a bounded delay

#### Scenario: Status expiry
- **WHEN** a status record's duration has elapsed
- **THEN** it stops being served as active

#### Scenario: Embedded link captured
- **WHEN** a status record carries an external embed (e.g., a SoundCloud or
  Bandcamp link)
- **THEN** the indexed status retains the link for the card's music player

### Requirement: Interaction indexing for stories
Emoji reactions, reposts (reshare), and reply posts (comments) whose subject or
parent is a story record SHALL be indexed and counted on that story exactly as
post interactions are — the same mechanisms, no story-specific interaction
format.

#### Scenario: Reaction or reshare on a story
- **WHEN** an interaction record targets a story URI
- **THEN** the story's counts and interaction lists reflect it within a bounded
  delay

#### Scenario: Comment on a story
- **WHEN** a reply post references a story as parent
- **THEN** it is indexed as that story's comment thread

### Requirement: Catch-up for pre-index stories
Active stories from authors a user follows SHALL appear in their story surfaces
even when created before the index saw them (consumer downtime, new user);
catch-up resolves the author's repository directly.

#### Scenario: Story predates index
- **WHEN** a user loads the rail and a followed author has an active story the
  index does not hold
- **THEN** that story is resolved from the author's repository and shown

### Requirement: Expiry enforcement at read time
Every social stories read path SHALL exclude stories whose `expiresAt` has
passed and stories whose `activeFrom` has not yet arrived, independently of
archive state.

#### Scenario: Expired rows never served socially
- **WHEN** any social surface queries stories and an indexed row is past its
  expiry
- **THEN** the query-level filter excludes it

#### Scenario: Scheduled rows not yet served
- **WHEN** any social surface queries stories and a row's `activeFrom` is in
  the future
- **THEN** the query-level filter excludes it (the author still sees it as
  scheduled in their own stories view)

### Requirement: Expiry transition to private archive
A background job SHALL transition expired-deadline stories: copy media to
app-controlled storage, persist the private archive item, delete the public
record from the author's repository (using existing write authorization), and
reduce the index row to archived metadata. Never-stories are untouched.

#### Scenario: Expired story is archived
- **WHEN** a story's `expiresAt` passes and storage succeeds
- **THEN** within a day the public record is gone from the repository, the
  archive holds the content owner-only, and the index row is metadata-only

#### Scenario: Transition failure stays hidden
- **WHEN** any transition step fails (revoked authorization, storage error)
- **THEN** the story remains hidden by read-time expiry enforcement, the
  failure is logged for retry, and no partial state serves content publicly

### Requirement: No speculative format adapters
v1 SHALL ingest exactly `com.bytescape.story` and `app.bsky.actor.status` for
story surfaces; other apps' story-like collections are ignored until a named
adapter is added.

#### Scenario: Unknown collection appears
- **WHEN** an unrecognized custom collection appears on the firehose
- **THEN** it is ignored until a named adapter is added
