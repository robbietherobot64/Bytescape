import { useState } from "react";
import EventsSidebar from "./EventsSidebar";
import type { EventFilters } from "./EventsSidebar";
import EventsColumn from "./EventsColumn";
import EventsRightPanel from "./EventsRightPanel";
import EventDetail from "./EventDetail";
import CreateEventModal from "./CreateEventModal";
import type { ListParams } from "./api";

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

/** The shared Events surface: sidebar filters / list-or-detail / my-RSVPs.
 * Consumed by apps/events (standalone) and the main app's Events tab —
 * one component tree, both hosts (spec: events/site). */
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
  const [filters, setFilters] = useState<EventFilters>({
    q: "",
    date_from: "",
    date_to: "",
    location: "",
  });
  const [appliedFilters, setAppliedFilters] = useState<ListParams>({});
  const [refreshKey, setRefreshKey] = useState(0);
  const [showCreate, setShowCreate] = useState(false);
  const bump = () => setRefreshKey((k) => k + 1);

  return (
    <div className="ev-layout">
      <EventsSidebar
        filters={filters}
        onApply={(f) => {
          setFilters(f);
          setAppliedFilters({
            q: f.q || undefined,
            date_from: f.date_from ? new Date(f.date_from).toISOString() : undefined,
            date_to: f.date_to
              ? new Date(new Date(f.date_to).getTime() + 86_400_000).toISOString()
              : undefined,
            location: f.location || undefined,
          });
          select(null);
        }}
      />

      <main className="ev-main">
        <div className="ev-tabs">
          {(["upcoming", "past", "all"] as const).map((t) => (
            <button
              key={t}
              type="button"
              className={status === t ? "ev-tab active" : "ev-tab"}
              onClick={() => {
                setStatus(t);
                select(null);
              }}
            >
              {t.toUpperCase()}
            </button>
          ))}
        </div>

        {selectedUri ? (
          <EventDetail
            uri={selectedUri}
            viewer={viewer}
            onRequireSignIn={onRequireSignIn}
            onBack={() => select(null)}
            onMutated={bump}
          />
        ) : (
          <EventsColumn
            status={status}
            filters={appliedFilters}
            selectedUri={selectedUri}
            onSelect={select}
            onOpenCreate={() => {
              if (!viewer) {
                onRequireSignIn();
                return;
              }
              setShowCreate(true);
            }}
            refreshKey={refreshKey}
          />
        )}
      </main>

      <EventsRightPanel
        signedIn={!!viewer}
        selectedUri={selectedUri}
        onSelect={select}
        refreshKey={refreshKey}
      />

      {showCreate && (
        <CreateEventModal
          onClose={() => setShowCreate(false)}
          onCreated={(uri) => {
            select(uri);
            bump();
          }}
        />
      )}
    </div>
  );
}
