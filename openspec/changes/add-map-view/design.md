# Design

## Context

See proposal.md — Why for motivation. Current state that shapes the approach:

- `classified_listings` already has `lat`, `lng`, `geohash`, `location_text` and a `(lat, lng)`
  B-tree index (`bytescape-server/migrations/104_classifieds.sql`); the browse query already
  accepts `lat`/`lng`/`radius_km` (clamped 1..500). Only federated imports populate these today —
  `CreateListingRequest` has no location field and the Exchange composer has no location input.
- `calendar_events` stores `location_text` + the raw `locations` JSONB ("payload only, never a
  sort key", `migrations/079_calendar_events.sql`). Event create writes a named `event#uri`
  OpenStreetMap-search entry with no coordinates (`src/api/events.rs`); `calendar.rs`
  (`location_text`) already parses the `locations` union and is shared with `ap/ingest.rs`, whose
  `ap_location_payload` drops `latitude`/`longitude` from Mobilizon `Place` objects.
- The repo already grounds the record shape: `community.lexicon.location.geo` carries
  `latitude`/`longitude` as strings (test fixtures in `src/api/classifieds.rs`,
  `add-location-maps/design.md` mapping table), `community.lexicon.location.address` carries
  `name`/`street`/`locality`/`region`/`postalCode` (`src/calendar.rs`).
- Frontends: `packages/events-ui` is the shared Events surface (mounted by `apps/web` and
  `apps/events`); Exchange lives in `apps/web/src/screens/ExchangeScreen.tsx`. No map SDK in any
  `package.json`; no geocoding calls anywhere in server `src/`.

## Goals / Non-Goals

**Goals:**

- One shared map component that both the Events and Exchange surfaces mount.
- Geocoding strictly at create time, cheap and failure-tolerant.
- Zero migrations: reuse `classified_listings` columns and the `calendar_events.locations` JSONB.

**Non-Goals:**

- No distance/radius queries for events (no numeric index needed while coordinates live only in
  the JSONB).
- No geocoder result cache table — create-time call volume is low.
- No change to the events create composer (the venue field already exists; the wiki's dual
  venue/address inputs are a follow-up, see proposal open questions).

## Decisions

### D1. Map stack: Leaflet + OpenStreetMap raster tiles in a new `packages/map-ui`

`leaflet` (~40 KB gzip) + `leaflet.markercluster`, raster tiles from
`https://tile.openstreetmap.org/{z}/{x}/{y}.png` with the required OSM attribution. No API key.

- Alternatives: MapLibre GL (vector tiles need a tile provider or self-hosting; heavier), Google
  Maps/Mapbox (keyed, tracked, paid). Rejected per owner decision 5.
- React integration: a thin ref-based wrapper (`ClusteredMap`) — Leaflet mutates the DOM, so the
  wrapper owns the `L.map` instance in a ref and reconciles markers imperatively on prop changes;
  no React-Leaflet dependency needed.
- Component contract: input is `points: { key, lat, lng, cards: Card[] }[]`; each `Card` is a
  light descriptor (id, title, thumbnail, location line) whose activation calls back with its id,
  and each surface routes that to its existing detail (`EventDetail` modal; Exchange's existing
  selected-listing detail). Output events: `onCardOpen(id)`.

### D2. Pin grouping: exact-coordinate pre-grouping + markercluster for zoom

Points with identical `(lat, lng)` are merged in data prep into one pin whose popup lists all
cards at that location (satisfies "a pin with N cards shows all cards on click"). `markercluster`
merges visually-nearby distinct pins at low zoom; clicking a cluster zooms in. Near-duplicates
(slightly different geocodes of the same venue) may spiderfy instead of grouping — acceptable;
the popup contract applies to exact matches.

### D3. Geocoder: Nominatim, server-side, create-time only

New module `bytescape-server/src/geo.rs`:

- `geocode(text) -> Option<(f64, f64)>`: GET `https://nominatim.openstreetmap.org/search`
  (`format=json`, `limit=1`), 2–3 s timeout, User-Agent identifying Bytescape (usage policy),
  input trimmed, NUL/control-stripped and length-capped (~200 chars). Returns `None` on any
  error/timeout/empty result — callers treat `None` as "text-only", never as failure.
- A global 1 req/s limiter (tokio-side: serialize calls through a mutex holding the last-call
  timestamp, or the `governor` crate) enforces the Nominatim usage policy across all create paths.
- Geohash (classifieds column): computed locally from the resolved point (small base32 geohash
  impl or the `geohash` crate), precision 7 (~150 m) — used only for the existing column, no
  querying in this change.
- No cache table: one call per created item; revisit if create volume grows (self-host or Photon).

### D4. Events keep coordinates in the `locations` JSONB — no migration

- Create (`src/api/events.rs`): when `geo::geocode` resolves the venue, write
  `{"$type": "community.lexicon.location.geo", "latitude": "<lat>", "longitude": "<lng>"}`
  plus a `{"$type": "community.lexicon.location.address", "name": "<venue>"}` entry (the union
  shape already used by `src/appview/consumer.rs` fixtures) into `locations` — no OSM-search
  entry; when geocoding fails, today's behavior stands unchanged — the named `event#uri` entry
  alone, event created, no error. `location_text` extraction needs no change: it already picks
  `name` from any union entry.
- Read: one tolerant helper in `src/calendar.rs` (sibling of `location_text`),
  `coords_from_locations(&Value) -> Option<(f64, f64)>`, scanning the union for
  `community.lexicon.location.geo` with `latitude`/`longitude` (strings per lexicon; numbers
  tolerated for foreign shapes), validating bounds and finiteness.
- The events list API response gains nullable `lat`/`lng` per event, filled from that helper in
  the row→view mapping. Map mode fetches through the same list endpoint with a raised bounded
  limit (up to ~500) under the current scope/filters; the map discloses when the cap truncates.
- Rejected: a light migration adding `lat`/`lng` columns. Nothing in this change sorts or filters
  by coordinates (non-goals), so the JSONB payload suffices and avoids schema churn; if a future
  change adds event radius/distance queries, add columns and backfill from the JSONB then. This
  matches the 079 comment ("payload only, never a sort key").

### D5. Classifieds create path gains `location`

- `CreateListingRequest` + validation: optional `location: Option<String>` (trimmed, NUL-stripped,
  ≤200 chars). Composer: one optional text field "Location (venue or city)" in the Exchange
  listing form.
- Create flow: `geo::geocode` → on success store `lat`, `lng`, `geohash`, `location_text` via the
  existing index-write path (the federated path already writes these columns); on failure store
  `location_text` only with null coordinates. Creation never fails on geocoding.
- The map toggle reads the same browse API the list uses (existing filters and
  `lat`/`lng`/`radius_km` params unchanged); nothing about the query layer changes.

### D6. Federated ingest keeps AS2 `Place` coordinates

`ap_location_payload` (`src/ap/ingest.rs`) copies `latitude`/`longitude` from the Mobilizon/Gancio
`Place` object into the normalized payload alongside name/address (the raw object is already
retained). No geocoding at ingest (spec scenario "No double geocoding"). Extraction for the map
reuses `coords_from_locations`.

### D7. Map entry points and disclosure

Each screen gets a map/list toggle in its toolbar (Events: `packages/events-ui` toolbar, applies
to all source tabs; Exchange: `apps/web/src/screens/ExchangeScreen.tsx` near the filters). The
map view keeps the active scope/filters, shows an "events/listings without coordinates are not
shown on the map" note, and the Events detail "View on map" link opens
`https://www.openstreetmap.org/?mlat={lat}&mlon={lng}#map=15/{lat}/{lng}` in a new tab.

## Risks / Trade-offs

- **Nominatim public quota**: create latency gains a bounded external call (~0.5–3 s); the 1 req/s
  limiter can queue bursts of simultaneous creates. Acceptable at alpha; self-host/Photon is the
  escape hatch (proposal open question 3).
- **No coordinate index for events**: map-mode reads extract from JSONB in the row mapping — fine
  for a bounded fetch, but any future radius/distance feature needs columns (D4 records this).
- **Exact-coordinate grouping** misses near-duplicate geocodes; markercluster's spiderfy covers
  the visual side, the popup contract is exact-match only.
- **OSM tile usage policy**: attribution mandatory, bulk downloading discouraged; alpha traffic is
  far under thresholds, but heavy use would need a tile CDN or self-hosting.
- **Overlap with `add-location-maps`**: if both changes land, their event/classifieds deltas
  conflict (radius/distance scope, `location` capability). Owner decision in proposal open
  question 1 must resolve before apply.
- **Leaflet DOM vs React**: the ref-based wrapper (D1) avoids re-render churn but must carefully
  clean up on unmount (both hosts unmount Events via `React.lazy`).