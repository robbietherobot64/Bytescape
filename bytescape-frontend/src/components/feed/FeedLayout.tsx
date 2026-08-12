import { useState, useEffect, useCallback, useRef } from "react";
import type { FeedPost, FeedFilter, SortMode, SourceCategoryData, SourceItem, SourceCategory, ProfileSummary } from "../../lib/types";
import { fetchFeed, fetchFriends, getSortMode, setSortMode, removeSource } from "../../lib/feed-api";
import { SourceSidebar } from "./SourceSidebar";
import { FeedColumn } from "./FeedColumn";
import { SocialPanel } from "./SocialPanel";
import { showToast } from "../shared/Toast";

/**
 * FeedLayout — the 3-panel orchestrator.
 * Two-phase loading: seed (mutuals-only) then full (background prefetch).
 * Cursor pagination with dedup. Event bus wiring.
 */
export function FeedLayout() {
  const [posts, setPosts] = useState<FeedPost[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [hasMore, setHasMore] = useState(true);
  const [cursor, setCursor] = useState<string | undefined>(undefined);
  const [sortMode, setSortModeState] = useState<SortMode>(getSortMode);
  const [activeFilters, setActiveFilters] = useState<FeedFilter[]>([]);
  const [selectedSources, setSelectedSources] = useState<Set<string>>(new Set());
  const [friends, setFriends] = useState<ProfileSummary[]>([]);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const prefetchedRef = useRef<FeedPost[] | null>(null);
  const seenUris = useRef<Set<string>>(new Set());

  // Default categories
  const categories: SourceCategoryData[] = [
    { key: "following", label: "Following", icon: "👤", items: [], enabled: true },
    { key: "feeds", label: "Feeds", icon: "📡", items: [], enabled: true },
    { key: "hashtags", label: "Hashtags", icon: "#", items: [], enabled: true },
    { key: "subscriptions", label: "Subscriptions", icon: "🔔", items: [], enabled: true },
  ];

  // Dedup helper
  const dedup = useCallback((newPosts: FeedPost[]) => {
    const fresh: FeedPost[] = [];
    for (const p of newPosts) {
      if (!seenUris.current.has(p.uri)) {
        seenUris.current.add(p.uri);
        fresh.push(p);
      }
    }
    return fresh;
  }, []);

  // Phase 1: seed load (mutuals-only, blocking)
  const loadSeed = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const resp = await fetchFeed({ sort: sortMode, limit: 30, mutuals_only: true });
      const fresh = dedup(resp.posts);
      setPosts(fresh);
      setCursor(resp.cursor);
      setHasMore(!!resp.cursor);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load feed");
    }
    setLoading(false);
  }, [sortMode, dedup]);

  // Phase 2: full feed prefetch (background)
  const loadFull = useCallback(async () => {
    try {
      const resp = await fetchFeed({ sort: sortMode, limit: 30 });
      prefetchedRef.current = resp.posts;
      // Merge prefetched into current posts (dedup + append)
      setPosts((prev) => {
        const merged = [...prev, ...dedup(resp.posts)];
        return merged;
      });
      if (resp.cursor) setCursor(resp.cursor);
      setHasMore(!!resp.cursor);
    } catch { /* silent — seed already shown */ }
  }, [sortMode, dedup]);

  // Initial load
  useEffect(() => {
    seenUris.current.clear();
    prefetchedRef.current = null;
    loadSeed().then(() => loadFull());
  }, [loadSeed, loadFull]);

  // Fetch friends
  useEffect(() => {
    fetchFriends().then(setFriends).catch(() => {});
  }, []);

  // Event bus listeners
  useEffect(() => {
    const onRefresh = () => { seenUris.current.clear(); loadSeed(); };
    const onSidebar = () => setDrawerOpen(true);
    document.addEventListener("bytescape:refreshFeed", onRefresh);
    document.addEventListener("bytescape:openSidebar", onSidebar);
    return () => {
      document.removeEventListener("bytescape:refreshFeed", onRefresh);
      document.removeEventListener("bytescape:openSidebar", onSidebar);
    };
  }, [loadSeed]);

  // Sort change
  const handleSortChange = useCallback((mode: SortMode) => {
    setSortMode(mode);
    setSortModeState(mode);
    seenUris.current.clear();
    setPosts([]);
    setCursor(undefined);
    setHasMore(true);
  }, []);

  // Load more
  const handleLoadMore = useCallback(async () => {
    if (loadingMore || !hasMore) return;
    setLoadingMore(true);
    try {
      const resp = await fetchFeed({ sort: sortMode, cursor, limit: 30 });
      const fresh = dedup(resp.posts);
      setPosts((prev) => [...prev, ...fresh]);
      setCursor(resp.cursor);
      setHasMore(!!resp.cursor);
    } catch { /* silent */ }
    setLoadingMore(false);
  }, [loadingMore, hasMore, sortMode, cursor, dedup]);

  // Filter management
  const handleRemoveFilter = useCallback((id: string) => {
    setActiveFilters((prev) => prev.filter((f) => f.id !== id));
    setSelectedSources((prev) => { const next = new Set(prev); next.delete(id); return next; });
  }, []);

  const handleClearFilters = useCallback(() => {
    setActiveFilters([]);
    setSelectedSources(new Set());
  }, []);

  // Source toggle
  const handleToggleItem = useCallback((item: SourceItem, category: SourceCategory) => {
    setSelectedSources((prev) => {
      const next = new Set(prev);
      if (next.has(item.id)) {
        next.delete(item.id);
        setActiveFilters((prev) => prev.filter((f) => f.id !== item.id));
      } else {
        next.add(item.id);
        setActiveFilters((prev) => [...prev, { id: item.id, label: item.label, icon: category === "following" ? "👤" : category === "feeds" ? "📡" : category === "hashtags" ? "#" : "🔔", category }]);
      }
      return next;
    });
  }, []);

  const handleToggleSource = useCallback((_category: SourceCategory) => {
    // Toggle category enabled state — triggers server-side filter
    seenUris.current.clear();
    loadSeed();
  }, [loadSeed]);

  const handleDelete = useCallback(async (item: SourceItem, category: SourceCategory) => {
    try {
      await removeSource({ type: category === "following" ? "follow" : category === "feeds" ? "feed" : category === "hashtags" ? "hashtag" : "subscription", target: item.id });
      showToast(`Removed ${item.label}`);
      seenUris.current.clear();
      loadSeed();
    } catch { showToast("Failed to remove source", "error"); }
  }, [loadSeed]);

  // Post delete
  const handlePostDelete = useCallback((uri: string) => {
    setPosts((prev) => prev.filter((p) => p.uri !== uri));
    seenUris.current.delete(uri);
  }, []);

  return (
    <>
      <div className="feed-layout">
        <SourceSidebar
          categories={categories}
          activeFilters={new Set(activeFilters.map((f) => f.id))}
          selectedSources={selectedSources}
          onToggleItem={handleToggleItem}
          onToggleSource={handleToggleSource}
          onDelete={handleDelete}
          variant="panel"
        />
        <FeedColumn
          posts={posts}
          loading={loading}
          error={error}
          loadingMore={loadingMore}
          hasMore={hasMore}
          activeFilters={activeFilters}
          onRemoveFilter={handleRemoveFilter}
          onClearFilters={handleClearFilters}
          sortMode={sortMode}
          onSortChange={handleSortChange}
          onLoadMore={handleLoadMore}
          onRetry={() => { seenUris.current.clear(); loadSeed(); }}
          onPostDelete={handlePostDelete}
        />
        <SocialPanel friends={friends} />
      </div>

      {/* Drawer (tablet/mobile) */}
      {drawerOpen && (
        <>
          <div className="drawer-overlay" onClick={() => setDrawerOpen(false)} />
          <div className={`drawer${drawerOpen ? " open" : ""}`}>
            <SourceSidebar
              categories={categories}
              activeFilters={new Set(activeFilters.map((f) => f.id))}
              selectedSources={selectedSources}
              onToggleItem={handleToggleItem}
              onToggleSource={handleToggleSource}
              onDelete={handleDelete}
              variant="drawer"
              onClose={() => setDrawerOpen(false)}
            />
          </div>
        </>
      )}
    </>
  );
}
