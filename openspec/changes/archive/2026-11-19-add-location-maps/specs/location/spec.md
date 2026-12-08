# Spec Delta — location

## Purpose

One place model shared by Classifieds and Events: protocol-correct publication, privacy-preserving
precision, cached geocoding, and map/distance behavior that degrades honestly to text.

## ADDED Requirements

### Requirement: Normalized place
A place SHALL consist of a display name, optional `lat`/`lng` (WGS84 decimal degrees), an optional
geohash, an optional precision marker (`coarse` | `precise`), and optional structured address fields
(street, locality, region, postal code, country). Records MUST carry the protocol-native
representation; the normalized numeric form exists only in the derived index.

#### Scenario: Place with only text
- **WHEN** an author enters a venue name and the geocoder returns no match
- **THEN** the place is stored text-only and the record is valid

#### Scenario: Place with a point
- **WHEN** an author selects a geocoded suggestion
- **THEN** the record carries a geo representation and the index stores numeric coordinates

### Requirement: AT Protocol location representation
AT records SHALL use the `community.lexicon.location.*` objects: `geo` for a coordinate (latitude
and longitude as decimal-degree strings, WGS84), `address` for structured street data, `hthree` for a
cell, and `fsq` only when a Foursquare place id is genuinely known. A record SHALL NOT mix
representations that contradict each other; when both `geo` and `address` are present they MUST
describe the same place.

#### Scenario: Geo coordinates are strings
- **WHEN** a listing or event record is written with a point
- **THEN** `community.lexicon.location.geo` carries `latitude`/`longitude` as strings, not numbers

#### Scenario: Contradictory representations rejected
- **WHEN** a submitted place carries a geo point far from its structured address
- **THEN** the write is rejected with a validation error

### Requirement: ActivityPub location representation
Published AP objects SHALL carry `location` as an ActivityStreams `Place` with `name`,
`latitude`, `longitude` and, when the author provided one, a schema.org-style `address`
(`PostalAddress` fields). Inbound AP `Event`/`Proposal` locations SHALL be read from that shape;
unknown location properties SHALL be ignored, not rejected.

#### Scenario: AP place published
- **WHEN** a local listing or event with a point is federated
- **THEN** its AP object's `location` is a `Place` with numeric latitude/longitude and a name

#### Scenario: Mobilizon event ingested
- **WHEN** an AP `Event` carries a `Place` with `PostalAddress`
- **THEN** the event is indexed with a point and the address fields available

### Requirement: Privacy-preserving precision
The default publication SHALL be a coarse point (geohash precision 6, approximately 1.2 km). A
precise point or street address SHALL require explicit author opt-in, and the composer MUST warn that
protocol records are public and permanent. The index MUST NOT expose a finer geohash than the record
declares, and MUST truncate any external geohash to 6 characters before indexing or display.

#### Scenario: Default create
- **WHEN** an author supplies a place and does not opt into precise location
- **THEN** the published point is coarse and the address is not published

#### Scenario: Precise opt-in
- **WHEN** the author explicitly enables precise location
- **THEN** the record carries the precise point and the UI shows the warning that it is public

#### Scenario: External finer geohash
- **WHEN** an inbound record carries a geohash longer than 6 characters
- **THEN** it is truncated to 6 before indexing and display

### Requirement: Geocoding is cached and bounded
Server-side geocoding SHALL use a configured provider with a hard timeout, a request rate limit, a
positive cache keyed by normalized query, and a negative cache for misses. Geocoding failure MUST NOT
fail the author's write or block a browse request.

#### Scenario: Repeat query
- **WHEN** ten users search the same place text
- **THEN** the provider is queried at most once within the cache window

#### Scenario: Provider outage
- **WHEN** the geocoder is unreachable
- **THEN** text-only places continue to work, map view shows what it has, and no request hangs

### Requirement: Map rendering contract
A section with mapped places SHALL offer a list/map toggle. The map SHALL render only records with a
point, cluster markers at low zoom, show attribution, and open the same detail view as the list. A
map MUST NOT be the only way to reach content.

#### Scenario: Mixed records
- **WHEN** a category contains records with and without points
- **THEN** the map shows only those with points and the list shows all records

#### Scenario: No points
- **WHEN** no record in scope has a point
- **THEN** the map view explains that no locations are available instead of rendering a world map

### Requirement: Distance and radius semantics
Distance filters SHALL operate on the great-circle distance between the reference point and the
record point. Radius SHALL be user-adjustable within 1–100 km with a default of 25 km. Distance sort
SHALL be offered only when a reference location exists (browser permission or a saved area); without
one it SHALL be disabled with a user-visible explanation. Sorting MUST be deterministic for ties.

#### Scenario: Radius filter
- **WHEN** the viewer sets a 10 km radius around a point
- **THEN** only records with a point within 10 km are returned, and text-only records are excluded
  from that filtered view with a visible note

#### Scenario: No reference location
- **WHEN** the viewer has not granted a reference location
- **THEN** distance sort is disabled and the other sorts remain available

### Requirement: Legacy and missing places
Records without a point SHALL remain valid and searchable by text. Existing events whose record
carries the legacy OpenStreetMap search link SHALL keep that link as a fallback and MUST NOT be
rewritten destructively; a backfill may add points only where the text resolves unambiguously.

#### Scenario: Legacy event
- **WHEN** an event predates geo writes and has no point
- **THEN** it appears in the list, its text location searches, and its detail offers the OSM link

#### Scenario: Backfill is additive
- **WHEN** the backfill geocodes an old event
- **THEN** it updates the derived index only; the user's record is unchanged

### Requirement: Tile and geocoder attribution
Map and geocoding surfaces SHALL display the provider attribution and SHALL NOT include third-party
tracking scripts. Tile usage MUST respect the provider's usage policy.

#### Scenario: Attribution visible
- **WHEN** a map renders
- **THEN** OpenStreetMap attribution is visible
