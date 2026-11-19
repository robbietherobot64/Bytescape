# Spec Delta — events/records

## MODIFIED Requirements

### Requirement: Event record schema
An event SHALL be a `community.lexicon.calendar.event` record (lexicon 1, key
`tid`) conforming to the canonical Lexicon Community schema: required
`createdAt` (RFC 3339) and `name`; optional `description`, `startsAt`,
`endsAt`, `mode`, `status`, `locations`, `uris`, and `rsvpExpected`. Bytescape
SHALL NOT write fields outside the lexicon and SHALL NOT fork a Bytescape-owned
event namespace.

When creation resolves the entered venue to coordinates, the event's `locations`
SHALL carry the structured `{name, lat, lng}` place the events wiki spec
promises: a `community.lexicon.location.geo` entry with WGS84
latitude/longitude, with the venue name recorded alongside it in `locations`.
The `event#uri` OpenStreetMap-search entry SHALL be written only when no
coordinates resolve (empty venue or geocoding failure), where it remains the
display fallback.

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

#### Scenario: Geocoded venue writes structured coordinates
- **WHEN** a user creates an event whose venue resolves to a point
- **THEN** the record's `locations` contains a `community.lexicon.location.geo`
  entry with the venue's latitude/longitude plus the venue name, and no
  OSM-search fallback entry is written

#### Scenario: Geocode failure keeps the fallback
- **WHEN** the venue text cannot be resolved to coordinates
- **THEN** the record keeps the named `event#uri` OSM-search entry and the event
  is still created without error

## ADDED Requirements

### Requirement: Venue geocoding at event creation
When an event is created with venue text, the server SHALL resolve it to WGS84
coordinates with a forward geocoder at create time only — one server-side call
per creation, rate-limited to the geocoder's usage policy — and store them in
the derived index's existing `locations` payload, so no schema migration is
required. Browse and display paths MUST NOT call the geocoder, and geocoding
failure MUST NOT fail creation.

#### Scenario: Coordinates are indexed at create
- **WHEN** an event is created with a resolvable venue
- **THEN** the derived index row carries the coordinates in its `locations`
  payload and the map view can place the event

#### Scenario: Unresolvable venue is text-only
- **WHEN** the geocoder returns no result for the entered venue
- **THEN** the event is created with text-only location and no creation error

#### Scenario: No browse-time geocoding
- **WHEN** any user opens the events list or map
- **THEN** no geocoding request is made and events render from stored data only