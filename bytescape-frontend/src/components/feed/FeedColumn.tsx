import { useState, useEffect, useRef } from "react";
import type { FeedPost, FeedFilter, SortMode } from "../../lib/types";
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
}

/** Skeleton shimmer cards for first paint. */
function SkeletonCards() {
  return (
    <>
      {[0, 1, 2].map((i) => (
        <div key={i} className="skeleton-card">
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
}: Props) {
  const [mobileSourcesOpen, setMobileSourcesOpen] = useState(false);
  const sentinelRef = useRef<HTMLDivElement>(null);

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

  return (
    <div className="feed-column">
      {/* Toolbar */}
      <div className="feed-toolbar" style={{ position: "relative" }}>
        <button
          className="toolbar-sources-btn"
          onClick={() => setMobileSourcesOpen(!mobileSourcesOpen)}
        >
          ☰ Sources ▾
        </button>
        {mobileSourcesOpen && (
          <div className="search-results" style={{ position: "absolute", top: "100%", left: 12, right: 12, zIndex: 200 }}>
            {(["following", "feeds", "hashtags", "subscriptions"] as const).map((cat) => (
              <div key={cat} className="search-result-item" onClick={() => { setMobileSourcesOpen(false); }}>
                <span style={{ fontSize: 14 }}>{cat === "following" ? "👤" : cat === "feeds" ? "📡" : cat === "hashtags" ? "#" : "🔔"}</span>
                <span style={{ textTransform: "capitalize" }}>{cat}</span>
              </div>
            ))}
          </div>
        )}
        <div className="toolbar-sort">
          <button className={`sort-btn${sortMode === "new" ? " active" : ""}`} onClick={() => onSortChange("new")}>New</button>
          <button className={`sort-btn${sortMode === "popular" ? " active" : ""}`} onClick={() => onSortChange("popular")}>Popular</button>
        </div>
      </div>

      {/* Filter chips */}
      <FilterChipBar filters={activeFilters} onRemove={onRemoveFilter} onClearAll={onClearFilters} />

      {/* Post stream */}
      <div className="feed-stream">
        {loading && posts.length === 0 ? (
          <SkeletonCards />
        ) : error ? (
          <div className="feed-empty">
            <div className="fe-icon">⚠</div>
            <div className="fe-title">Error loading feed</div>
            <div className="fe-desc">{error}</div>
            <button className="fe-retry" onClick={onRetry}>{"> RETRY"}</button>
          </div>
        ) : posts.length === 0 ? (
          <div className="feed-empty">
            <div className="fe-icon">📭</div>
            <div className="fe-title">No posts yet</div>
            <div className="fe-desc">Follow some people or add feeds to populate your timeline.</div>
          </div>
        ) : (
          <>
            {posts.map((post) => (
              <PostCard key={post.uri} post={post} onDelete={onPostDelete} />
            ))}
            {hasMore && (
              <div className="feed-load-more-container" ref={sentinelRef}>
                <button className="feed-load-more" onClick={onLoadMore} disabled={loadingMore}>
                  {loadingMore ? "Loading..." : "> LOAD MORE POSTS"}
                </button>
              </div>
            )}
          </>
        )}
      </div>
    </div>
  );
}
