# Spec Delta — stories/ingestion

## Purpose

Defines how story and status records enter and leave the AppView derived index:
firehose ingestion into flat sortable storage, expiry enforcement, and deletion
of expired records.

## ADDED Requirements

### Requirement: Firehose ingestion of story records
The AppView consumer SHALL index `com.bytescape.story` create/update/delete
operations from the relay firehose into a stories index whose sortable keys
(author, creation time, expiry time) are flat columns, never JSONB-only.

#### Scenario: Story appears in the index
- **WHEN** a story record is created or updated on any PDS the relay serves
- **THEN** the stories index reflects it within a bounded delay (minutes)

#### Scenario: Story deletion
- **WHEN** a story record is deleted
- **THEN** it is removed from the index

### Requirement: Firehose ingestion of status records
The AppView consumer SHALL index `app.bsky.actor.status` records (one
self-keyed record per account) into a status index carrying author, status
text, and computed expiry.

#### Scenario: Status set or cleared
- **WHEN** an account sets or clears its status
- **THEN** the status index reflects the change within a bounded delay

#### Scenario: Status expiry
- **WHEN** a status record's duration has elapsed
- **THEN** it stops being served as active

### Requirement: Catch-up for pre-index stories
Active stories from authors a user follows SHALL appear in their story surfaces
even when created before the index saw them (consumer downtime, new user);
catch-up resolves the author's repository directly.

#### Scenario: Story predates index
- **WHEN** a user loads the rail and a followed author has an active story the
  index does not hold
- **THEN** that story is resolved from the author's repository and shown

### Requirement: Expiry enforcement at read time
Every stories read path SHALL exclude stories whose `expiresAt` has passed,
independently of deletion state.

#### Scenario: Expired rows never served
- **WHEN** any surface queries stories and an indexed row is past its expiry
- **THEN** the query-level filter excludes it

### Requirement: Deletion of expired deadline stories
A background job SHALL delete expired-deadline story records from authors'
repositories using the app's existing write authorization, and mark them
metadata-only in the index. Never-stories are untouched.

#### Scenario: Expired story is deleted
- **WHEN** a story's `expiresAt` passes and the author granted the app write
  access
- **THEN** within a day the record is deleted from the repository and reduced
  to metadata in the index

#### Scenario: Deletion failure stays hidden
- **WHEN** deletion fails (e.g., revoked authorization)
- **THEN** the story remains hidden by read-time expiry enforcement and the
  failure is logged for retry

### Requirement: No speculative format adapters
v1 SHALL ingest exactly `com.bytescape.story` and `app.bsky.actor.status` for
story surfaces; other apps' story-like collections are ignored until a named
adapter is added.

#### Scenario: Unknown collection appears
- **WHEN** an unrecognized custom collection appears on the firehose
- **THEN** it is ignored until a named adapter is added
