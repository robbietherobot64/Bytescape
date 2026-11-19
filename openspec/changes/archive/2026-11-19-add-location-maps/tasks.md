# Tasks — add-location-maps

## 1. Shared place model

- [ ] 1.1 `GeoPoint`/`Place` types + validation (range checks, precision enum), coarse-snap helper,
  geohash encode/decode, Haversine.
  Verify: unit tests for poles/antimeridian, coarse snapping, and known-distance pairs.
- [ ] 1.2 AT read/write mapping for `community.lexicon.location.geo`/`.address`/`.hthree`/`.fsq`
  (strings in, strings out).
  Verify: round-trip fixtures for each representation; contradictory geo/address rejected.
- [ ] 1.3 AP read/write mapping for AS2 `Place` + schema.org `PostalAddress`.
  Verify: flohmarkt `Proposal.location` fixture and Mobilizon `Event.location` fixture map correctly.

## 2. Storage and query

- [ ] 2.1 Migration adding place columns/indexes to `calendar_events` and `classified_listings`
  (idempotent, fresh-DB replay).
  Verify: replay on an empty DB; nulls stay null; zero coordinates never inserted for “no place”.
- [ ] 2.2 Distance/radius query layer: bounding-box prefilter + Haversine + deterministic sort;
  text-only rows excluded with a disclosed count.
  Verify: fixtures at 1/10/50 km return the expected sets; ties sort by uri.
- [ ] 2.3 Reference-location contract: accept client-supplied point, never infer; disable distance
  sort without one.
  Verify: request without a point returns a validation error for `sort=distance`, not a silent
  global sort.

## 3. Geocoding

- [ ] 3.1 `Geocoder` trait + Nominatim client (User-Agent, 1 req/s, 5 s timeout) + Photon
  implementation behind the same trait.
  Verify: a fake provider drives success/empty/timeout paths.
- [ ] 3.2 `geocode_cache` positive/negative cache; cache-first lookup; bounded invalidation.
  Verify: ten identical queries hit the provider once; a miss is cached and re-tried after TTL.
- [ ] 3.3 `/api/geo/search` and `/api/geo/reverse` with auth, per-user rate limit, and non-blocking
  failure.
  Verify: provider outage returns an empty result with an error code, and event/listing creation
  still succeeds text-only.

## 4. Section integration

- [ ] 4.1 Events: write `geo` (+ opt-in `address`) on create/update; keep the OSM `event#uri`
  fallback for unresolved text; index coordinates.
  Verify: a real event created on test is placeable on the map; an unresolved one still creates and
  keeps its OSM link.
- [ ] 4.2 Classifieds: place picker in create, locations in the record, coordinates in the index.
  Verify: create with a venue appears on the map; create without a point appears only in the list.
- [ ] 4.3 Inbound: AP `Event`/`Proposal` locations and AT location unions indexed into the shared
  columns; unknown shapes tolerated.
  Verify: Mobilizon event fixture + flohmarkt listing fixture both map; an unparseable location does
  not drop the item.

## 5. Map UI

- [ ] 5.1 `MapView` + `PlacePicker` in `packages/events-ui` (Leaflet, OSM tiles, attribution,
  clustering).
  Verify: renders in both hosts (web Events tab and standalone events site) with no console errors.
- [ ] 5.2 List/map toggle, radius control (1–100 km, default 25), distance sort in both sections;
  source scopes preserved in map results.
  Verify: browser run — Hashtags scope + map returns the same set as the list; radius changes the set.
- [ ] 5.3 Empty/no-points state and mobile layout.
  Verify: a scope with no points shows the explanatory state, not a world map.

## 6. Backfill and rollout

- [ ] 6.1 Backfill job over existing events/classifieds (cache-backed, bounded, ambiguous skipped);
  report resolved/ambiguous/unresolved counts.
  Verify: run against the 223-event corpus; no user record is rewritten.
- [ ] 6.2 Attribution/usage-policy check and geocoder ops note in `docs/`.
  Verify: attribution visible on every map; docs record the provider and rate limits.
