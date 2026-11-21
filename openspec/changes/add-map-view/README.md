# add-map-view — implementation evidence

Implemented and deployed to `test.bytescape.social` on 2026-11-19.

Commits: `a5d5ee6` + `8169a50` (events slice: geocoder, event create geocoding,
AP ingest coordinates, packages/map-ui, events map/list toggle + "View on map"),
`ffd7f14` (classifieds slice: create-path location capture + Exchange composer
field + Exchange map/list toggle). No migrations were added (reuses the
`classified_listings` columns of `migrations/104_classifieds.sql` and the
`calendar_events.locations` JSONB). `openspec validate add-map-view` passes.

Superseded change disposition: `openspec/changes/archive/2026-11-19-add-location-maps/DISPOSITION.md`
(reverse geocoding / distance sort / precise-address = owner-approved non-goals;
protocol-mapping scope retained for a future change).

## Spec scenario evidence (API/unit level — all suites green)

Deployed backend test suites: `cargo test` 382/382 (incl. live-DB tests);
apps/web vitest 48/48; packages/map-ui vitest 4/4; both hosts build clean.

### specs/classifieds/spec.md
- **Create with a location** — `api::classifieds::tests::validate_accepts_optional_location`,
  `listing_location_shapes_round_trip` (record carries geo + address entries; parse_record
  round-trips point + text).
- **Create without a location** — same test: absent/empty input → `None`, listing valid.
- **Geocode succeeds** — `geocoded_listing_is_browsable_by_radius_without_geocoding`
  (DB): row carries lat/lng/geohash/location_text; existing lat/lng/radius browse
  parameters match it.
- **Geocode failure does not block creation** — `listing_location_shapes_round_trip`
  failure shape: named `community.lexicon.location.address` entry alone, text-only,
  null coordinates, no error.
- **Browse never geocodes** — same DB test asserts the geocoder call counter
  (`geo::test_hooks`) does not move across `classifieds::search`.
- **Toggle preserves the result set / Coordinate-less listing is list-only /
  Approximate display / Same-location group opens all cards** —
  `packages/map-ui/src/grouping.test.ts` (exact-coordinate grouping with all cards;
  coordinate-less excluded; OOB/non-finite rejected) + `ClusteredMap` popup card
  contract; ExchangeScreen map renders the same `listings` state as the list.
  Live evidence: see "Live-app walkthrough evidence" below.

### specs/events/records/spec.md
- **Geocoded venue writes structured coordinates** —
  `api::events::location_tests::resolved_venue_writes_structured_place_without_osm_fallback`
  (geo string coords + named address entry, no `event#uri`; round-trips through
  `coords_from_locations`).
- **Geocode failure keeps the fallback** —
  `api::events::location_tests::geocode_failure_keeps_named_osm_search_fallback`.
- **Venue geocoding at event creation** — `calendar::tests::indexed_event_row_carries_mappable_coordinates`
  (DB): derived row's `locations` payload carries the point and the map read path
  places the event; text-only/unresolvable → created without error (failure shape
  above); browse paths contain no geocode call sites (`geo::geocode` callers are
  the two create paths only).

### specs/events/browse/spec.md
- **Event detail "View on map" / text-only location** — EventDetail renders the
  OSM link only when `lat`/`lng` present (`https://www.openstreetmap.org/?mlat=…&mlon=…#map=15/…`,
  new tab); nullable `lat`/`lng` on every EventView (`api::events::location_tests::list_response_carries_nullable_coordinates`).
- **Events map view / Map pins reveal cards** — EventsLayout toggle + EventsMap
  (bounded fetch ≤ 500 through the same list endpoint with scope/filters;
  `has_more` → truncation disclosure; `MapExclusionNote` discloses coordinate-less
  exclusion); pin grouping per `grouping.test.ts`; both hosts render the same
  package/API (both build from `@bytescape/events-ui`).
  Live evidence: see "Live-app walkthrough evidence" below.

### specs/events/ingestion/spec.md
- **Mobilizon place with coordinates** — `ap::ingest::tests::mobilizon_place_with_coords_is_retained_and_mappable`.
- **Text-only place** — `ap::ingest::tests::text_only_place_stays_text_only_without_geocoding`.
- **No double geocoding / unknown shapes tolerated** —
  `ap::ingest::tests::unknown_location_shapes_stay_tolerated` (ingest has no
  geocode call sites).

## Ops notes
- Nominatim: 1 req/s global limiter + identifying User-Agent (`src/geo.rs`);
  create-time only; failure always degrades to text-only.
- OSM raster tiles with mandatory attribution (`packages/map-ui`).
- Events map fetch bounded at 500 with truncation disclosure; Exchange map reuses
  the existing browse result set/params unchanged.

## Live-app walkthrough evidence (test.bytescape.social, 2026-11-19)

Captured as `qa-shots/mapview-*.png` (each frame verified against the DOM at
capture time; session = korendian via minted JWT; fixtures created through the
live API: listings/events at "Neue Nationalgalerie, Berlin" + a "Zzqxplonk
Nowhereland 99999" geocode-failure pair):

- **Exchange map/list toggle with listing pins** — `mapview-exchange-list.png`
  (3 fixture listings with location lines) + `mapview-exchange-map.png`
  (grouped pin at the geocoded venue point; disclosure "1 item without
  coordinates is not shown on the map — see the list view for it.").
- **Events map/list toggle with pins** — `mapview-events-list.png` (3 fixture
  events) + `mapview-events-map.png` (grouped pin + same disclosure).
- **Pin-group click reveals N cards → card opens detail** —
  `mapview-pin-group-popup.png` (popup lists both cards at the shared point) +
  `mapview-pin-card-detail.png` (listing detail opened from a popup card).
- **EventDetail "View on map"** — `mapview-event-detail-viewonmap.png`; link
  href verified `https://www.openstreetmap.org/?mlat=52.5070408&mlon=13.3676212#map=15/52.5070408/13.3676212`,
  opens in a new tab; the text-only fixture renders without the link.
- **Geocode-failure create case** — the "Zzqxplonk Nowhereland 99999" create
  returned 200/`status: active` with `lat: null, lng: null` and its location
  text (API evidence in the create responses); on screen it renders in the
  list views and is excluded from both maps with the disclosure shown in
  `mapview-exchange-map.png` / `mapview-events-map.png`.
- **Identical map on both hosts** — `mapview-events-site-host.png`
  (events.test.bytescape.social renders the same grouped pin + disclosure from
  the same API through the shared `@bytescape/map-ui` package).

QA cleanup: the half-created `mapqa2026` signup left **no rows** (verified
`users` count 0 — the form never submitted); the minted invite code
(`…JB8B`, `use_count` 0) was voided (`is_active=false`) so it cannot linger as
an unexplained active code; local/remote scratch files removed. Test fixtures
(`QA map fixture *`, `#qamap2026` subscription) remain on test for owner
inspection.
