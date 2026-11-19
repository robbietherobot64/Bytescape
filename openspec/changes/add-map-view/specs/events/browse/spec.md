# Spec Delta — events/browse

## MODIFIED Requirements

### Requirement: Event detail
Each event SHALL have a detail surface showing: name, description, start/end
times in the viewer's local timezone, location (name/address as recorded),
mode (in-person/virtual/hybrid), status (rendering `cancelled`/`postponed`/
`rescheduled` distinctly from `scheduled`), original author with profile link,
image (from `uris` when present), RSVP counts, the viewer's own RSVP status
when known, and reaction/comment counts with the existing interaction UI.

The location row SHALL render the recorded structured location (name, and
address when recorded) and, when coordinates are present, a "View on map" link
that opens the location on OpenStreetMap in a new tab. Without coordinates the
location renders as text only, with no map link.

#### Scenario: Full detail
- **WHEN** a user opens an event
- **THEN** all recorded fields above render, times converted to local time

#### Scenario: Cancelled event is honest
- **WHEN** an event's record status is `cancelled`
- **THEN** the detail (and its list card) visibly marks it cancelled — it is
  not presented as still scheduled

#### Scenario: Cross-linked event
- **WHEN** an event was created on atmo.rsvp
- **THEN** its detail links to its at-URI/source so users can open it in other
  apps

#### Scenario: View on map
- **WHEN** a user opens an event whose location carries coordinates
- **THEN** the location row shows the "View on map" link and it opens the
  event's location on OpenStreetMap in a new tab

#### Scenario: Text-only location
- **WHEN** an event has a venue name but no coordinates
- **THEN** the location row renders the text and no "View on map" link

## ADDED Requirements

### Requirement: Events map view
The Events screen SHALL offer a map/list toggle showing the current listing
result set — same source scope, status tab, search and filters — as pins via the
shared map component, behaving identically on the standalone events site and the
main app. Events without coordinates in their `locations` payload SHALL be
excluded from the map view while the list view remains unchanged, and the map
view SHALL state that exclusion.

#### Scenario: Toggle preserves scope and filters
- **WHEN** a viewer is on the Hashtags tab with a date filter and switches to
  map
- **THEN** the map shows exactly the scoped, filtered events that have
  coordinates

#### Scenario: Coordinate-less events are map-excluded only
- **WHEN** an event has only a text location
- **THEN** it appears in the list view and is absent from the map view, which
  discloses the exclusion

#### Scenario: Identical map on both hosts
- **WHEN** the map is opened on events.bytescape.social and in the main app
- **THEN** both render the same pins and interactions from the same API

### Requirement: Map pins reveal cards at a location
Pins at the same location SHALL group: clicking a pin SHALL reveal the card(s) of
every event at that location, and each card SHALL open the existing event detail
view.

#### Scenario: Same-location group opens all cards
- **WHEN** two events share a location point and the viewer clicks that pin
- **THEN** the cards of both events are revealed at the pin, and each card opens
  its own event detail