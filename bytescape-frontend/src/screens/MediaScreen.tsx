/**
 * MediaScreen — dedicated media view (FR-12, BYTES-57).
 *
 * Grid gallery of every media item — imported (Facebook/Instagram/Threads
 * archives) and live (Bluesky post embeds) — sorted chronologically,
 * filterable by source and type (video/image). Click a cell to open the
 * lightbox; videos play inline with native controls.
 *
 * Reads GET /api/media (merged live + imported media stream).
 */
import { useCallback, useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import {
  fetchMedia,
  MEDIA_SOURCES,
  MEDIA_TYPES,
  type MediaItem,
  type MediaSource,
  type MediaType,
} from "../lib/media-api";
import { TabBar } from "../components/feed/TabBar";
import { MobileNav } from "../components/feed/MobileNav";
import { displayHandle } from "../lib/format";

/** Source badge label (non-color cue for the grid cell). */
function sourceLabel(source: string): string {
  switch (source) {
    case "bluesky":
      return "🦋 Bluesky";
    case "facebook":
      return "📘 Facebook";
    case "instagram":
      return "📸 Instagram";
    case "threads":
      return "🧵 Threads";
    default:
      return source;
  }
}

function formatDate(iso: string): string {
  const d = new Date(iso);
  return isNaN(d.getTime())
    ? iso
    : d.toLocaleDateString(undefined, {
        year: "numeric",
        month: "short",
        day: "numeric",
      });
}

export function MediaScreen({ userHandle }: { userHandle?: string }) {
  const navigate = useNavigate();
  const [items, setItems] = useState<MediaItem[]>([]);
  const [cursor, setCursor] = useState<string | null>(null);
  const [source, setSource] = useState<MediaSource>("all");
  const [mediaType, setMediaType] = useState<MediaType>("all");
  const [loading, setLoading] = useState(true);
  const [loadingMore, setLoadingMore] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [lightbox, setLightbox] = useState<MediaItem | null>(null);
  const seenIds = useRef<Set<string>>(new Set());

  const load = useCallback(
    async (c?: string | null) => {
      if (c) {
        setLoadingMore(true);
      } else {
        setLoading(true);
        setError(null);
        seenIds.current = new Set();
      }
      try {
        const res = await fetchMedia({
          source,
          media_type: mediaType,
          cursor: c ?? undefined,
          limit: 60,
        });
        const fresh = res.items.filter((it) => !seenIds.current.has(it.id));
        fresh.forEach((it) => seenIds.current.add(it.id));
        setItems((prev) => (c ? [...prev, ...fresh] : fresh));
        setCursor(res.cursor ?? null);
      } catch (e) {
        if (!c) setError((e as Error).message || "Failed to load media.");
      } finally {
        setLoading(false);
        setLoadingMore(false);
      }
    },
    [source, mediaType],
  );

  // Reload when filters change.
  useEffect(() => {
    void load();
  }, [load]);

  // Escape closes the lightbox (accessibility floor: modals close on Escape).
  useEffect(() => {
    if (!lightbox) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setLightbox(null);
    };
    document.addEventListener("keydown", onKey);
    document.body.style.overflow = "hidden";
    return () => {
      document.removeEventListener("keydown", onKey);
      document.body.style.overflow = "";
    };
  }, [lightbox]);

  const activeFilterCount =
    (source !== "all" ? 1 : 0) + (mediaType !== "all" ? 1 : 0);

  const clearFilters = () => {
    setSource("all");
    setMediaType("all");
  };

  return (
    <div className="media-screen">
      <TabBar activeTab="media" onTabChange={() => {}} userHandle={userHandle} />
      <div className="media-shell">
        <header className="media-header">
          <div>
            <h1>🎞 Media</h1>
            <p className="media-sub">
              Every photo and video — imported archives and live Bluesky posts
              together, newest first.
            </p>
          </div>
          <div className="media-header-actions">
            <button className="import-cta" onClick={() => navigate("/search")}>
              🔍 Search
            </button>
            <button
              className="import-cta primary"
              onClick={() => navigate("/import")}
            >
              📥 New Import
            </button>
          </div>
        </header>

        {/* Filter bar: source (FB/IG/Bluesky) + type (video/image) */}
        <div className="media-filter-bar">
          <div className="vault-filter-group">
            <label className="vault-filter-label">Source</label>
            <div className="vault-filters">
              {MEDIA_SOURCES.map((s) => (
                <button
                  key={s.id}
                  className={`vault-filter${source === s.id ? " active" : ""}`}
                  onClick={() => setSource(s.id)}
                >
                  {s.label}
                </button>
              ))}
            </div>
          </div>

          <div className="vault-filter-group">
            <label className="vault-filter-label">Type</label>
            <div className="vault-filters">
              {MEDIA_TYPES.map((t) => (
                <button
                  key={t.id}
                  className={`vault-filter${mediaType === t.id ? " active" : ""}`}
                  onClick={() => setMediaType(t.id)}
                >
                  {t.label}
                </button>
              ))}
            </div>
          </div>

          {activeFilterCount > 0 && (
            <div className="vault-active-filters">
              {source !== "all" && (
                <span className="vault-chip">
                  #{sourceLabel(source)}{" "}
                  <button onClick={() => setSource("all")} aria-label="Clear source filter">✕</button>
                </span>
              )}
              {mediaType !== "all" && (
                <span className="vault-chip">
                  #{MEDIA_TYPES.find((t) => t.id === mediaType)?.label}{" "}
                  <button onClick={() => setMediaType("all")} aria-label="Clear type filter">✕</button>
                </span>
              )}
              <button className="vault-clear-all" onClick={clearFilters}>
                Clear all
              </button>
            </div>
          )}
        </div>

        {error && <p className="import-error-text">⚠ {error}</p>}

        {/* Empty state */}
        {!loading && items.length === 0 && (
          <div className="media-empty">
            <p>
              {activeFilterCount > 0
                ? "No media matches your filters."
                : "No media yet."}
            </p>
            <p className="media-empty-sub">
              {activeFilterCount > 0
                ? "Try adjusting your filters or clearing them."
                : "Import a Facebook, Instagram, or Threads archive to bring your photos and videos in."}
            </p>
            {activeFilterCount > 0 ? (
              <button className="import-cta" onClick={clearFilters}>
                Clear filters
              </button>
            ) : (
              <button
                className="import-cta primary"
                onClick={() => navigate("/import")}
              >
                Start an import
              </button>
            )}
          </div>
        )}

        {/* Media grid */}
        <div className="media-grid">
          {items.map((item) => (
            <button
              key={item.id}
              className="media-grid-item"
              onClick={() => setLightbox(item)}
              aria-label={`${item.media_type === "video" ? "Video" : "Image"} from ${sourceLabel(item.source)}`}
            >
              {item.media_type === "video" ? (
                <>
                  {item.thumb_url ? (
                    <img src={item.thumb_url} alt={item.alt ?? ""} loading="lazy" />
                  ) : (
                    <div className="media-cell-fallback">▶</div>
                  )}
                  <span className="media-video-badge" aria-hidden="true">▶</span>
                </>
              ) : (
                <img src={item.thumb_url ?? item.url} alt={item.alt ?? ""} loading="lazy" />
              )}
              <span className="media-source-badge">{sourceLabel(item.source)}</span>
            </button>
          ))}
        </div>

        {loading && items.length === 0 && (
          <div className="media-grid">
            {Array.from({ length: 12 }, (_, i) => (
              <div key={i} className="skeleton media-skeleton" />
            ))}
          </div>
        )}

        {cursor && !loading && (
          <button
            className="vault-load-more"
            onClick={() => void load(cursor)}
            disabled={loadingMore}
          >
            {loadingMore ? "Loading..." : "> Load more"}
          </button>
        )}
      </div>
      <MobileNav />

      {/* Lightbox */}
      {lightbox && (
        <div
          className="media-lightbox"
          onClick={() => setLightbox(null)}
          role="dialog"
          aria-modal="true"
          aria-label={lightbox.media_type === "video" ? "Video viewer" : "Media viewer"}
        >
          {lightbox.media_type === "video" ? (
            <video src={lightbox.url} poster={lightbox.thumb_url ?? undefined} controls autoPlay />
          ) : (
            <img src={lightbox.url} alt={lightbox.alt ?? ""} />
          )}
          <div className="media-lightbox-meta">
            <span className="media-lightbox-source">{sourceLabel(lightbox.source)}</span>
            <span className="media-lightbox-author">{displayHandle(lightbox.author_handle)}</span>
            <span className="media-lightbox-date">{formatDate(lightbox.created_at)}</span>
          </div>
          {lightbox.text && <p className="media-lightbox-text">{lightbox.text}</p>}
          <button
            className="media-lightbox-close"
            onClick={(e) => { e.stopPropagation(); setLightbox(null); }}
            aria-label="Close"
          >
            ✕
          </button>
        </div>
      )}
    </div>
  );
}
