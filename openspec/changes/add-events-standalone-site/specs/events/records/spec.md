# Spec Delta — events/records

## Purpose

Defines what an event and an RSVP are: portable records in the participant's own
AT Protocol repository under the community-governed calendar lexicons — the same
records atmo.rsvp, OpenMeet, and the Smoke Signal archive read and write.

## ADDED Requirements

### Requirement: Event record schema
An event SHALL be a `community.lexicon.calendar.event` record (lexicon 1, key
`tid`) with the fields defined by the canonical lexicon: required `createdAt`
(RFC 3339) and `name`; optional `description`, `startsAt`, `endsAt`, `mode`
(inperson/virtual/hybrid), `status` (planned/scheduled/cancelled/postponed/
rescheduled), `locations` (union refs incl. address and geo), `uris` (array of
`{uri, name}`), and `rsvpExpected`. Bytescape SHALL NOT write fields outside the
lexicon and SHALL NOT fork a new event namespace.

#### Scenario: Valid event creation
- **WHEN** a user creates an event with a name, start time, and description
- **THEN** a `community.lexicon.calendar.event` record containing exactly those
  lexicon fields is written to the creator's repository and validates against
  the canonical schema

#### Scenario: Minimal event
- **WHEN** a user creates an event providing only `name` and `createdAt`
  (no times, no location)
- **THEN** the record is valid — the lexicon requires only those two fields

#### Scenario: No forked namespace
- **WHEN** the implementation defines any new event-shaped record type
- **THEN** it uses `community.lexicon.calendar.event` or a Lexicon
  Community-published extension, never a Bytescape-owned event NSID

### Requirement: Event image travels portably
The optional event image SHALL be carried as an entry of the record's `uris`
array (a resolvable image URL with a display `name`), so other apps at least
receive the link; Bytescape MAY additionally cache the image for its own
rendering. The image SHALL NOT exist only in Bytescape-side storage attached to
a row.

#### Scenario: Created event with image
- **WHEN** a user uploads an image while creating an event
- **THEN** the image URL appears in the record's `uris` and the event renders
  with the image on both Bytescape surfaces

#### Scenario: Event read by another app
- **WHEN** a conforming client other than Bytescape reads the event record
- **THEN** it receives the image URL in `uris` alongside the description

### Requirement: RSVP record schema
An RSVP SHALL be a `community.lexicon.calendar.rsvp` record in the RSVPer's
repository with required `subject` (strongRef to the event's at-URI) and
`status`. The UI's three responses map to lexicon tokens: **going →
`#going`**, **maybe → `#interested`**, **not going → `#notgoing`**.

#### Scenario: RSVP going
- **WHEN** a user responds "going" to an event
- **THEN** an RSVP record whose `subject` is that event's at-URI and whose
  `status` is `community.lexicon.calendar.rsvp#going` exists in the user's
  repository

#### Scenario: Maybe maps to interested
- **WHEN** a user responds "maybe"
- **THEN** the stored status is `community.lexicon.calendar.rsvp#interested`

#### Scenario: Subject identifies the event across apps
- **WHEN** another app reads the RSVP record
- **THEN** its `subject` strongRef resolves to the same event record regardless
  of which app created either record

### Requirement: Response change replaces, never duplicates
A user SHALL have at most one current RSVP per event: changing a response
replaces the previous RSVP record rather than adding a second one.

#### Scenario: Going then maybe
- **WHEN** a user changes their response from going to maybe
- **THEN** exactly one RSVP record for that user/event pair exists afterward,
  with status `#interested`

### Requirement: Dual write path
Records SHALL be written to the participant's own repository: native Bytescape
(did:web) users through the local PDS, linked Bluesky accounts through their
account's PDS using the stored OAuth session. A user's events and RSVPs follow
their identity wherever it lives.

#### Scenario: Native user creates an event
- **WHEN** a Bytescape-native user creates an event
- **THEN** the record is written to their local PDS repository

#### Scenario: Linked Bluesky user RSVPs
- **WHEN** a user signed in via a linked Bluesky account RSVPs to an event
- **THEN** the RSVP record is written to their Bluesky account's PDS through
  the linked-account write path

#### Scenario: Write failure is surfaced
- **WHEN** the repository write fails (expired session, revoked scope, PDS down)
- **THEN** the action fails visibly with an error, no local-only event or RSVP
  is silently substituted, and nothing appears in browse that does not exist as
  a record

### Requirement: Portability
Events and RSVPs SHALL live in their owners' repositories and follow their
DIDs; any conforming client can read them without Bytescape.

#### Scenario: Account migration
- **WHEN** an account migrates to another PDS
- **THEN** its event and RSVP records migrate with the repository and remain
  resolvable by their original at-URIs

### Requirement: Legacy record tolerance
The index SHALL also ingest the legacy Smoke Signal NSID
`events.smokesignal.Event` records still present on the network, mapping their
fields (name, times, description, location) into the same derived shape — read
tolerance only; Bytescape writes only the community lexicons.

#### Scenario: Legacy record appears
- **WHEN** the firehose carries an `events.smokesignal.Event` record
- **THEN** it is indexed and browsable with its original author attribution

#### Scenario: No legacy writes
- **WHEN** Bytescape creates or updates any event
- **THEN** the record's NSID is `community.lexicon.calendar.event`, never the
  legacy Smoke Signal NSID
