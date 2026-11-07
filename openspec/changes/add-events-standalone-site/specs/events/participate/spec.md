# Spec Delta — events/participate

## Purpose

Authenticated participation: creating events and RSVPing, which write real
records (events/records), plus the retained reactions and comments re-keyed to
at-URIs.

## ADDED Requirements

### Requirement: Create event
A signed-in user SHALL be able to create an event with: name (required),
description, start/end time, location, mode (in-person/virtual/hybrid), and an
optional image. Submitting writes the `community.lexicon.calendar.event`
record to the creator's repository (events/records dual write path); the event
then appears in browse via the index. The create form is available on both
surfaces through the shared package.

#### Scenario: Successful creation
- **WHEN** a signed-in user submits a valid event form
- **THEN** the record exists on their PDS, the new event appears at the top of
  Upcoming on both apps, and the creator is its author

#### Scenario: Creation failure is not silent
- **WHEN** the repository write fails
- **THEN** the user sees an error, the form state is preserved for retry, and
  the event does not appear in browse

#### Scenario: Validation errors
- **WHEN** the form is submitted without a name or with an end time before the
  start time
- **THEN** submission is rejected with a field-level message and no record is
  written

#### Scenario: Signed-out creation attempt
- **WHEN** a logged-out visitor triggers create
- **THEN** they are prompted to sign in first; no partial record is written

### Requirement: RSVP
A signed-in user SHALL be able to respond **going / maybe / not going** to any
event; the response writes (or replaces) their `community.lexicon.calendar.rsvp`
record and the change is reflected in counts and their own status on both
apps. Signed-out visitors see the RSVP control prompting sign-in.

#### Scenario: RSVP going
- **WHEN** a signed-in user taps going
- **THEN** their RSVP record lands on their PDS, the event's going count
  increments, and the control shows their choice persistently

#### Scenario: Changing response
- **WHEN** a user changes maybe → going
- **THEN** one RSVP record exists for them, counts move accordingly on both
  apps

#### Scenario: RSVP without sign-in
- **WHEN** a logged-out visitor taps an RSVP option
- **THEN** a sign-in prompt appears and no write occurs

### Requirement: Reactions and comments retained, keyed by at-URI
The existing event reactions (emoji) and threaded comments SHALL continue to
work, keyed by the event's at-URI instead of a local UUID: counts, authorship,
and the viewer's own reaction resolve per event on both surfaces. Comment
records remain Bytescape-side rows (the calendar lexicons define no comment
type) attached to the event's at-URI — deleting an event (record deleted)
removes its reactions and comments from every surface.

#### Scenario: Reaction on a network event
- **WHEN** a user reacts to an event created on atmo.rsvp
- **THEN** the reaction counts against that event's at-URI and shows in detail
  on both apps

#### Scenario: Event deletion cascades presentation
- **WHEN** an event record is deleted
- **THEN** its comments and reaction counts no longer render anywhere

### Requirement: Owner identity for author-only actions
Actions available only to an event's creator (cancel/delete semantics living on
the record) SHALL be gated by DID match against the record's author — never by
Bytescape-local ownership rows.

#### Scenario: Non-author cannot delete
- **WHEN** a user who is not the record's author attempts an author-only action
- **THEN** it is denied regardless of any local row state

#### Scenario: Author identity follows the record
- **WHEN** an event's author opens it from any Bytescape surface
- **THEN** author-only controls appear for them because their DID matches the
  record's `did` — no local ownership table is consulted
