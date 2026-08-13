import { useState, useEffect, useRef } from "react";
import type { FeedPost, FeedFilter, SortMode, SourceCategory } from "../../lib/types";
import { PostCard } from "./PostCard";
import { FilterChipBar } from "./FilterChipBar";

interface Props {
  posts: FeedPost[];
  loading: boolean;
  error: string | null;
  loadingMore: boolean;
  hasMore: boolean;
  activeFilters: FeedFilter[];
  onRemoveFilter: (id: string) => void;
  onClearFilters: () => void;
  sortMode: SortMode;
  onSortChange: (mode: SortMode) => void;
  onLoadMore: () => void;
  onRetry: () => void;
  onPostDelete: (uri: string) => void;
  /** Category include state — drives the server-side filter (spec 6.1.5) */
  categoryEnabled: Record<SourceCategory, boolean>;
  onToggleCategory: (category: SourceCategory) => void;
  /** Viewer's AT DID — powers own-post/own-comment affordances on cards. */
  viewerDid?: string;
}

const CATEGORY_OPTIONS: { key: SourceCategory; label: string; icon: string }[] = [
  { key: "following", label: "Following", icon: "👤" },
  { key: "feeds", label: "Feeds", icon: "📡" },
  { key: "hashtags", label: "Hashtags", icon: "#" },
  { key: "subscriptions", label: "Subscriptions", icon: "🔔" },
];

/** Skeleton shimmer cards for first paint (EXPERIENCE.md state pattern). */
function SkeletonCards() {
  return (
    <>
      {[0, 1, 2].map((i) => (
        <div key={i} className="skeleton-card" aria-hidden="true">
          <div className="skel-header">
            <div className="skel-avatar skeleton" />
            <div>
              <div className="skel-name skeleton" />
              <div className="skel-handle skeleton" />
            </div>
          </div>
          <div className="skel-text skeleton" />
          <div className="skel-text-short skeleton" />
        </div>
      ))}
    </>
  );
}

export function FeedColumn({
  posts, loading, error, loadingMore, hasMore,
  activeFilters, onRemoveFilter, onClearFilters,
  sortMode, onSortChange, onLoadMore, onRetry, onPostDelete,
  categoryEnabled, onToggleCategory, viewerDid,
}: Props) {
  const [mobileSourcesOpen, setMobileSourcesOpen] = useState(false);
  const sourcesRef = useRef<HTMLDivElement>(null);
  const sentinelRef = useRef<HTMLDivElement>(null);

  // Open the slide-out drawer (mobile/tablet). On desktop the sidebar is
  // already visible, so dispatching unconditionally is harmless.
  const openDrawer = () => {
    document.dispatchEvent(new CustomEvent("bytescape:openSidebar"));
  };

  // Close the Sources dropdown on outside click
  useEffect(() => {
    const handler = (e: MouseEvent) => {
      if (sourcesRef.current && !sourcesRef.current.contains(e.target as Node)) {
        setMobileSourcesOpen(false);
      }
    };
    document.addEventListener("mousedown", handler);
    return () => document.removeEventListener("mousedown", handler);
  }, []);

  // Infinite scroll sentinel
  useEffect(() => {
    if (!sentinelRef.current || !hasMore || loading) return;
    const obs = new IntersectionObserver(
      (entries) => { if (entries[0]?.isIntersecting) onLoadMore(); },
      { rootMargin: "200px" },
    );
    obs.observe(sentinelRef.current);
    return () => obs.disconnect();
  }, [hasMore, loading, onLoadMore]);

  // Dispatch loadMore on custom event
  useEffect(() => {
    const handler = () => onLoadMore();
    document.addEventListener("bytescape:loadMore", handler);
    return () => document.removeEventListener("bytescape:loadMore", handler);
  }, [onLoadMore]);

  const allEnabled = CATEGORY_OPTIONS.every((c) => categoryEnabled[c.key]);

  return (
    <div className="feed-column">
      {/* Toolbar (sort-first on mobile, sc-mobile-sort) */}
      <div className="feed-toolbar">
        <button
          className="toolbar-drawer-btn"
          onClick={openDrawer}
          aria-label="Open sources panel"
          title="Open sources"
        >
          ☰
        </button>
        <div className="toolbar-sources" ref={sourcesRef}>
          <button
            className="toolbar-sources-btn"
            onClick={() => setMobileSourcesOpen(!mobileSourcesOpen)}
            aria-expanded={mobileSourcesOpen}
          >
            Sources ▾
          </button>
          {mobileSourcesOpen && (
            <div className="sources-dropdown">
              <div className="sources-dropdown-title">
                {allEnabled ? "All sources" : "Filtered sources"}
              </div>
              {CATEGORY_OPTIONS.map((cat) => (
                <label key={cat.key} className="sources-dropdown-item">
                  <input
                    type="checkbox"
                    checked={categoryEnabled[cat.key]}
                    onChange={() => onToggleCategory(cat.key)}
                  />
                  <span>{cat.icon}</span>
                  <span>{cat.label}</span>
                </label>
              ))}
            </div>
          )}
        </div>
        <div className="toolbar-sort">
          <button className={`sort-btn${sortMode === "new" ? " active" : ""}`} onClick={() => onSortChange("new")}>New</button>
          <button className={`sort-btn${sortMode === "popular" ? " active" : ""}`} onClick={() => onSortChange("popular")}>Popular</button>
        </div>
      </div>

      {/* Filter chips (additive multi-select, per-chip removal) */}
      <FilterChipBar filters={activeFilters} onRemove={onRemoveFilter} onClearAll={onClearFilters} />

      {/* Post stream */}
      <div className="feed-stream">
        {loading && posts.length === 0 ? (
          <SkeletonCards />
        ) : error ? (
          <div className="feed-empty">
            <div className="fe-icon">⚠</div>
            <div className="fe-title">CONNECTION ERROR</div>
            <div className="fe-desc">{error}</div>
            <button className="fe-retry" onClick={onRetry}>{"> RETRY"}</button>
          </div>
        ) : posts.length === 0 ? (
          <div className="feed-empty">
            <div className="fe-icon">📭</div>
            <div className="fe-title">No posts yet</div>
            <div className="fe-desc">
              {activeFilters.length > 0 || !allEnabled
                ? "NO CONTENT MATCHING FILTERS — Adjust your source filters to see posts."
                : "Follow some people or add feeds to populate your timeline."}
            </div>
            {activeFilters.length > 0 && (
              <button className="fe-retry" onClick={onClearFilters}>Clear all</button>
            )}
          </div>
        ) : (
          <>
            {posts.map((post) => (
              <PostCard key={post.uri} post={post} onDelete={onPostDelete} viewerDid={viewerDid} />
            ))}
            {hasMore && (
              <div className="feed-load-more-container" ref={sentinelRef}>
                <button className="feed-load-more" onClick={onLoadMore} disabled={loadingMore}>
                  {loadingMore ? "Loading..." : "> LOAD MORE POSTS"}
                </button>
              </div>
            )}
            {!hasMore && posts.length > 0 && (
              <div className="feed-end">{"> END OF FEED — you've read it all"}</div>
            )}
          </>
        )}
      </div>
    </div>
  );
}
