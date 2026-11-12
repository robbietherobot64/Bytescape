import { useEffect, useState } from "react";
import { eventsApi } from "./api";
import type { EventItem, InterestTopic } from "./api";
import { formatEventDate } from "./format";

interface Props {
  signedIn: boolean;
  selectedUri: string | null;
  onSelect: (uri: string | null) => void;
  /** Bumped by the layout after mutations so this panel refetches. */
  refreshKey: number;
  /** The viewer's feed interests, already resolved to topics by the layout. */
  interests: InterestTopic[];
  /** Topics the viewer toggled off in the interest list. */
  excluded: string[];
  mode: "foryou" | "all";
  onToggleTopic: (id: string) => void;
  onSetMode: (mode: "foryou" | "all") => void;
}

/** The right rail: your events (RSVPs) and your interests (the feed's topic
 * vocabulary, toggling what the listing matches). */
export default function EventsRightPanel({
  signedIn,
  selectedUri,
  onSelect,
  refreshKey,
  interests,
  excluded,
  mode,
  onToggleTopic,
  onSetMode,
}: Props) {
  const [tab, setTab] = useState<"going" | "maybe">("going");
  const [items, setItems] = useState<EventItem[] | null>(null);
  // An account without a linked identity cannot have RSVPs yet — that is a
  // state, not an error worth parroting. Only the fetch failure surfaces.
  const [unavailable, setUnavailable] = useState(false);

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
          setUnavailable(false);
        }
      })
      .catch(() => {
        if (alive) setUnavailable(true);
      });
    return () => {
      alive = false;
    };
  }, [signedIn, refreshKey]);

  const goingCount = (items ?? []).filter((e) => e.rsvp_status === "going").length;
  const maybeCount = (items ?? []).filter((e) => e.rsvp_status === "maybe").length;
  const filtered = (items ?? []).filter((e) =>
    tab === "going" ? e.rsvp_status === "going" : e.rsvp_status === "maybe",
  );

  return (
    <aside className="ev-right">
      <section className="ev-panel">
        <h3 className="ev-panel-title">Your events</h3>
        {!signedIn ? (
          <p className="ev-muted">Sign in to track the events you're going to.</p>
        ) : (
          <>
            {!unavailable && (
            <div className="ev-seg ev-seg-small">
              <button
                type="button"
                className={tab === "going" ? "active" : ""}
                onClick={() => setTab("going")}
              >
                Going ({goingCount})
              </button>
              <button
                type="button"
                className={tab === "maybe" ? "active" : ""}
                onClick={() => setTab("maybe")}
              >
                Maybe ({maybeCount})
              </button>
            </div>
            )}
            {unavailable && (
              <p className="ev-muted">
                RSVPs need a linked identity — sign in with Bluesky or a
                fediverse account to track events here.
              </p>
            )}
            {!unavailable && items !== null && filtered.length === 0 && (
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
                    <span className="ev-muted">
                      {formatEventDate(e.starts_at ?? "", e.ends_at, e.is_upcoming)}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          </>
        )}
      </section>

      <section className="ev-panel">
        <div className="ev-panel-head">
          <h3 className="ev-panel-title">Your interests</h3>
          {signedIn && interests.length > 0 && (
            <button
              type="button"
              className="ev-linkbtn"
              onClick={() => onSetMode(mode === "foryou" ? "all" : "foryou")}
            >
              {mode === "foryou" ? "All events" : "Match my interests"}
            </button>
          )}
        </div>
        {!signedIn ? (
          <p className="ev-muted">
            Sign in to match events to your feed interests.
          </p>
        ) : interests.length === 0 ? (
          <p className="ev-muted">
            No interests picked yet — choose interests in your feed, and events
            matching them will show up here.
          </p>
        ) : (
          <>
            <p className="ev-muted">
              Toggle the topics you want to see{excluded.length > 0 ? ` (${interests.length - excluded.length}/${interests.length} on)` : ""}.
            </p>
            <div className="ev-topics">
              {interests.map((t) => {
                const on = !excluded.includes(t.id);
                return (
                  <button
                    key={t.id}
                    type="button"
                    className={on ? "ev-topic active" : "ev-topic"}
                    onClick={() => onToggleTopic(t.id)}
                    aria-pressed={on}
                  >
                    {t.name}
                  </button>
                );
              })}
            </div>
          </>
        )}
      </section>
    </aside>
  );
}
