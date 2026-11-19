# Spec Delta — classifieds

## ADDED Requirements

### Requirement: Listing location capture
The listing create API SHALL accept an optional free-text location (venue or city) and the Exchange
composer SHALL expose a matching field. The text SHALL be stored as the listing's `location_text`
and realizes the "optional location" field of the Listing content fields requirement. A listing
MUST remain valid and creatable without a location.

#### Scenario: Create with a location
- **WHEN** a user submits a listing with the location "Neue Nationalgalerie, Berlin"
- **THEN** the listing is created and its cards and detail view display that location text

#### Scenario: Create without a location
- **WHEN** a user submits a listing leaving the location field empty
- **THEN** the listing is created normally and renders without a location line

### Requirement: Listing locations are geocoded at create time only
When a listing carries location text, the server SHALL resolve it to WGS84 coordinates with a
forward geocoder at create time only — one server-side call per creation, rate-limited to the
geocoding service's usage policy — and store latitude, longitude and geohash on the listing row
alongside `location_text`. Browse and display paths MUST NOT call the geocoder. If geocoding fails
or resolves nothing, the listing SHALL still be created with text-only location, without error.

#### Scenario: Geocode succeeds
- **WHEN** a listing is created with resolvable location text
- **THEN** the row carries the geocoded coordinates and the existing lat/lng/radius browse
  parameters match the listing

#### Scenario: Geocode failure does not block creation
- **WHEN** the geocoder is unreachable or returns no result for the entered text
- **THEN** the listing is created with `location_text` only, its coordinates stay null, and the
  user sees no creation error

#### Scenario: Browse never geocodes
- **WHEN** any user browses or searches listings
- **THEN** no geocoding request is made and listings render from stored data only

### Requirement: Exchange map view
The Exchange screen SHALL offer a map/list toggle. The map SHALL show the current
browse result set — same filters and the existing lat/lng/radius query
parameters — as pins via the shared map component, and SHALL render identically
wherever the Exchange surface mounts. Listings without coordinates SHALL appear
in the list view only, and the map view SHALL state that exclusion.

#### Scenario: Toggle preserves the result set
- **WHEN** a user filters to a category and switches from list to map
- **THEN** the map shows exactly the filtered listings that have coordinates, in the same
  viewport-independent set

#### Scenario: Coordinate-less listing is list-only
- **WHEN** a listing has location text but no coordinates (geocoding failed at create)
- **THEN** it renders in the list view and is absent from the map view, which discloses the
  exclusion

### Requirement: Approximate pin display and pin cards
Map pins SHALL show **approximate** locations only: the geocoded venue/city-level
point and the listing's location text, never precise street addresses or home
coordinates. Pins at the same location SHALL group: clicking a grouped pin
reveals the card(s) of every listing at that location, and each card SHALL open
the existing listing detail.

#### Scenario: Approximate display
- **WHEN** a listing's pin is shown
- **THEN** it is placed at the geocoded venue/city-level point with the location text, and no
  precise street address or home coordinate is exposed

#### Scenario: Same-location group opens all cards
- **WHEN** two listings are geocoded to the same point and the user clicks that pin
- **THEN** the cards of both listings are revealed at the pin, and each card opens its own listing
  detail