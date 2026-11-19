# Proposal — add-map-view

## Why

Events and Classifieds both carry place data but neither can show it: there is no map anywhere in
Bytescape. The wiki spec already promises structured `{name, address, lat, lng}` event locations and
a "View on map" link (`wiki/design/screens/events.md`), but event creation writes only an
OpenStreetMap search URL with no coordinates, and classified listings get coordinates only from
federated imports — the create path has no location field at all. A map view is the fastest way to
make both sections discoverable by place.

## What Changes

- **Classifieds location capture**: `CreateListingRequest` gains an optional free-text location
  (venue/city) and the Exchange composer gains a matching field. At create time the server geocodes
  the text server-side and stores `lat`, `lng`, `geohash`, `location_text` on the existing
  `classified_listings` columns (`migrations/104_classifieds.sql` — no schema change). If geocoding
  fails the listing is created text-only, with no creation error. Geocoding never runs at browse
  time.
- **Events place coordinates**: the create path geocodes the existing free-text venue field and
  writes a structured `community.lexicon.location.geo` entry (name + WGS84 lat/lng) into the
  record's `locations`, keeping the OSM-search `event#uri` entry only as the fallback when no
  coordinates resolve; federated ingest stops discarding Mobilizon/Gancio `Place` coordinates.
  Coordinates are read from the existing `calendar_events.locations` JSONB — no schema migration.
- **Map view**: a shared Leaflet + OpenStreetMap raster-tile map wrapper (no API key, ~40 KB) used
  by both workspaces — Events (via `packages/events-ui`, mounted by `apps/web` and `apps/events`)
  and Exchange (`apps/web/src/screens/ExchangeScreen.tsx`). Each screen gets a map/list toggle;
  pins cluster and group by location; clicking a pin reveals the event/classified card(s) at that
  location, each opening its existing detail view. Events without coordinates are excluded from the
  map (list view unchanged); classified pins show approximate, venue/city-level locations only.

## Capabilities

### New Capabilities

None. All deltas extend capabilities introduced by in-flight changes (`add-classifieds`,
`add-events-standalone-site`).

### Modified Capabilities

- `classifieds` (introduced by `add-classifieds`) — **ADDED** requirements: location capture at
  create, create-time geocoding with graceful degradation, and the Exchange map view (approximate
  pins, pin → card(s)). These realize the "optional location" field already promised by the
  Listing content fields requirement.
- `events/records` (introduced by `add-events-standalone-site`) — **MODIFIED** "Event record
  schema": resolved places carry `community.lexicon.location.geo` coordinates in `locations`
  (the wiki-promised structured location); the OSM-search `event#uri` entry degrades to fallback
  when geocoding fails.
- `events/browse` (introduced by `add-events-standalone-site`) — **MODIFIED** "Event detail":
  structured location display plus a "View on map" link when coordinates are present. **ADDED**
  "Events map view": map/list toggle, coordinate-less events excluded from the map only, pin →
  card(s) at the location.
- `events/ingestion` (introduced by `add-events-standalone-site`) — **ADDED** requirement:
  federated event locations keep their coordinates through ingest normalization.

## Decisions (owner-approved, 2026-11-19)

Map decisions — fixed requirements:

1. Classified listings display **approximate** location on the map: geocoded venue/city-level
   points, never precise home coordinates (privacy default).
2. Clicking a pin reveals the event/classified card(s) at that location; each card opens its
   existing detail view.
3. Events without coordinates are excluded from the map view; the list view is unchanged.
4. Map entry point is a map/list toggle on the Events screen and the Exchange screen.

Stack decisions proposed by this change:

5. **Leaflet + OpenStreetMap raster tiles** — free, no API key, ~40 KB; OSM attribution displayed.
6. **Nominatim forward geocoding at CREATE time only** — server-side call, 1 req/s policy, lat/lng
   stored on the row; never geocoded at browse time.
7. **Geocode failure degrades gracefully** — store text only; the item renders in list view without
   a pin; creation never fails because of geocoding.
8. **Events reuse the `calendar_events.locations` JSONB** for coordinates (the record payload is
   already stored there); no new columns, no migration. The map extracts coordinates at render
   time; if a future change adds distance/radius queries for events, columns can be added then.
   Classifieds need no migration either — the columns and geo index already exist.

## Impact

- **Backend** (`bytescape-server`): `CreateListingRequest` + create path gain `location`
  (`src/api/classifieds.rs`); event create writes `location.geo` entries
  (`src/api/events.rs`); `ap_location_payload` retains `latitude`/`longitude`
  (`src/ap/ingest.rs`); a small geocoder module (forward geocoding client with timeout and a 1
  req/s limiter, graceful failure). No migrations.
- **Frontend**: new shared map wrapper package (e.g. `packages/map-ui`, Leaflet-based) used by
  `packages/events-ui` and `apps/web`; Exchange composer gains a location field and the screen a
  map/list toggle; `packages/events-ui` gains a map/list toggle and a "View on map" link in
  `EventDetail.tsx`; `apps/events` inherits the events behavior automatically through the shared
  package.
- **Data**: none — existing rows are unaffected; federated listings that already carry coordinates
  appear on the map immediately.
- **Ops**: Nominatim public-instance usage policy (1 req/s, valid User-Agent) and OSM tile
  attribution; self-hosting both is a later decision.
- **Collaboration**: overlaps the older `add-location-maps` change (see Open questions); deltas
  base on the specs of `add-classifieds` and `add-events-standalone-site`. Ordering note from
  `openspec validate`: the events **MODIFIED** deltas require the base specs to exist, so
  `add-events-standalone-site` (complete, not yet archived) must be archived/synced before this
  change's archive step.

## Non-goals

- No reverse geocoding (text → coordinates only).
- No "near me" or distance sorting, and no new radius UI — the map view simply reuses the existing
  classifieds browse query parameters (`lat`/`lng`/`radius_km`).
- No live geocoding at browse time; geocoding happens only at create, and federated ingest keeps
  only the coordinates it receives.
- No ActivityPub protocol changes — ingest-side normalization only.
- No precise home addresses on classified pins; no address autocompletion; no map on profiles.
- No self-hosted tile server or geocoder in this change.

## Evidence base

- `classified_listings` already has `lat`, `lng`, `geohash`, `location_text` and a `(lat, lng)`
  index (`bytescape-server/migrations/104_classifieds.sql`); the browse query already accepts
  `lat`/`lng`/`radius_km` (clamped 1..500 km) (`bytescape-server/src/api/classifieds.rs`).
- `CreateListingRequest` has no location field and the Exchange composer has none
  (`bytescape-server/src/api/classifieds.rs`, `apps/web/src/screens/ExchangeScreen.tsx`); only
  federated imports populate coordinates (the index update path sets `lat`/`lng`/`location_text`).
- Event create writes an `event#uri` OpenStreetMap-search entry with no coordinates
  (`bytescape-server/src/api/events.rs`); `ap_location_payload` copies name/address but drops
  `latitude`/`longitude` (`bytescape-server/src/ap/ingest.rs`).
- `calendar_events` stores `location_text` + `locations` JSONB ("payload only, never a sort key")
  (`bytescape-server/migrations/079_calendar_events.sql`).
- The wiki spec already promises `{name, address, lat, lng}`, a "View on map" link opening
  OpenStreetMap, and dual venue/address create inputs (`wiki/design/screens/events.md`); this
  change implements the coordinates and map parts only.
- No map SDK in any `package.json`; no geocoding calls anywhere in server `src/`.

## Open questions for the owner

1. **`add-location-maps` overlap.** That earlier change proposes a shared `location` capability
   with reverse geocoding, radius filter, distance sort, and per-post address/precision opt-in.
   This change's approved decisions make reverse geocoding and distance sort non-goals and fix
   approximate-only display. Recommend: archive or trim `add-location-maps` in favor of this
   change, keeping its protocol-mapping scope (`community.lexicon.location.*`, AS2 `Place`) for a
   future change. Owner decision required.
2. **Address inputs.** The wiki spec promises dual venue/address create inputs (venue name + street
   address). This change geocodes the single existing free-text field and does not capture precise
   addresses. Confirm acceptable, or schedule address inputs as a follow-up.
3. **Geocoder hosting.** Public Nominatim satisfies the 1 req/s policy at alpha scale; decide a
   threshold for moving to a self-hosted geocoder/Photon later.