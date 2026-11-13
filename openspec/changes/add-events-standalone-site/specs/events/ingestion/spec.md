# Spec Delta — events/ingestion

## Purpose

How calendar records enter and leave Bytescape's derived index: a firehose arm
that keys everything by at-URI so both surfaces (standalone site and main app)
serve identical, current data without owning the source of truth.

## ADDED Requirements

### Requirement: Derived index keyed by at-URI
The events index SHALL be derived state keyed by the record's at-URI
(`at://did/collection/rkey`), not by any Bytescape-local identifier. Every
listed event exposes its at-URI as the stable `id` in API responses. Deleting
the underlying record removes it from the index; there is no event in browse
without a record behind it.

#### Scenario: API exposes at-URI as id
- **WHEN** any client requests the event list or an event detail
- **THEN** each event's `id` is its at-URI

#### Scenario: Record deleted on PDS
- **WHEN** an author deletes an event record (firehose `#delete`)
- **THEN** the event disappears from every browse surface on both apps

#### Scenario: No phantom rows
- **WHEN** a browse query runs
- **THEN** every returned event corresponds to a currently existing record

### Requirement: Firehose ingestion of calendar collections
A background consumer arm SHALL ingest `community.lexicon.calendar.event`,
`community.lexicon.calendar.rsvp`, and legacy `events.smokesignal.Event` from
the relay firehose into flat, indexed columns (start/end time, name, author
DID, mode, status, location text, created time), following the `appview_posts`
conventions: every sortable or filterable key is a column, never a JSONB-only
scan.

#### Scenario: Network event appears
- **WHEN** atmo.rsvp (or any app) creates an event on the network
- **THEN** it appears in the Bytescape index with flat-column fields populated
  within firehose latency

#### Scenario: Filtering uses indexes
- **WHEN** browse queries filter by time range or search by name
- **THEN** queries hit btree/GIN indexes on the derived columns — no sequential
  scan of the post table, no regex scans

### Requirement: Non-content namespaces are never indexed
Records in chat or social-graph namespaces SHALL NEVER be written to the
events index, regardless of record shape — chat in any namespace is never
content (documented ingestion pitfall).

#### Scenario: Excluded namespaces
- **WHEN** a record arrives in a chat or social-graph namespace
- **THEN** it is never written to the events index

### Requirement: Topic derivation matches the feed's canonical rule
The derived `topics` column SHALL follow the same matching rule the main
feed's topic index uses (migrations 064/068): vocabulary **tags** match only
as `#tag` hashtag tokens, **keywords** as whole words, both boundary-checked.
A tag SHALL NOT match its bare word in incidental prose, and a topic family
SHALL NOT leak across sibling tags. Recall belongs in `keywords`, not in
bare-word tag matching.

#### Scenario: Incidental prose does not claim a topic
- **WHEN** an event's description says "a creative environment"
- **THEN** it does NOT derive the `climate` topic (tag `environment` needs
  the `#environment` hashtag)

#### Scenario: Prose keyword still matches
- **WHEN** an event's name says "Skateboard meetup"
- **THEN** it derives the `skateboarding` topic via the keyword `skateboard`

#### Scenario: Place names do not claim topics
- **WHEN** an event's location is "Garden Layout, Bengaluru"
- **THEN** it does NOT derive the `gardening` topic

### Requirement: RSVP rollup
RSVP records SHALL be aggregated per event (counts by status, keyed by RSVP
author DID) so event detail and browse cards can show going/interested counts
without reading individual records at request time. The viewer's own RSVP status
SHALL resolve from their RSVP record for that event.

#### Scenario: Counts update on RSVP
- **WHEN** a user's RSVP record lands on the firehose
- **THEN** that event's going/interested counts reflect it on next read

#### Scenario: Own status resolves across devices
- **WHEN** a user who RSVPed opens the event from any device on either app
- **THEN** their current response is shown

### Requirement: Attribution stays truthful
Indexed events SHALL carry their original author's DID and resolved handle; the
site SHALL present events as authored by their record's author, never by
Bytescape. Authors without a resolvable handle render honestly (DID or profile
link), never as a fabricated username.

#### Scenario: Foreign event authorship
- **WHEN** an event created on atmo.rsvp by another user is shown
- **THEN** its displayed author is that user (handle or DID fallback), linked
  to their profile

#### Scenario: Unresolvable handle
- **WHEN** an author's handle cannot be resolved at read time
- **THEN** the event shows the author's DID (or last-known handle) rather than
  inventing a name — the documented "DID-only feeds" pitfall is not repeated

### Requirement: Pre-existing records are usable at launch
The ~257 `community.lexicon.calendar`-family records already ingested into the
index during the reverted experiment SHALL be present and browsable at launch —
either preserved through the schema transition or re-ingested by backfill — and
a historical backfill SHALL catch up on events predating the consumer's start
cursor.

#### Scenario: Launch content
- **WHEN** the standalone site first deploys
- **THEN** previously ingested events are browsable, not an empty index

#### Scenario: Historical catch-up
- **WHEN** the consumer starts with no cursor
- **THEN** a bounded backfill (bounded per-author fetches, documented
  index-first patterns) brings in existing calendar records rather than
  indexing only events created after launch

### Requirement: Ordering and dedup
Ingestion SHALL be idempotent: replaying the same record updates the same index
row (upsert by at-URI + CID) and never duplicates it. Upcoming listings order
by start time; past listings order by start time descending; ties break
deterministically (created time, then at-URI).

#### Scenario: Replay is idempotent
- **WHEN** the same commit is consumed twice
- **THEN** exactly one index row exists for that at-URI

#### Scenario: Stable pagination
- **WHEN** a client pages through upcoming events
- **THEN** ordering is stable across pages with no skips or repeats from ties
