import { useState, useEffect, useCallback, useRef } from "react";
import type { FeedPost, FeedFilter, SortMode, SourceCategoryData, SourceItem, SourceCategory, ProfileSummary } from "../../lib/types";
import { fetchFeed, fetchFriends, fetchSources, getSortMode, setSortMode, removeSource } from "../../lib/feed-api";
import { SourceSidebar } from "./SourceSidebar";
import { FeedColumn } from "./FeedColumn";
import { SocialPanel } from "./SocialPanel";
import { showToast } from "../shared/Toast";

/**
 * FeedLayout — the 3-panel orchestrator (BYTES-56).
 *
 * Per-source control (FR-10): the sidebar's item multi-select and category
 * checkboxes both drive the server-side filter pipeline (`sources` +
 * `source_categories`); "All" is the absence of filters (D1).
 *
 * Loading (SM-4 ≤2s): two-phase — seed = mutuals-only posts (mutuals-first
 * contract), then the full merged timeline is prefetched in the background,
 * deduped and appended. Skeleton first paint while the seed is in flight.
 */
export function FeedLayout({ viewerDid }: { viewerHandle?: string; viewerDid?: string }) {
  const [posts, setPosts] = useState<FeedPost[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [hasMore, setHasMore] = useState(true);
  const [cursor, setCursor] = useState<string | undefined>(undefined);
  const [sortMode, setSortModeState] = useState<SortMode>(getSortMode);
  const [activeFilters, setActiveFilters] = useState<FeedFilter[]>([]);
  const [selectedSources, setSelectedSources] = useState<Set<string>>(new Set());
  const [categoryEnabled, setCategoryEnabled] = useState<Record<SourceCategory, boolean>>({
    following: true,
    feeds: true,
    hashtags: true,
    subscriptions: true,
  });
  const [categories, setCategories] = useState<SourceCategoryData[]>([]);
  const [friends, setFriends] = useState<ProfileSummary[]>([]);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const prefetchedRef = useRef<FeedPost[] | null>(null);
  const seenUris = useRef<Set<string>>(new Set());

  // Category metadata (labels/icons are static; items come from the API).
  const CATEGORY_META: { key: SourceCategory; label: string; icon: string }[] = [
    { key: "following", label: "Following", icon: "👤" },
    { key: "feeds", label: "Feeds", icon: "📡" },
    { key: "hashtags", label: "Hashtags", icon: "#" },
    { key: "subscriptions", label: "Subscriptions", icon: "🔔" },
  ];

  // Load the viewer's sources into the sidebar categories.
  const refreshSources = useCallback(async () => {
    try {
      const src = await fetchSources();
      const next: SourceCategoryData[] = CATEGORY_META.map((meta) => ({
        key: meta.key,
        label: meta.label,
        icon: meta.icon,
        items: src[meta.key] ?? [],
        enabled: categoryEnabled[meta.key],
      }));
      setCategories(next);
    } catch {
      // Keep whatever we had — a sources failure must not blank the feed.
    }
  }, [categoryEnabled]);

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

  // Active filter params derived from state (per-source control contract).
  const filterParams = useCallback(() => {
    const enabled = CATEGORY_META.filter((m) => categoryEnabled[m.key]).map((m) => m.key);
    return {
      sources: [...selectedSources],
      // All four enabled == "All" mode (full merged timeline); otherwise
      // restrict to the enabled categories server-side.
      source_categories: enabled.length === CATEGORY_META.length ? undefined : enabled,
    };
  }, [categoryEnabled, selectedSources]);

  // Phase 1: seed load (mutuals-only, blocking)
  const loadSeed = useCallback(async () => {
    setLoading(true);
    setError(null);
    const fp = filterParams();
    try {
      const resp = await fetchFeed({ sort: sortMode, limit: 30, mutuals_only: true, ...fp });
      const fresh = dedup(resp.posts);
      setPosts(fresh);
      setCursor(resp.cursor);
      setHasMore(!!resp.cursor);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load feed");
    }
    setLoading(false);
  }, [sortMode, dedup, filterParams]);

  // Phase 2: full feed prefetch (background)
  const loadFull = useCallback(async () => {
    const fp = filterParams();
    try {
      const resp = await fetchFeed({ sort: sortMode, limit: 30, ...fp });
      prefetchedRef.current = resp.posts;
      // Merge prefetched into current posts (dedup + append)
      setPosts((prev) => [...prev, ...dedup(resp.posts)]);
      if (resp.cursor) setCursor(resp.cursor);
      setHasMore(!!resp.cursor);
    } catch { /* silent — seed already shown */ }
  }, [sortMode, dedup, filterParams]);

  // Full reload: reset pagination and run both phases.
  const reload = useCallback(() => {
    seenUris.current.clear();
    prefetchedRef.current = null;
    setPosts([]);
    setCursor(undefined);
    setHasMore(true);
    loadSeed().then(() => loadFull());
  }, [loadSeed, loadFull]);

  // Read-after-write: a newly created post (ComposerModal) is prepended
  // locally — no refetch, no scroll jump (feed spec §4.1).
  useEffect(() => {
    const handler = (e: Event) => {
      const post = (e as CustomEvent).detail?.post as FeedPost | undefined;
      if (!post) return;
      if (seenUris.current.has(post.uri)) return;
      seenUris.current.add(post.uri);
      setPosts((prev) => [post, ...prev.filter((p) => p.uri !== post.uri)]);
    };
    document.addEventListener("bytescape:postCreated", handler);
    return () => document.removeEventListener("bytescape:postCreated", handler);
  }, []);

  // Debounced reload for filter changes (EXPERIENCE.md 200ms primitive).
  // Watches the filter state directly so the reload always reads fresh state
  // (a debounce triggered inside the click handler would capture a stale
  // closure). The initial mount effect does the first load.
  const firstRunRef = useRef(true);
  useEffect(() => {
    if (firstRunRef.current) {
      firstRunRef.current = false;
      return;
    }
    const t = setTimeout(reload, 200);
    return () => clearTimeout(t);
  }, [selectedSources, categoryEnabled, reload]);

  // Initial load
  useEffect(() => {
    refreshSources();
    reload();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Fetch friends
  useEffect(() => {
    fetchFriends().then(setFriends).catch(() => {});
  }, []);

  // Event bus listeners
  useEffect(() => {
    const onRefresh = () => { refreshSources(); reload(); };
    const onSidebar = () => setDrawerOpen(true);
    const onAccountLinked = () => { refreshSources(); reload(); };
    const onProfileUpdated = () => { refreshSources(); reload(); };
    document.addEventListener("bytescape:refreshFeed", onRefresh);
    document.addEventListener("bytescape:openSidebar", onSidebar);
    document.addEventListener("bytescape:accountLinked", onAccountLinked);
    document.addEventListener("bytescape:profileUpdated", onProfileUpdated);
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") setDrawerOpen(false); };
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("bytescape:refreshFeed", onRefresh);
      document.removeEventListener("bytescape:openSidebar", onSidebar);
      document.removeEventListener("bytescape:accountLinked", onAccountLinked);
      document.removeEventListener("bytescape:profileUpdated", onProfileUpdated);
      document.removeEventListener("keydown", onKey);
    };
  }, [refreshSources, reload]);

  // Body scroll lock while the drawer is open (spec §7 drawer discipline).
  useEffect(() => {
    document.body.style.overflow = drawerOpen ? "hidden" : "";
    return () => { document.body.style.overflow = ""; };
  }, [drawerOpen]);

  // Sort change
  const handleSortChange = useCallback((mode: SortMode) => {
    setSortMode(mode);
    setSortModeState(mode);
    reload();
  }, [reload]);

  // Load more
  const handleLoadMore = useCallback(async () => {
    if (loadingMore || !hasMore) return;
    setLoadingMore(true);
    const fp = filterParams();
    try {
      const resp = await fetchFeed({ sort: sortMode, cursor, limit: 30, ...fp });
      const fresh = dedup(resp.posts);
      setPosts((prev) => [...prev, ...fresh]);
      setCursor(resp.cursor);
      setHasMore(!!resp.cursor);
    } catch { /* silent */ }
    setLoadingMore(false);
  }, [loadingMore, hasMore, sortMode, cursor, dedup, filterParams]);

  // Filter management — removing one filter (chip ✕ or sidebar toggle-off).
  const handleRemoveFilter = useCallback((id: string) => {
    setSelectedSources((prev) => {
      const next = new Set(prev);
      next.delete(id);
      return next;
    });
    setActiveFilters((prev) => prev.filter((f) => f.id !== id));
  }, []);

  const handleClearFilters = useCallback(() => {
    setSelectedSources(new Set());
    setActiveFilters([]);
  }, []);

  // Source item toggle (additive multi-select, D3).
  const handleToggleItem = useCallback((item: SourceItem, category: SourceCategory) => {
    setSelectedSources((prev) => {
      const next = new Set(prev);
      if (next.has(item.id)) {
        next.delete(item.id);
        setActiveFilters((prev) => prev.filter((f) => f.id !== item.id));
      } else {
        next.add(item.id);
        setActiveFilters((prev) => [
          ...prev,
          { id: item.id, label: item.label, icon: category === "following" ? "👤" : category === "feeds" ? "📡" : category === "hashtags" ? "#" : "🔔", category },
        ]);
      }
      return next;
    });
  }, []);

  // Category-level include checkbox (server-side, coarser than items).
  const handleToggleSource = useCallback((category: SourceCategory) => {
    setCategoryEnabled((prev) => {
      const next = { ...prev, [category]: !prev[category] };
      return next;
    });
  }, []);

  // Delete a source with confirmation (D4) — handled in the sidebar popup;
  // this performs the API call and cleans up the filter set (spec 5.4).
  const handleDelete = useCallback(async (item: SourceItem, category: SourceCategory) => {
    const type = category === "following" ? "follow" : category === "feeds" ? "feed" : category === "hashtags" ? "hashtag" : "subscription";
    const target = item.id.includes(":") ? item.id.split(":").slice(1).join(":") : item.id;
    try {
      await removeSource({ type, target });
      showToast(`Removed ${item.label}`);
      handleRemoveFilter(item.id);
      refreshSources();
      reload();
    } catch {
      showToast("Failed to remove source", "error");
    }
  }, [handleRemoveFilter, refreshSources, reload]);

  // Post delete (optimistic local removal)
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
          onRetry={reload}
          onPostDelete={handlePostDelete}
          categoryEnabled={categoryEnabled}
          onToggleCategory={handleToggleSource}
          viewerDid={viewerDid}
        />
        <SocialPanel friends={friends} />
      </div>

      {/* Drawer (tablet/mobile) — always mounted so the slide animation plays */}
      <div className={`drawer-overlay${drawerOpen ? " open" : ""}`} onClick={() => setDrawerOpen(false)} />
      <div className={`drawer${drawerOpen ? " open" : ""}`} aria-hidden={!drawerOpen}>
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
  );
}
