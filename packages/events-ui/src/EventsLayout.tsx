import { useEffect, useMemo, useState } from "react";
import EventsColumn from "./EventsColumn";
import EventsRightPanel from "./EventsRightPanel";
import EventDetail from "./EventDetail";
import CreateEventModal from "./CreateEventModal";
import { eventsApi } from "./api";
import type { InterestTopic, ListParams } from "./api";

export interface EventsViewer {
  username: string;
  dids: string[];
}

interface EventsLayoutProps {
  /** Signed-in identity (hosts fetch it — web from its token, events from
   * /api/auth/session); null = anonymous visitor. */
  viewer: EventsViewer | null;
  /** Anonymous participation → hosts route to sign-in (SSO hop / login). */
  onRequireSignIn: () => void;
  /** Selection is host-controlled when these props are provided (the events
   * SPA routes /event/:uri); otherwise the layout keeps it internally. */
  selectedUri?: string | null;
  onSelectedUriChange?: (uri: string | null) => void;
}

const STATUS_TABS = [
  ["upcoming", "Upcoming"],
  ["past", "Past"],
  ["all", "All"],
] as const;

/** The shared Events surface: a feed-width column of events plus a right
 * rail that manages your events and your interests. Consumed by apps/events
 * (standalone) and the main app's Events tab — one component tree, both
 * hosts (spec: events/site + events/browse).
 *
 * Filters stay out of the reading column: a compact toolbar carries status,
 * search, and a collapsed Filters disclosure; the feed's interests translate
 * into the default listing (a Ska subscriber sees ska events). */
export default function EventsLayout({
  viewer,
  onRequireSignIn,
  selectedUri: controlledUri,
  onSelectedUriChange,
}: EventsLayoutProps) {
  const [internalUri, setInternalUri] = useState<string | null>(null);
  const selectedUri = controlledUri !== undefined ? controlledUri : internalUri;
  const select = (uri: string | null) => {
    if (onSelectedUriChange) onSelectedUriChange(uri);
    else setInternalUri(uri);
  };

  const [status, setStatus] = useState<"all" | "upcoming" | "past">("upcoming");
  const [q, setQ] = useState("");
  const [appliedQ, setAppliedQ] = useState("");
  const [filtersOpen, setFiltersOpen] = useState(false);
  const [dateFrom, setDateFrom] = useState("");
  const [dateTo, setDateTo] = useState("");
  const [location, setLocation] = useState("");
  const [interests, setInterests] = useState<InterestTopic[]>([]);
  const [excluded, setExcluded] = useState<string[]>([]);
  const [mode, setMode] = useState<"foryou" | "all">("all");
  const [refreshKey, setRefreshKey] = useState(0);
  const [showCreate, setShowCreate] = useState(false);

  // Search commits after a pause — no request per keystroke.
  useEffect(() => {
    const timer = setTimeout(() => setAppliedQ(q.trim()), 300);
    return () => clearTimeout(timer);
  }, [q]);

  // Feed interests → events. Loaded once per session; a viewer with
  // interests defaults to "for you" (their everyday experience), a viewer
  // without interests sees everything.
  useEffect(() => {
    if (!viewer) {
      setInterests([]);
      setExcluded([]);
      setMode("all");
      return;
    }
    let alive = true;
    eventsApi
      .interests()
      .then((res) => {
        if (!alive) return;
        setInterests(res.topics);
        setExcluded([]);
        setMode(res.topics.length > 0 ? "foryou" : "all");
      })
      .catch(() => {
        if (alive) {
          setInterests([]);
          setExcluded([]);
          setMode("all");
        }
      });
    return () => {
      alive = false;
    };
  }, [viewer]);

  const activeTopics = useMemo(
    () => interests.map((t) => t.id).filter((id) => !excluded.includes(id)),
    [interests, excluded],
  );
  const personalized = mode === "foryou" && activeTopics.length > 0;

  const filters: ListParams = useMemo(
    () => ({
      q: appliedQ || undefined,
      date_from: dateFrom ? new Date(dateFrom).toISOString() : undefined,
      date_to: dateTo
        ? new Date(new Date(dateTo).getTime() + 86_400_000).toISOString()
        : undefined,
      location: location.trim() || undefined,
      topics: personalized ? activeTopics.join(",") : undefined,
    }),
    [appliedQ, dateFrom, dateTo, location, personalized, activeTopics],
  );

  const advancedCount = [dateFrom, dateTo, location.trim()].filter(Boolean).length;

  const toggleTopic = (id: string) => {
    if (mode === "all") setMode("foryou");
    setExcluded((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id],
    );
  };

  return (
    <div className="ev-page">
      <main className="ev-center">
        <div className="ev-toolbar">
          <div className="ev-seg" role="tablist" aria-label="Event time range">
            {STATUS_TABS.map(([value, label]) => (
              <button
                key={value}
                type="button"
                role="tab"
                aria-selected={status === value}
                className={status === value ? "active" : ""}
                onClick={() => {
                  setStatus(value);
                  select(null);
                }}
              >
                {label}
              </button>
            ))}
          </div>
          <input
            className="ev-search"
            type="search"
            placeholder="Search events…"
            value={q}
            onChange={(e) => setQ(e.target.value)}
          />
          <button
            type="button"
            className={filtersOpen ? "ev-btn active" : "ev-btn"}
            onClick={() => setFiltersOpen((v) => !v)}
            title="Date and location filters"
          >
            Filters{advancedCount > 0 ? ` (${advancedCount})` : ""} {filtersOpen ? "▴" : "▾"}
          </button>
          <button
            type="button"
            className="ev-btn ev-btn-primary"
            onClick={() => {
              if (!viewer) {
                onRequireSignIn();
                return;
              }
              setShowCreate(true);
            }}
          >
            + New event
          </button>
        </div>

        {filtersOpen && (
          <div className="ev-filters">
            <label>
              <span>From</span>
              <input type="date" value={dateFrom} onChange={(e) => setDateFrom(e.target.value)} />
            </label>
            <label>
              <span>To</span>
              <input type="date" value={dateTo} onChange={(e) => setDateTo(e.target.value)} />
            </label>
            <label className="ev-filters-grow">
              <span>Location</span>
              <input
                type="text"
                placeholder="city, venue…"
                value={location}
                onChange={(e) => setLocation(e.target.value)}
              />
            </label>
            <button
              type="button"
              className="ev-btn"
              onClick={() => {
                setDateFrom("");
                setDateTo("");
                setLocation("");
              }}
            >
              Clear
            </button>
          </div>
        )}

        {personalized && (
          <p className="ev-scope">
            Matching your interests:{" "}
            {interests
              .filter((t) => !excluded.includes(t.id))
              .map((t) => t.name)
              .join(", ")}
            {" · "}
            <button type="button" className="ev-linkbtn" onClick={() => setMode("all")}>
              show all events
            </button>
          </p>
        )}

        {selectedUri ? (
          <EventDetail
            uri={selectedUri}
            viewer={viewer}
            onRequireSignIn={onRequireSignIn}
            onBack={() => select(null)}
            onMutated={() => setRefreshKey((k) => k + 1)}
          />
        ) : (
          <EventsColumn
            status={status}
            filters={filters}
            activeTopics={activeTopics}
            personalized={personalized}
            selectedUri={selectedUri}
            onSelect={select}
            onShowAll={() => setMode("all")}
            refreshKey={refreshKey}
          />
        )}
      </main>

      <EventsRightPanel
        signedIn={!!viewer}
        selectedUri={selectedUri}
        onSelect={select}
        refreshKey={refreshKey}
        interests={interests}
        excluded={excluded}
        mode={mode}
        onToggleTopic={toggleTopic}
        onSetMode={setMode}
      />

      {showCreate && (
        <CreateEventModal
          onClose={() => setShowCreate(false)}
          onCreated={(uri) => {
            select(uri);
            setRefreshKey((k) => k + 1);
          }}
        />
      )}
    </div>
  );
}
