# Spec Delta — events

## Purpose

Events carry real, protocol-correct places: published geo/address in
`community.lexicon.calendar.event.locations`, indexed coordinates for map/radius/distance, and
ActivityPub event locations ingested from Mobilizon/Gancio.

## ADDED Requirements

### Requirement: Event records carry real locations
Creating an event with a resolved place SHALL write one or more `community.lexicon.location.*`
objects into `locations`: `geo` for coordinates and `address` when the author supplied structured
address fields. The legacy `event#uri` OpenStreetMap-search entry SHALL be written only when no
place resolves, or retained as an additional fallback link for compatibility. The event's public
record MUST NOT contain a street address unless the author opted into an address.

#### Scenario: Geocoded venue
- **WHEN** an author selects a geocoded venue
- **THEN** the event record's `locations` contains a `community.lexicon.location.geo` entry with the
  venue point and the venue name

#### Scenario: Unresolved text
- **WHEN** the author types a venue that the geocoder cannot resolve and declines to pick a point
- **THEN** the record keeps the named `event#uri` fallback and the event is still created

#### Scenario: Address opt-in
- **WHEN** the author enables the precise address option
- **THEN** the record includes `community.lexicon.location.address` fields and the UI warns that the
  record is public

### Requirement: Derived index exposes coordinates
The event index SHALL store numeric latitude/longitude, a geohash, the precision marker, and the
searchable location text for every event whose record carries a point. The index MUST remain
reconstructible from protocol records, and a missing point MUST leave all coordinate columns null
rather than zero.

#### Scenario: Index from record
- **WHEN** an event with a geo location is indexed
- **THEN** the index row has latitude/longitude and the map can place it

#### Scenario: No point is not zero
- **WHEN** an event has only text
- **THEN** its coordinate columns are null and it is excluded from map results

### Requirement: Events map, radius and distance
The Events surface SHALL offer a list/map toggle, a radius filter (1–100 km, default 25) and a
distance sort when a reference location exists. The map SHALL cluster markers and open the existing
event detail view. Source scoping (Home/Following/Feeds/Hashtags) SHALL apply identically to map and
list results.

#### Scenario: Map respects source scope
- **WHEN** the viewer opens the Hashtags tab and switches to map
- **THEN** only events from that scope are mapped

#### Scenario: Radius in a city
- **WHEN** the viewer sets a 10 km radius around a city centre
- **THEN** only events with points inside the radius are listed and mapped

### Requirement: ActivityPub event locations
Inbound AP `Event` objects SHALL be indexed with their `location` `Place` and schema.org-style
address fields when present. Gancio's instance-level `Event` publishing and Mobilizon's `Place` +
`PostalAddress` SHALL both map into the same place model. Unknown location shapes SHALL be
tolerated with the event indexed text-only.

#### Scenario: Mobilizon event with address
- **WHEN** a Mobilizon event with `Location: {Place + PostalAddress}` is ingested
- **THEN** the event has a point and address fields in the index and appears on the map

#### Scenario: Unknown location shape
- **WHEN** an AP event's location lacks coordinates and structured fields
- **THEN** the event is indexed with its text location and no map marker

### Requirement: Text search remains first-class
Events without a point SHALL remain findable by the existing text location search and SHALL NOT be
silently dropped when a radius filter is active; the filtered view SHALL state that text-only events
are excluded.

#### Scenario: Text-only event with radius
- **WHEN** a radius filter is active and an event has no point
- **THEN** it is excluded from the radius results and the UI discloses that exclusion
