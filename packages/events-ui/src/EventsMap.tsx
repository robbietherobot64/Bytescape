// Map mode for the Events surface (spec: Events map view): the current
// scoped/filtered result set as pins through the shared map component —
// identical on the standalone events site and the main app (same package,
// same API). Events without coordinates are excluded from the map only —
// the list view is unchanged — and the map discloses both that exclusion
// and any truncation of the bounded fetch.

import { useEffect, useState } from "react";
import { ClusteredMap, MapExclusionNote, groupPoints } from "@bytescape/map-ui";
import { eventsApi } from "./api";
import type { EventItem, ListParams } from "./api";
import { eventLink } from "./preview";

// Bounded map-mode fetch through the same list endpoint (D4): the whole
// current scope/filter set under the raised server-side cap (≤ 500).
const MAP_FETCH_LIMIT = 500;

interface Props {
  status: "all" | "upcoming" | "past";
  filters: ListParams;
  /** Card activation opens the existing event detail (same as the list). */
  onSelect: (uri: string | null) => void;
  refreshKey: number;
}

export default function EventsMap({ status, filters, onSelect, refreshKey }: Props) {
  const [items, setItems] = useState<EventItem[]>([]);
  const [truncated, setTruncated] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    setLoading(true);
    eventsApi
      .list({
        status,
        limit: MAP_FETCH_LIMIT,
        q: filters.q || undefined,
        date_from: filters.date_from,
        date_to: filters.date_to,
        location: filters.location || undefined,
        source: filters.source,
        followed_did: filters.followed_did,
        feed_id: filters.feed_id,
        hashtag_id: filters.hashtag_id,
      })
      .then((page) => {
        if (!alive) return;
        setItems(page.items);
        setTruncated(page.has_more);
        setError(null);
      })
      .catch((e) => {
        if (!alive) return;
        setError(e instanceof Error ? e.message : "failed to load events");
      })
      .finally(() => {
        if (alive) setLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [status, filters, refreshKey]);

  const points = groupPoints(
    items,
    (e) =>
      typeof e.lat === "number" && typeof e.lng === "number"
        ? { lat: e.lat, lng: e.lng }
        : null,
    (e) => ({
      id: e.id,
      title: e.name,
      thumbnail: e.image,
      location: e.location?.name ?? e.location?.address ?? null,
      previewUrl: e.image ? null : eventLink(e),
    }),
  );
  const hidden = items.length - points.reduce((sum, p) => sum + p.cards.length, 0);

  return (
    <section className="ev-map">
      {error && <p className="ev-error">{error}</p>}
      {loading && <p className="ev-muted">&gt; loading events…</p>}
      {!loading && !error && items.length === 0 && (
        <p className="ev-muted">No events match the current scope and filters.</p>
      )}
      {!loading && !error && items.length > 0 && points.length === 0 && (
        <p className="ev-muted">None of the matching events carry coordinates.</p>
      )}
      {points.length > 0 && (
        <ClusteredMap
          points={points}
          onCardOpen={onSelect}
          height="100%"
          resolvePreview={(url) => eventsApi.og(url)}
        />
      )}
      {!loading && !error && items.length > 0 && (
        <MapExclusionNote hidden={hidden} truncated={truncated} />
      )}
    </section>
  );
}
