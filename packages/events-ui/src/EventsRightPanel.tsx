import { useEffect, useState } from "react";
import { eventsApi } from "./api";
import type { EventItem } from "./api";
import { formatEventDate } from "./format";

interface Props {
  signedIn: boolean;
  selectedUri: string | null;
  onSelect: (uri: string | null) => void;
  /** Bumped by the layout after mutations so this panel refetches. */
  refreshKey: number;
}

/** My-RSVPs panel: the viewer's current responses (going / maybe tabs),
 * per spec events/browse own-status persistence. */
export default function EventsRightPanel({ signedIn, selectedUri, onSelect, refreshKey }: Props) {
  const [tab, setTab] = useState<"going" | "maybe">("going");
  const [items, setItems] = useState<EventItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!signedIn) {
      setItems(null);
      return;
    }
    let alive = true;
    eventsApi
      .myRsvps()
      .then((page) => {
        if (alive) {
          setItems(page.items);
          setError(null);
        }
      })
      .catch((e: Error) => {
        if (alive) setError(e.message);
      });
    return () => {
      alive = false;
    };
  }, [signedIn, refreshKey]);

  if (!signedIn) {
    return (
      <aside className="ev-right">
        <h3 className="ev-sidebar-title">&gt; MY RSVPS</h3>
        <p className="ev-muted">Sign in to track the events you're going to.</p>
      </aside>
    );
  }

  const filtered = (items ?? []).filter((e) =>
    tab === "going" ? e.rsvp_status === "going" : e.rsvp_status === "maybe",
  );

  return (
    <aside className="ev-right">
      <h3 className="ev-sidebar-title">&gt; MY RSVPS</h3>
      <div className="ev-tabs ev-tabs-small">
        <button
          type="button"
          className={tab === "going" ? "ev-tab active" : "ev-tab"}
          onClick={() => setTab("going")}
        >
          Going ({(items ?? []).filter((e) => e.rsvp_status === "going").length})
        </button>
        <button
          type="button"
          className={tab === "maybe" ? "ev-tab active" : "ev-tab"}
          onClick={() => setTab("maybe")}
        >
          Maybe ({(items ?? []).filter((e) => e.rsvp_status === "maybe").length})
        </button>
      </div>
      {error && <p className="ev-error">{error}</p>}
      {!error && items !== null && filtered.length === 0 && (
        <p className="ev-muted">
          {tab === "going" ? "Nothing yet — RSVP to an event." : "No maybes yet."}
        </p>
      )}
      <ul className="ev-rsvp-list">
        {filtered.map((e) => (
          <li key={e.id}>
            <button
              type="button"
              className={e.id === selectedUri ? "ev-rsvp-item active" : "ev-rsvp-item"}
              onClick={() => onSelect(e.id)}
            >
              <span className="ev-rsvp-name">{e.name}</span>
              <span className="ev-muted">{formatEventDate(e.starts_at ?? "", e.ends_at, e.is_upcoming)}</span>
            </button>
          </li>
        ))}
      </ul>
    </aside>
  );
}
