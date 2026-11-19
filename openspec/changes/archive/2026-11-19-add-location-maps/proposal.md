# Proposal — add-location-maps

## Why

Classifieds and Events both need place, and neither has it in a usable form today:

- **Events** store `locations` as JSONB “payload only, never a sort key”
  (`migrations/079_calendar_events.sql:44`) and index only `location_text` for ILIKE search
  (`:65-66`). Creation does not emit coordinates at all — it writes an `event#uri` pointing at an
  OpenStreetMap search URL because the address sub-lexicon demands structured country data
  (`api/events.rs:1284-1297`). There is no map and no distance sort.
- **Classifieds** (this release) needs “sort by location” and a map to be more useful than a forum
  thread; the v1 table has a free-text `location`.
- Both protocols already define the pieces: the AT Protocol community lexicon has
  `community.lexicon.location.geo` (WGS84 lat/lng as strings), `.address`, `.hthree` (H3 cell) and
  `.fsq`, with explicit precision/privacy guidance; `community.lexicon.calendar.event.locations` is a
  union of exactly those. ActivityPub uses ActivityStreams `Place` §5.3, and the de-facto event
  extension (Mobilizon) adds schema.org `PostalAddress` to the same `location` object. flohmarkt
  already publishes `Proposal.location` as an AS2 `Place` with latitude/longitude.

So this is an alignment job, not an invention: adopt the officially supported representation on each
protocol, store a normalized point for map/sort, and keep address precision private by default.

## What Changes

- **New shared `location` capability**: one normalized place model (`lat`, `lng`, `geohash`,
  `location_text`, optional address fields) plus read/write mappings for AT Protocol
  `community.lexicon.location.*` and ActivityPub AS2 `Place`/Mobilizon `PostalAddress`.
- **Privacy defaults**: a coarse point (geohash precision 6, ~1.2 km) is the default publication;
  a precise point or street address is an explicit per-post opt-in with a warning that protocol
  records are public and permanent. No address is ever inferred into a record by us.
- **Geocoding service**: server-side, cached, rate-limited forward/reverse geocoding (Nominatim or
  Photon, self-hostable) for turning user-entered place text into a point; geocoding failures degrade
  to text-only places, never block posting.
- **Classifieds**: location fields in the listing record, a place picker, a map/list toggle, radius
  filter, and distance sort when a reference location exists.
- **Events**: write real geo/address into `community.lexicon.calendar.event.locations` (replacing the
  OSM-search-URL workaround, keeping it as a fallback for old records), index lat/lng, add map browse
  and distance/radius filtering, and ingest AP `Event` locations from Mobilizon/Gancio.
- **Map UI**: one shared map component (Leaflet + OpenStreetMap tiles, marker clustering) used by
  both sections; no vendor key, no tracking tiles.
- **Backfill**: derive points for existing events/classifieds where text is unambiguous; leave the
  rest text-only. The 223-event backfill corpus is the test set.

## Capabilities

### New Capabilities

- `location` — the place model, protocol mappings, privacy/precision rules, geocoding behavior, map
  rendering contract, and distance/radius semantics shared by any section.

### Modified Capabilities

- `events` — event records carry real `locations` entries; the derived index exposes coordinates;
  the events surface supports map view, radius filter and distance sort; AP event location ingest.
- `classifieds` (introduced by `add-classifieds`) — listings consume the same place model and the
  same map/sort behavior. This change does not redefine the section.

## Impact

- **Backend:** new `api/geo.rs` + `db/geo.rs`; migration adding `lat`, `lng`, `geohash`,
  `location_precision`, and address columns to `calendar_events` and `classified_listings`
  (idempotent); geocoder client with timeout, cache table and negative cache; AP ingest mapping for
  `location` Place/PostalAddress; events write path switched to `community.lexicon.location.geo`
  (+ `.address` when provided); radius/distance query support.
- **Frontend:** shared `MapView`/`PlacePicker` in `packages/events-ui` (already shared by both hosts)
  or a small `packages/geo-ui`; Events and Classifieds get list/map toggle and distance sort; no new
  map on profiles.
- **Data:** coordinates derived for existing rows where possible; no destructive rewrite of user
  records. Old events keep their OSM link fallback.
- **Ops:** geocoder rate limits and attribution (OSM tile usage policy); map clustering at alpha
  scale; caching to avoid hammering the geocoder.
- **Collaboration:** `add-classifieds` consumes this capability; `harden-for-public-alpha` rate
  limits cover the geocoder-facing endpoints.

## Non-goals

- Routing, directions, turn-by-turn, live location sharing, geofencing, or check-ins.
- Street-level precision by default; publishing home addresses for private individuals.
- A profile-level location feature or “people near me”.
- PostGIS/earthdistance: alpha scale fits a B-tree bounding box + in-process Haversine.
- Google Maps/Mapbox (keyed, tracked, paid); no vendor lock-in.
- Address autocomplete vendors; the picker uses the cached OSM geocoder.

## Owner-reviewable defaults

1. **Default precision = geohash 6 (~1.2 km)** and a rounded point; precise point/address is opt-in
   per post (gifthood’s lexicon mandates the same floor).
2. **Tiles = OpenStreetMap raster** with required attribution; self-hosted tiles are a later option.
3. **Geocoder = Nominatim (public, ≤1 req/s, cached)**, with Photon as the drop-in alternative.
4. **Default radius = 25 km**, user-adjustable 1–100 km.
5. **Distance sort requires a reference location**: browser geolocation (permission prompt) or the
   user’s saved profile area; without one, distance sort is disabled with an explanation.
6. **Events keep text search** when no point exists; the OSM link remains a fallback link.
7. **Coordinates are stored as numeric in the index, strings in protocol records** (the AT lexicon
   forbids floats; AP `Place` uses numbers).
8. **Address visibility** follows the author’s choice; the index exposes the address only as part of
   the listing/event detail, never in a browsing list.

## Evidence base

- AT location lexicon and guidance: `community.lexicon.location.geo`/`.address`/`.hthree`/`.fsq`;
  namespace README (string coordinates, decimal degrees, WGS84, precision guidance);
  `community.lexicon.calendar.event.locations` union.
- AP place semantics: ActivityStreams Vocabulary §5.3 “Representing Places”; FEP-0837 `Proposal.location`;
  Mobilizon `location` = AS2 `Place` + schema.org `PostalAddress`; Gancio publishes `Event` objects.
- flohmarkt: `convert_to_proposal` writes `location: {type: Place, longitude, latitude}`.
- Current gaps: `migrations/079_calendar_events.sql:43-66`, `api/events.rs:426-440` (reads name only),
  `api/events.rs:1284-1297` (OSM search URL instead of geo), v1 `exchange_listings.location TEXT`.
