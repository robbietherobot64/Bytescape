// Data prep for the shared map: exact-coordinate grouping (D2). Points with
// identical (lat, lng) merge into one pin whose popup lists every card at
// that location; `leaflet.markercluster` handles the visual merging of
// nearby *distinct* pins at low zoom inside ClusteredMap.

export interface MapCard {
  /** Stable id of the underlying item (event URI, listing URI…). */
  id: string;
  title: string;
  thumbnail?: string | null;
  /** Location line as displayed — approximate venue/city text only. */
  location?: string | null;
  /** URL to resolve an OG preview image for when `thumbnail` is absent. */
  previewUrl?: string | null;
}

export interface MapPoint {
  /** `${lat},${lng}` — the exact coordinate group. */
  key: string;
  lat: number;
  lng: number;
  /** Every card at this exact location (≥ 1). */
  cards: MapCard[];
}

/**
 * Groups items with identical coordinates into one pin each. Items without
 * usable coordinates are excluded — they belong to the list view only, and
 * the map view discloses that exclusion (D7).
 */
export function groupPoints<T>(
  items: readonly T[],
  getCoords: (item: T) => { lat: number; lng: number } | null | undefined,
  getCard: (item: T) => MapCard,
): MapPoint[] {
  const byKey = new Map<string, MapPoint>();
  const out: MapPoint[] = [];
  for (const item of items) {
    const coords = getCoords(item);
    if (
      !coords ||
      !Number.isFinite(coords.lat) ||
      !Number.isFinite(coords.lng) ||
      Math.abs(coords.lat) > 90 ||
      Math.abs(coords.lng) > 180
    ) {
      continue;
    }
    const key = `${coords.lat},${coords.lng}`;
    let point = byKey.get(key);
    if (!point) {
      point = { key, lat: coords.lat, lng: coords.lng, cards: [] };
      byKey.set(key, point);
      out.push(point);
    }
    point.cards.push(getCard(item));
  }
  return out;
}
