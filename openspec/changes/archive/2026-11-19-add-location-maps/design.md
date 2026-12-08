# Design — add-location-maps

## Data model

Shared columns on `calendar_events` and `classified_listings` (migration, idempotent):

```
lat DOUBLE PRECISION, lng DOUBLE PRECISION,
geohash TEXT, location_precision TEXT NOT NULL DEFAULT 'coarse',
place_name TEXT, address_street TEXT, address_locality TEXT,
address_region TEXT, address_postal TEXT, address_country TEXT,
geocoded_at TIMESTAMPTZ, geocode_source TEXT
```

Indexes: `(lat, lng)` B-tree for bounding-box candidate selection, `(geohash)` for cell queries, and
the existing `location_text` trigram for text search. No PostGIS: at alpha scale a bounding box plus
in-process Haversine over at most a few thousand rows per section is cheaper than an extension we
would have to install and migrate.

Coordinates are numeric in Postgres, strings in AT records (lexicon forbids floats), numbers in AP
`Place` (AS2 uses numbers).

## Precision and privacy

- **Coarse (default):** reduce precision before publishing — truncate to geohash 6 (~1.2 km) and
  snap the published point to the cell centre. The composer shows “approx. area”.
- **Precise (opt-in):** keep 5 decimal places (~1 m) and publish that point; address fields only if
  the author entered and confirmed them.
- **Never infer:** geocoding produces a point for the author to confirm; it is never auto-published
  silently at precise precision.
- External records keep their own declared precision; we only truncate geohashes longer than 6.

Truncation helper (one implementation, used by both sections):

```rust
fn coarse(geo: &GeoPoint) -> GeoPoint { geohash_encode(geo, 6).center() }
```

## Protocol mappings

Read (inbound):

| Source shape | Mapping |
|---|---|
| AT `community.lexicon.location.geo` | `latitude`/`longitude` strings → f64 |
| AT `.address` | structured fields → address columns; optional geocode if no geo |
| AT `.hthree` | decode cell centre; store `geohash`/lat/lng with coarse precision |
| AT `.fsq` | store the place id; resolve coordinates only if a lookup is configured |
| AP AS2 `Place` | `latitude`/`longitude` numbers + `name` |
| AP Mobilizon `Place.address` (`PostalAddress`) | address fields |
| flohmarkt `Proposal.location` | `Place` numbers |

Write (outbound): emit AT `geo` (+ `address` when opted in) and AP `Place` (+ `PostalAddress`).
Never both contradictory forms.

## Geocoding

- Provider interface `Geocoder { forward(q) -> Vec<Place>, reverse(lat,lng) -> Option<Place> }`.
- Default implementation: Nominatim (`/search`, `/reverse`) with a descriptive User-Agent, 1 req/s
  token bucket, 5 s timeout, 30-day positive cache, 24 h negative cache.
- Cache table `geocode_cache (query_norm PK, result JSONB, fetched_at)`; negative rows carry a null
  result. Cache lookups happen before the rate limiter.
- Endpoint `GET /api/geo/search?q=` and `POST /api/geo/reverse` are viewer-authenticated (except
  search during create, which still requires a session) and rate-limited per user.
- Failure is non-blocking: create proceeds text-only; the client shows “could not find that place”.
- Self-hosting Photon is a drop-in second implementation behind the same interface.

## API

- Shared query params on lists: `lat`, `lng`, `radius_km`, `sort=distance`, plus existing sorts.
- Shared response fields: `place { name, geohash, precision }` and, on detail only, `address`.
- Distance is computed with the Haversine formula in Rust after a bounding-box SQL prefilter
  (`lat BETWEEN … AND lng BETWEEN …`), then sorted deterministically by `(distance, uri)`.
- Reference location comes from the client (browser geolocation or saved area); the server never
  guesses it.

## Map component

- Leaflet 1.9 + `leaflet.markercluster`, raster OSM tiles, attribution control.
- `packages/events-ui` already ships the shared shell; `MapView` and `PlacePicker` live there so the
  standalone Events site and the web app use one implementation. Classifieds imports them.
- Marker click opens the section's existing detail (event detail / listing modal) — the map is a
  view, not a second navigation model.
- Cluster threshold: 50 markers at the current zoom; below that, individual markers.
- Mobile: map height 60vh, list below; toggle persists per section in localStorage.

## Backfill

`ops/backfill-geo.py` (or a Rust admin job): for each event/listing with text but no point, attempt a
forward geocode with a cache, store the result **in the derived index only**, and record confidence.
Ambiguous multi-result queries are skipped. Existing event OSM links stay untouched. The 223-event
corpus is the acceptance set; report counts of resolved/ambiguous/unresolved.

## Risks

| Risk | Mitigation |
|---|---|
| Public Nominatim policy violation (bulk) | Cache + 1 req/s client + backfill bounded; self-host Photon if volume grows |
| Privacy harm from precise addresses | Coarse default, explicit opt-in, warning, no address in list views |
| Geocoder drift / wrong pin | Author confirms the suggestion; detail shows the map for verification |
| Duplicate points across protocols | Normalize from the record on every index update; one row per record |
| Map performance | Bounding box + LIMIT; cluster; no full-table marker render |

## Alternatives considered

- **PostGIS/earthdistance now** — rejected for alpha: operational weight, extension install, and no
  query volume that needs it; revisit when radius queries dominate.
- **H3-only storage** — rejected as the primary key: the protocols publish lat/lng; H3 stays an
  optional representation, not the canonical index.
- **Client-side geocoding** — rejected: CORS/ratelimits, inconsistent results, and the need to cache
  across users.
- **Publish precise by default** — rejected on privacy grounds; gifthood’s own lexicon mandates a
  coarse floor.
