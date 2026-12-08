import { useEffect, useRef, useState } from "react";
import { eventsApi } from "./api";
import type { EventItem, ListParams } from "./api";
import { eventStatusLabel, formatEventDate } from "./format";
import { eventLink, EventLinkPreview } from "./preview";

/** Linkify URLs in the event description; links must not trigger the card. */
function LinkifiedText({ text }: { text: string }) {
  const parts = text.split(/(https?:\/\/[^\s]+)/g);
  return (
    <>
      {parts.map((part, i) =>
        /^https?:\/\//.test(part) ? (
          <a
            key={i}
            href={part}
            target="_blank"
            rel="noreferrer"
            className="ev-desc-link"
            onClick={(e) => e.stopPropagation()}
          >
            {part}
          </a>
        ) : (
          part
        ),
      )}
    </>
  );
}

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
  const description = event.description?.trim() ?? "";
  const link = eventLink(event);
  const provenance = event.provenance ?? [];
  const [expanded, setExpanded] = useState(false);
  const descRef = useRef<HTMLParagraphElement>(null);
  const [needsExpand, setNeedsExpand] = useState(false);

  useEffect(() => {
    const el = descRef.current;
    setNeedsExpand(!!el && el.scrollHeight > el.clientHeight + 1);
  }, [description, expanded]);

  return (
    <article
      className={selected ? "ev-card selected" : "ev-card"}
      onClick={() => onSelect(event.id)}
    >
      <div className="ev-card-body">
        <div className="ev-card-provenance">
          {provenance.map((p, i) => (
            <span
              key={`${p.kind}-${p.label}-${i}`}
              className={`ev-prov ev-prov-${p.kind}`}
              title={`Shown because of ${p.label}`}
            >
              {p.kind === "following"
                ? "👥"
                : p.kind === "feeds"
                  ? "📡"
                  : p.kind === "hashtags"
                    ? "#️⃣"
                    : ""}{" "}
              {p.label}
            </span>
          ))}
        </div>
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
        {description && (
          <div className="ev-card-text">
            <p
              ref={descRef}
              className={expanded ? "ev-card-desc expanded" : "ev-card-desc"}
            >
              <LinkifiedText text={description} />
            </p>
            {(needsExpand || expanded) && (
              <button
                type="button"
                className="ev-readmore"
                onClick={(e) => {
                  e.stopPropagation();
                  setExpanded((v) => !v);
                }}
              >
                {expanded ? "Show less" : "Read more"}
              </button>
            )}
          </div>
        )}
        {event.image ? (
          <img className="ev-cover" src={event.image} alt="" loading="lazy" />
        ) : link ? (
          <EventLinkPreview url={link} />
        ) : null}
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
  selectedUri: string | null;
  onSelect: (uri: string | null) => void;
  refreshKey: number;
  /** Anonymous visitors get a sign-in prompt instead of the empty state. */
  signedIn: boolean;
  onRequireSignIn: () => void;
}

/** The reading column: cursor-paginated event cards, load-more, states. */
export default function EventsColumn({
  status,
  filters,
  selectedUri,
  onSelect,
  refreshKey,
  signedIn,
  onRequireSignIn,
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
        source: filters.source,
        followed_did: filters.followed_did,
        feed_id: filters.feed_id,
        hashtag_id: filters.hashtag_id,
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
      {!loading && !error && items.length === 0 && (signedIn ? (
        <p className="ev-muted">
          No events from your sources yet — follow people, feeds, or hashtags to see their events here.
        </p>
      ) : (
        <p className="ev-muted">
          Events come from the people, feeds, and hashtags you follow.{" "}
          <button type="button" className="btn" onClick={onRequireSignIn}>
            Sign in
          </button>
        </p>
      ))}
      <div className="ev-cards">
        {items.map((e) => (
          <EventCard
            key={e.id}
            event={e}
            selected={e.id === selectedUri}
            onSelect={onSelect}
          />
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
