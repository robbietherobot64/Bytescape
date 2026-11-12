import { useEffect, useState } from "react";
import { eventsApi } from "./api";
import type { EventItem, ListParams } from "./api";
import { eventStatusLabel, formatEventDate } from "./format";

function EventCard({
  event,
  selected,
  onSelect,
}: {
  event: EventItem;
  selected: boolean;
  onSelect: (uri: string | null) => void;
}) {
  const status = eventStatusLabel(event.status);
  const reactions = Object.values(event.reaction_counts ?? {}).reduce((a, b) => a + b, 0);
  return (
    <article
      className={selected ? "ev-card selected" : "ev-card"}
      onClick={() => onSelect(event.id)}
    >
      {event.image && <img className="ev-card-image" src={event.image} alt="" loading="lazy" />}
      <div className="ev-card-body">
        <div className="ev-card-head">
          <h3 className="ev-card-title">{event.name}</h3>
          {status.tone !== "normal" && (
            <span className={`ev-badge ev-badge-${status.tone}`}>{status.text}</span>
          )}
        </div>
        <p className="ev-card-date">
          {event.starts_at
            ? formatEventDate(event.starts_at, event.ends_at, event.is_upcoming)
            : "Date TBD"}
        </p>
        {event.location && (
          <p className="ev-card-location">
            📍 {event.location.name ?? event.location.address}
          </p>
        )}
        <p className="ev-card-author ev-muted">
          by {event.author.display_name || event.author.handle}
        </p>
        <div className="ev-card-meta">
          <span className="ev-chip">👍 {event.rsvp_counts.going} going</span>
          {event.rsvp_counts.interested > 0 && (
            <span className="ev-chip">🤔 {event.rsvp_counts.interested} maybe</span>
          )}
          {reactions > 0 && <span className="ev-chip">❤️ {reactions}</span>}
          {event.replies_count > 0 && <span className="ev-chip">💬 {event.replies_count}</span>}
        </div>
      </div>
    </article>
  );
}

interface Props {
  status: "all" | "upcoming" | "past";
  filters: ListParams;
  /** True when the list is filtered by the viewer's interests — the empty
   * state then offers the escape hatch instead of pretending nothing exists. */
  personalized: boolean;
  selectedUri: string | null;
  onSelect: (uri: string | null) => void;
  onShowAll: () => void;
  refreshKey: number;
}

/** The reading column: cursor-paginated event cards, load-more, states. */
export default function EventsColumn({
  status,
  filters,
  personalized,
  selectedUri,
  onSelect,
  onShowAll,
  refreshKey,
}: Props) {
  const [items, setItems] = useState<EventItem[]>([]);
  const [cursor, setCursor] = useState<{ starts_at?: string; uri: string } | null>(null);
  const [hasMore, setHasMore] = useState(false);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const fetchPage = async (append: boolean, after?: { starts_at?: string; uri: string }) => {
    if (!append) setLoading(true);
    try {
      const page = await eventsApi.list({
        status,
        limit: 20,
        q: filters.q || undefined,
        date_from: filters.date_from,
        date_to: filters.date_to,
        location: filters.location || undefined,
        topics: filters.topics,
        cursor_starts_at: after?.starts_at,
        cursor_uri: after?.uri,
      });
      setItems((prev) => (append ? [...prev, ...page.items] : page.items));
      setHasMore(page.has_more);
      const last = page.items[page.items.length - 1];
      setCursor(last ? { starts_at: last.starts_at ?? undefined, uri: last.id } : null);
      setError(null);
    } catch (e) {
      setError(e instanceof Error ? e.message : "failed to load events");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    fetchPage(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [status, filters, refreshKey]);

  return (
    <section className="ev-column">
      {error && <p className="ev-error">{error}</p>}
      {loading && <p className="ev-muted">&gt; loading events…</p>}
      {!loading && !error && items.length === 0 && personalized && (
        <div className="ev-empty">
          <p>No events match your interests yet.</p>
          <p className="ev-muted">
            Network events appear as their authors publish them — your matching
            events will show up here.
          </p>
          <button type="button" className="ev-btn" onClick={onShowAll}>
            Show all events
          </button>
        </div>
      )}
      {!loading && !error && items.length === 0 && !personalized && (
        <p className="ev-muted">
          No events here yet — network events appear as their authors publish them.
        </p>
      )}
      <div className="ev-cards">
        {items.map((e) => (
          <EventCard key={e.id} event={e} selected={e.id === selectedUri} onSelect={onSelect} />
        ))}
      </div>
      {hasMore && (
        <button
          type="button"
          className="ev-btn ev-load-more"
          disabled={loading}
          onClick={() => fetchPage(true, cursor ?? undefined)}
        >
          &gt; LOAD MORE EVENTS
        </button>
      )}
    </section>
  );
}
