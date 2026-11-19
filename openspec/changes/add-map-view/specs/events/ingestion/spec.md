# Spec Delta — events/ingestion

## ADDED Requirements

### Requirement: Federated event locations keep coordinates
When an inbound ActivityPub event carries a location with coordinates (a
Mobilizon `Place`, a Gancio location, or any AS2 `Place` with
latitude/longitude), ingestion SHALL preserve those coordinates in the derived
`locations` payload alongside the normalized name and address text, so the
event appears on the map view. Locations without coordinates SHALL be indexed
text-only as today; unknown location shapes SHALL remain tolerated.

#### Scenario: Mobilizon place with coordinates
- **WHEN** a Mobilizon event whose `Place` carries latitude/longitude is
  ingested
- **THEN** the derived row's `locations` payload retains those coordinates and
  the event is placed on the map

#### Scenario: Text-only place
- **WHEN** an AP event's location has a name but no coordinates
- **THEN** the event is indexed with its text location, without coordinates, and
  is excluded from the map view

#### Scenario: No double geocoding
- **WHEN** an ingested event's location lacks coordinates
- **THEN** ingestion stores the text as-is and does not attempt to geocode it