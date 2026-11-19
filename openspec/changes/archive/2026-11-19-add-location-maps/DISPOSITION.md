# Disposition — add-location-maps (2026-11-19)

**Status: ARCHIVED — SUPERSEDED by `openspec/changes/add-map-view`** (owner-approved
2026-11-19). Nothing in this change is to be implemented from here; `tasks.md` is void.

## Why superseded

`add-map-view` covers the same ground with owner-approved decisions that make several of this
change's scopes explicit non-goals. Where the two overlap (event/classifieds location writes,
map browse), `add-map-view`'s deltas — based on `add-classifieds` and
`add-events-standalone-site` — are the ones that land.

## Superseded content (owner-approved non-goals of add-map-view)

- **Reverse geocoding** (coordinates → address): text → coordinates only.
- **Distance sort and radius filter UI** ("near me"): the map view simply reuses the existing
  classifieds browse `lat`/`lng`/`radius_km` query parameters; no new radius UI, no distance
  sort, no browser-geolocation reference point.
- **Precise-address capture and per-post address/precision opt-in**: classified pins show
  approximate venue/city-level points only (privacy default); no street addresses on pins.
- **Shared `location` capability spec as written** (`specs/location/spec.md`): its
  privacy/precision semantics and distance/radius requirements conflict with the approved
  non-goals. It is kept here as historical context only.
- **Schema migrations for `calendar_events` coordinates, geocoder cache table, backfill**:
  `add-map-view` reuses the existing `classified_listings` columns and the
  `calendar_events.locations` JSONB with zero migrations and no geocode cache.

## Retained scope — for a future change (not dropped)

The **protocol-mapping scope** of this change remains on the roadmap as a future change:

- Read/write mappings between a normalized place model and the AT Protocol community lexicon
  `community.lexicon.location.*` union (`geo` string coordinates, `address`, `hthree`, `fsq`)
  and ActivityPub AS2 `Place` / Mobilizon `PostalAddress` (see this change's
  `design.md` mapping table).
- The precision/privacy guidance those lexicons carry (coarse-by-default publication of points).
- Anything requiring true reverse geocoding or address structuring (country-qualified
  `community.lexicon.location.address`) falls here, since `add-map-view` deliberately writes only
  `geo` + named `address` entries from forward geocoding.

## Where the landing work lives

- Map view, create-time forward geocoding, approximate pins, pin → card(s), federated
  coordinate retention: `openspec/changes/add-map-view/`.
