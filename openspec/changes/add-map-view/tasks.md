# Tasks

## 1. Server — geocoder module

- [x] 1.1 `bytescape-server/src/geo.rs`: Nominatim forward-geocode client (`format=json`,
      `limit=1`, 2–3 s timeout, policy-compliant User-Agent) returning `Option<(f64, f64)>`;
      every failure mode (timeout, HTTP error, empty result, out-of-bounds) maps to `None`
- [x] 1.2 Input sanitization (trim, strip NUL/control chars, cap ~200 chars) and a global 1 req/s
      limiter shared by all create paths (D3)
- [x] 1.3 Local geohash (precision ~7) for the classifieds column; unit tests for sanitization,
      limiter spacing, bounds validation and `None`-on-failure semantics

## 2. Server — classifieds create path (specs/classifieds)

- [x] 2.1 `CreateListingRequest` + validation gain optional `location` (≤200 chars) in
      `src/api/classifieds.rs`; wire through `ValidatedListing`
- [x] 2.2 Create flow: geocode at create only → store `lat`, `lng`, `geohash`, `location_text`
      via the existing index-write path; geocode failure stores `location_text` with null coords
      and returns success (requirement: Listing locations are geocoded at create time only)
- [x] 2.3 Tests: create with resolvable location (row carries coords, existing
      lat/lng/radius_km browse matches it); geocode failure (listing created text-only, no
      error); browse/search issue zero geocoder calls

## 3. Server — events create, index read (specs/events/records)

- [x] 3.1 `src/api/events.rs` create path: when the venue resolves, write
      `community.lexicon.location.geo` (`latitude`/`longitude` strings) +
      `community.lexicon.location.address` `{name}` entries into `locations` and skip the
      `event#uri` OSM-search entry; when it fails, keep today's named `event#uri` behavior
      unchanged (requirement: Event record schema, Venue geocoding at event creation)
- [x] 3.2 `src/calendar.rs`: `coords_from_locations(&Value) -> Option<(f64, f64)>` — tolerant of
      string/number coordinates in `community.lexicon.location.geo`, bounds-validated (D4)
- [x] 3.3 Events list API response gains nullable `lat`/`lng` per event from the helper; map-mode
      fetch uses the same endpoint with a bounded limit (≤ ~500) under current scope/filters
- [x] 3.4 Tests: resolved-venue record shape (geo + address, no `event#uri`), failure fallback
      record shape, extraction helper across shapes, list response coordinate fields

## 4. Server — federated ingest (specs/events/ingestion)

- [x] 4.1 `src/ap/ingest.rs` `ap_location_payload`: retain `latitude`/`longitude` from AS2
      `Place` (Mobilizon/Gancio) in the normalized payload; no geocoding at ingest
- [x] 4.2 Tests: Mobilizon place with coords → derived row keeps coords and maps; text-only
      place → text-only row, no geocode calls; unknown location shapes stay tolerated

## 5. Frontend — shared map package (`packages/map-ui`)

- [x] 5.1 Scaffold the package with `leaflet`, `leaflet.markercluster` (+ types/CSS) and the
      `ClusteredMap` ref-based React wrapper (D1): input `points: { key, lat, lng, cards }[]`,
      output `onCardOpen(id)`
- [x] 5.2 Exact-coordinate grouping into one pin per location with a popup listing all cards
      there (each opening its surface's existing detail); markercluster zoom behavior; full
      cleanup on unmount (both hosts unmount via `React.lazy`)
- [x] 5.3 OSM tile attribution; map/list toggle primitive and the
      "items without coordinates are not shown on the map" disclosure note (D7)

## 6. Frontend — Exchange screen (specs/classifieds)

- [x] 6.1 Composer: optional "Location (venue or city)" field wired to the create API
      (requirement: Listing location capture)
- [x] 6.2 Map/list toggle on `apps/web/src/screens/ExchangeScreen.tsx`: map mode renders the
      current browse result set's coordinates through `ClusteredMap`; pin → listing card(s) →
      existing listing detail; approximate (venue/city text) display only; coordinate-less
      disclosure (requirement: Exchange map view)

## 7. Frontend — events surface (specs/events/browse)

- [x] 7.1 `packages/events-ui`: map/list toggle in the toolbar across all source tabs; map mode
      fetches the bounded result set and renders pins via `ClusteredMap`; pin → event card(s) →
      `EventDetail`; coordinate-less events excluded with disclosure (requirement: Events map
      view)
- [x] 7.2 `EventDetail.tsx` location row: "View on map" link opening the OSM location in a new
      tab when coordinates are present, text-only otherwise (requirement: Event detail)
- [x] 7.3 Verify identical map behavior on both hosts (`apps/web` and `apps/events`) from the
      same shared package and API

## 8. Verification

- [x] 8.1 Walk every spec scenario in `specs/classifieds/spec.md`,
      `specs/events/{records,browse,ingestion}/spec.md` with the running app or API tests; note
      evidence in the change README
- [x] 8.2 `openspec validate add-map-view` passes; confirm no migrations were added and
      `git status` shows no unintended files