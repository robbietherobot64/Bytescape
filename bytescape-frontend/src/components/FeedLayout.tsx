import { useState, useEffect, useCallback, useRef, useMemo } from 'react';
import CategorySidebar, { type CategoryItem } from './CategorySidebar';
import SourcesPanel from './SourcesPanel';
import FeedColumn, { loadSavedInterests, loadCachedInterests, saveInterests } from './FeedColumn';
import SocialPanel from './SocialPanel';
import OAuthCallback from './OAuthCallback';
import { feedApi, subscriptionApi, rssApi, accountApi, api as authedFetch, type FeedPost, type Subscription, type RssSubscription } from '../utils/api';

const API = window.location.hostname === 'localhost' ? 'http://localhost:8080' : '';
import { hasConfiguredInterests } from './FeedColumn';
import {
  getPrefs, pinLens, toggleStar, orderByTiers,
  addSourceToLens, removeSourceFromLens, removeLens,
  type SavedLens, type ChipSource,
} from '../utils/feedPrefs';

type FeedPhase = 'loading' | 'callback' | 'feed';
type ViewMode = 'feed' | 'interests';
type SourceView =
  | { kind: 'home' }
  | { kind: 'ephemeral'; key: string; label: string }
  | { kind: 'lens'; id: string; name: string; sources: string[] };

interface NativeFollow {
  id: string;
  label?: string;
  actor?: string;
  avatar?: string;
}

interface Props {
  onExpandChat?: () => void;
}

export default function FeedLayout({ onExpandChat }: Props) {
  const [phase, setPhase] = useState<FeedPhase>('loading');
  const [posts, setPosts] = useState<FeedPost[]>([]);
  const [subscriptions, setSubscriptions] = useState<Subscription[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [feedMode, setFeedMode] = useState<'aggregated' | 'discover' | 'interests' | 'combined' | 'sources' | 'rss'>('aggregated');
  const [rssSubscriptions, setRssSubscriptions] = useState<RssSubscription[]>([]);
  const [expandedCats, setExpandedCats] = useState<Record<string, boolean>>({
    follows: false, feeds: false, hashtags: false, subscriptions: false, rss: false,
  });
  const [viewMode, setViewMode] = useState<ViewMode>('feed');
  const [hasLinkedAccounts, setHasLinkedAccounts] = useState(false);
  const [activeFilters, setActiveFilters] = useState<Set<string>>(new Set());
  const [selectedSources, setSelectedSources] = useState<Set<string>>(new Set(['follows', 'feeds', 'hashtags', 'subscriptions', 'rss']));
  const [sortMode, setSortMode] = useState<string>(() => {
    const stored = localStorage.getItem('bytescape_feed_sort') || 'new';
    // D1 (feed-refocus): chronological is the default — trust-building Home.
    // Legacy migration: 'popular' was the old auto-default; the decision
    // reversed it, so migrate the stored default once (2026-10-11).
    if (stored === 'chronological' || stored === 'popular') {
      localStorage.setItem('bytescape_feed_sort', 'new');
      return 'new';
    }
    return stored;
  });

  // ── Feed-refocus views: Home / saved lenses / ephemeral source tabs ──
  const [activeView, setActiveView] = useState<SourceView>({ kind: 'home' });
  const [ephemeralTabs, setEphemeralTabs] = useState<Array<{ key: string; label: string }>>([]);
  const [viewPosts, setViewPosts] = useState<FeedPost[]>([]);
  const [viewLoading, setViewLoading] = useState(false);
  const [lenses, setLenses] = useState<SavedLens[]>(getPrefs().lenses);
  const [, setPrefsTick] = useState(0);

  const loadSourceView = async (keys: string[]) => {
    setViewLoading(true);
    try {
      // Source views are source-driven: fetch that source's own content
      // (the New arm honors per-source categories), not the popular pool.
      const ids = keys.filter((k) => k !== 'follows:all');
      const cats = keys.includes('follows:all')
        ? 'following'
        : keys.some((k) => k.startsWith('feed:'))
          ? 'feeds'
          : 'hashtags';
      const result = await feedApi.combined(ids, undefined, undefined, undefined, 'new', undefined, cats);
      setViewPosts(result.items || []);
    } catch {
      setViewPosts([]);
    } finally {
      setViewLoading(false);
    }
  };

  const openEphemeral = (key: string, label: string) => {
    setEphemeralTabs((prev) => (prev.some((t) => t.key === key) ? prev : [...prev, { key, label }]));
    setActiveView({ kind: 'ephemeral', key, label });
    loadSourceView([key]);
  };

  // Chip taps open ephemeral source views
  useEffect(() => {
    const handler = (e: Event) => {
      const m = (e as CustomEvent).detail as ChipSource;
      const key = m.kind === 'hashtag' ? `hashtag:${m.label}` : m.kind === 'feed' ? `feed:${m.label}` : 'follows:all';
      const label = m.kind === 'following' ? 'Following' : m.kind === 'hashtag' ? `#${m.label}` : m.label;
      openEphemeral(key, label);
    };
    window.addEventListener('bytescape:openSourceView', handler);
    return () => window.removeEventListener('bytescape:openSourceView', handler);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const goHome = () => setActiveView({ kind: 'home' });

  const closeEphemeral = (key: string) => {
    setEphemeralTabs((prev) => prev.filter((t) => t.key !== key));
    if (activeView.kind === 'ephemeral' && activeView.key === key) setActiveView({ kind: 'home' });
  };

  const pinActiveView = () => {
    if (activeView.kind !== 'ephemeral') return;
    const lens = pinLens(activeView.label, [activeView.key]);
    if (lens) {
      setLenses(getPrefs().lenses);
      setPrefsTick((t) => t + 1);
      setActiveView({ kind: 'lens', id: lens.id, name: lens.name, sources: lens.sources });
    }
  };

  const starActiveView = () => {
    if (activeView.kind === 'home') return;
    const key = activeView.kind === 'ephemeral' ? activeView.key : activeView.sources[0];
    toggleStar(key);
    setPrefsTick((t) => t + 1);
    setViewPosts((prev) => [...prev]);
    setPosts((prev) => orderByTiers(prev));
  };

  const openLens = (l: SavedLens) => {
    setActiveView({ kind: 'lens', id: l.id, name: l.name, sources: l.sources });
    loadSourceView(l.sources);
  };

  const addToActiveLens = (key: string) => {
    if (activeView.kind !== 'lens' || !key) return;
    addSourceToLens(activeView.id, key);
    const updated = getPrefs().lenses.find((l) => l.id === activeView.id);
    setLenses(getPrefs().lenses);
    setPrefsTick((t) => t + 1);
    if (updated) openLens(updated);
  };

  const removeFromActiveLens = (key: string) => {
    if (activeView.kind !== 'lens') return;
    removeSourceFromLens(activeView.id, key);
    const updated = getPrefs().lenses.find((l) => l.id === activeView.id);
    setLenses(getPrefs().lenses);
    setPrefsTick((t) => t + 1);
    if (updated && updated.sources.length > 0) openLens(updated);
    else if (updated) {
      removeLens(updated.id);
      setLenses(getPrefs().lenses);
      setActiveView({ kind: 'home' });
    }
  };

  // Map sidebar category IDs to backend source_categories values
  const sourceCategories = useMemo(() => {
    if (selectedSources.size === 5 || selectedSources.size === 0) return '';
    const backendMap: Record<string, string> = { follows: 'following' };
    return Array.from(selectedSources).map(s => backendMap[s] || s).join(',');
  }, [selectedSources]);

  const toggleSource = useCallback((categoryId: string) => {
    setSelectedSources(prev => {
      const next = new Set(prev);
      if (next.has(categoryId)) next.delete(categoryId); else next.add(categoryId);
      return next;
    });
  }, []);

  // Pagination state
  const [cursor, setCursor] = useState<string | undefined>(undefined);
  const [hasMore, setHasMore] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const [prefetchedPage, setPrefetchedPage] = useState<FeedPost[] | null>(null);
  const sentinelRef = useRef<HTMLDivElement | null>(null);

  // Ref to always point at the latest loadMore (avoids stale event listener closure)
  const loadMoreRef = useRef<() => Promise<void>>(async () => {});

  // Keep a ref in sync with the latest cursor value so the pre-fetch inside loadMore
  // doesn't use a stale cursor from the useCallback closure.
  const cursorRef = useRef<string | undefined>(undefined);
  useEffect(() => { cursorRef.current = cursor; }, [cursor]);

  const loadMore = useCallback(async () => {
    console.log('[loadMore] called —', { loadingMore, hasMore, cursor, prefetchedLength: prefetchedPage?.length ?? 0, activeFiltersSize: activeFilters.size });
    if (loadingMore || !hasMore) {
      console.log('[loadMore] guard blocked —', { loadingMore, hasMore });
      return;
    }
    setLoadingMore(true);
    try {
      // If we have a pre-fetched page from Phase 2, use it instantly
      if (prefetchedPage && prefetchedPage.length > 0) {
        console.log('[loadMore] using pre-fetched page (' + prefetchedPage.length + ' items)');
        const seen = new Set(posts.map(p => p.id));
        const newPosts = prefetchedPage.filter(p => !seen.has(p.id));
        console.log('[loadMore] after dedup:', newPosts.length, 'new posts out of', prefetchedPage.length);
        if (newPosts.length === 0) {
          // All pre-fetched posts are duplicates — stop pagination
          console.log('[loadMore] no new posts in pre-fetched page, setting hasMore=false');
          setHasMore(false);
        } else {
          setPosts(prev => [...prev, ...newPosts]);
        }
        setPrefetchedPage(null);  // consumed
        // Pre-fetch the next page in the background using the latest cursor.
        // Pass the cursor as both cursor and since — the backend uses `since` to
        // skip AppView posts already shown, and `cursor` for row-level pagination.
        const savedIds = await loadSavedInterests();
        const latestCursor = cursorRef.current;
        console.log('[loadMore] pre-fetching next page with cursor:', latestCursor);
        feedApi.combined(savedIds, latestCursor, undefined, latestCursor, sortMode, undefined, sourceCategories).then(result => {
          setPrefetchedPage(result.items);
          setCursor(result.cursor || undefined);
          setHasMore(result.has_more);
          console.log('[loadMore] pre-fetch done —', { newCursor: result.cursor, hasMore: result.has_more, items: result.items.length });
        }).catch(e => {
          console.warn('[loadMore] pre-fetch failed:', e);
        });
      } else if (activeFilters.size > 0) {
        // Check for author/follows filters (collect ALL, not just first)
        const authorFilters = Array.from(activeFilters).filter(f => f.startsWith('author:') || f.startsWith('follows:'));
        if (authorFilters.length > 0) {
          const author = authorFilters.map(f =>
            f.startsWith('author:') ? f.slice(7) : f.slice(8)
          ).join(',');
          console.log('[loadMore] fetching author-filtered combined with cursor:', cursor, { author });
          const savedIds = await loadSavedInterests();
          const result = await feedApi.combined(savedIds, cursor, undefined, cursor, sortMode, author, sourceCategories);
          const seen = new Set(posts.map(p => p.id));
          const newPosts = result.items.filter(p => !seen.has(p.id));
          if (newPosts.length === 0) {
            setHasMore(false);
          } else {
            setPosts(prev => [...prev, ...newPosts]);
          }
          setCursor(result.cursor || undefined);
          if (newPosts.length > 0) {
            setHasMore(result.has_more);
          }
          console.log('[loadMore] author-filtered fetch done —', { newCursor: result.cursor, hasMore: result.has_more, items: result.items.length });
        } else {
          console.log('[loadMore] fetching filtered sources with cursor:', cursor);
          const sourcesStr = Array.from(activeFilters).join(',');
          const result = await feedApi.sources(sourcesStr, cursor);
          setPosts(prev => [...prev, ...result.items]);
          setCursor(result.cursor || undefined);
          setHasMore(result.has_more);
          console.log('[loadMore] filtered fetch done —', { newCursor: result.cursor, hasMore: result.has_more, items: result.items.length });
        }
      } else {
        console.log('[loadMore] fetching normal combined with cursor:', cursor);
        const savedIds = await loadSavedInterests();
        // Pass cursor as both cursor and since to paginate past already-shown posts
        const result = await feedApi.combined(savedIds, cursor, undefined, cursor, sortMode, undefined, sourceCategories);
        // Deduplicate against existing posts to avoid showing duplicates
        const seen = new Set(posts.map(p => p.id));
        const newPosts = result.items.filter(p => !seen.has(p.id));
        console.log('[loadMore] combined fetch done —', { newCursor: result.cursor, hasMore: result.has_more, items: result.items.length, newAfterDedup: newPosts.length });
        if (newPosts.length === 0) {
          setHasMore(false);
        } else {
          setPosts(prev => [...prev, ...newPosts]);
        }
        setCursor(result.cursor || undefined);
        if (newPosts.length > 0) {
          setHasMore(result.has_more);
        }
      }
    } catch (e) {
      console.warn('[loadMore] Failed to load more:', e);
    } finally {
      setLoadingMore(false);
    }
  }, [loadingMore, hasMore, cursor, activeFilters, prefetchedPage, posts, sortMode, sourceCategories]);

  // Keep the ref pointing at the latest loadMore on every render
  loadMoreRef.current = loadMore;

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    if (params.get('provider') && params.get('success')) {
      setPhase('callback');
      return;
    }
  }, []);

  useEffect(() => {
    const handler = () => setViewMode('interests');
    window.addEventListener('bytescape:openInterests', handler);
    return () => window.removeEventListener('bytescape:openInterests', handler);
  }, []);

  useEffect(() => {
    accountApi.list().then(accts => {
      if (accts.length > 0) setHasLinkedAccounts(true);
    }).catch(() => {});
  }, []);

  const [nativeFollows, setNativeFollows] = useState<NativeFollow[]>([])

  const [toast, setToast] = useState<{ message: string; type: string } | null>(null);
  useEffect(() => {
      const handler = (e: Event) => {
          const detail = (e as CustomEvent).detail;
          setToast(detail);
          setTimeout(() => setToast(null), 3000);
      };
      window.addEventListener('bytescape:toast', handler);
      return () => window.removeEventListener('bytescape:toast', handler);
  }, []);

  const loadSubscriptions = useCallback(async () => {
    try {
      const subs = await subscriptionApi.list();
      // Dead-platform purge: Mastodon/Lemmy-era subscriptions carry no content
      // on this AT Protocol platform (AD-00) — hide them everywhere.
      setSubscriptions(subs.filter(s => !s.source_id.startsWith('mastodon:') && !s.source_id.startsWith('lemmy:')));
    } catch {}
    try {
      const rssSubs = await rssApi.list();
      setRssSubscriptions(rssSubs);
    } catch {}
    // Load native follows
    try {
      const data = await authedFetch<{ follows: NativeFollow[] }>('/api/feed/follows');
      setNativeFollows(data.follows || []);
    } catch {}
  }, []);

  const loadFeed = useCallback(async () => {
    setLoading(true);
    setError('');
    setCursor(undefined);
    setPosts([]);

    // If we have active filters, check for author/follows filters first
    if (activeFilters.size > 0) {
      const authorFilters = Array.from(activeFilters).filter(f => f.startsWith('author:') || f.startsWith('follows:'));
      if (authorFilters.length > 0) {
        // Extract author identifiers from ALL matching filters
        const author = authorFilters.map(f =>
          f.startsWith('author:') ? f.slice(7) : f.slice(8) // Remove prefix
        ).join(',');
        try {
          const savedIds = await loadSavedInterests();
          const seed = await feedApi.combined(savedIds, undefined, 'seed', undefined, sortMode, author, sourceCategories);
          setPosts(orderByTiers(seed.items));
          setFeedMode('combined');
          setCursor(seed.cursor || undefined);
          setHasMore(seed.has_more);
          setLoading(false);
          // Phase 2 pre-fetch in background
          try {
            const full = await feedApi.combined(savedIds, undefined, 'full', seed.cursor || undefined, sortMode, author, sourceCategories);
            setPrefetchedPage(full.items);
            setCursor(full.cursor || seed.cursor || undefined);
            setHasMore(full.has_more);
          } catch (e) {
            console.warn('Phase 2 pre-fetch failed:', e);
            setCursor(seed.cursor);
            setHasMore(true);
          }
        } catch (e: any) {
          setError(e.message || 'Failed to load feed');
          setPosts([]);
          setLoading(false);
        }
        return;
      }
      // Non-author filters — use sources endpoint
      try {
        const sourcesStr = Array.from(activeFilters).join(',');
        const result = await feedApi.sources(sourcesStr);
        setPosts(result.items);
        setFeedMode('sources');
        setCursor(result.cursor || undefined);
        setHasMore(result.has_more);
      } catch (e: any) {
        setError(e.message || 'Failed to load feed');
        setPosts([]);
      } finally {
        setLoading(false);
      }
      return;
    }

    // No filters — two-phase combined feed from interests
    const savedIds = await loadSavedInterests();
    const hasSidebarSources = subscriptions.length > 0 || rssSubscriptions.length > 0;
    if (savedIds.length === 0 && !hasSidebarSources && !hasConfiguredInterests()) {
      window.dispatchEvent(new CustomEvent('bytescape:openInterests'));
      setLoading(false);
      return;
    }

    if (savedIds.length === 0 && hasSidebarSources) {
      try {
        const discover = await feedApi.discover();
        setPosts(discover.items);
        setFeedMode('discover');
        setCursor(discover.cursor || undefined);
        setHasMore(discover.has_more);
      } catch (e: any) {
        setError(e.message || 'Failed to load feed');
      }
      setLoading(false);
      return;
    }

    // PHASE 1 — seed (block UI, must be <500ms)
    let seedCursor: string | undefined;
    try {
      const seed = await feedApi.combined(savedIds, undefined, 'seed', undefined, sortMode, undefined, sourceCategories);
      setPosts(orderByTiers(seed.items));
      seedCursor = seed.cursor || undefined;
      setCursor(seedCursor);
      setHasMore(seed.has_more);
      setFeedMode('combined');
      setLoading(false);  // first paint happens here
    } catch (e) {
      // fall back to discover
      try {
        const discover = await feedApi.discover();
        setPosts(discover.items);
        setFeedMode('discover');
        setCursor(discover.cursor || undefined);
        setHasMore(discover.has_more);
      } catch (e2: any) {
        setError(e2.message || 'Failed to load feed');
        setPosts([]);
      }
      setLoading(false);
      return;
    }

    // PHASE 2 — full (pre-fetch next page in background, DON'T merge into visible feed)
    // The full results are stored as a pre-fetched "next page" that loads seamlessly
    // when the user scrolls to the bottom, instead of jarringly replacing the feed.
    try {
      const full = await feedApi.combined(savedIds, undefined, 'full', seedCursor, sortMode, undefined, sourceCategories);
      // Store as pre-fetched next page — don't merge into visible posts
      setPrefetchedPage(full.items);
      setCursor(full.cursor || seedCursor);
      setHasMore(full.has_more);
    } catch (e) {
      console.warn('Phase 2 pre-fetch failed, continuing with seed only:', e);
      // Keep seed cursor for scroll-based pagination
      setCursor(seedCursor);
      setHasMore(true);
    }
  }, [activeFilters, sortMode, sourceCategories]);

  useEffect(() => {
    const handler = () => {
      loadSubscriptions();
      loadFeed();
    };
    const refreshHandler = () => loadFeed();
    // When profile is updated (e.g. interests changed), re-sync interests from backend and reload feed
    const profileUpdatedHandler = async () => {
      await loadSavedInterests();
      loadFeed();
    };
    // Use loadMoreRef so the handler always calls the latest loadMore (avoids stale closure)
    const loadMoreHandler = () => { console.log('[event] bytescape:loadMore received'); loadMoreRef.current(); };
    window.addEventListener('bytescape:accountLinked', handler);
    window.addEventListener('bytescape:refreshFeed', refreshHandler);
    window.addEventListener('bytescape:loadMore', loadMoreHandler);
    window.addEventListener('bytescape:profileUpdated', profileUpdatedHandler);
    return () => {
      window.removeEventListener('bytescape:accountLinked', handler);
      window.removeEventListener('bytescape:refreshFeed', refreshHandler);
      window.removeEventListener('bytescape:loadMore', loadMoreHandler);
      window.removeEventListener('bytescape:profileUpdated', profileUpdatedHandler);
    };
  }, [loadSubscriptions, loadFeed]);

  useEffect(() => {
    loadSubscriptions();
    subscriptionApi.list().then(subs => {
      setSubscriptions(subs);
      const hasBootstrapSubs = subs.some(s => s.source === 'bluesky_search' || s.source === 'bluesky_feed' || s.source === 'hashtag' || s.source === 'bootstrap_hashtag');
      // Use cached interests for this synchronous bootstrap check;
      // the authoritative fetch happens inside loadFeed → loadSavedInterests()
      const savedIds = loadCachedInterests();
      if (savedIds.length > 0 && !hasBootstrapSubs) {
        subscriptionApi.bootstrap(savedIds).then(() => {
          subscriptionApi.list().then(setSubscriptions);
        }).catch(() => {});
      }
    });
    rssApi.list().then(rssSubs => setRssSubscriptions(rssSubs)).catch(() => {});
    loadFeed();
  }, [loadFeed]);

  const handleOAuthDone = useCallback(() => {
    setPhase('feed');
    loadFeed();
  }, [loadFeed]);

  const handleInterestsSelected = useCallback(async (ids: string[]) => {
    try {
      await subscriptionApi.bootstrap(ids);
      await loadSubscriptions();
      await loadFeed();
      setViewMode('feed');
    } catch (e: any) {
      setError(e.message || 'Failed to set up interests');
      throw e;
    }
  }, [loadSubscriptions, loadFeed]);

  if (phase === 'callback') {
    return <OAuthCallback onDone={handleOAuthDone} />;
  }

  const toggleExpand = (id: string) => {
    setExpandedCats(prev => ({ ...prev, [id]: !prev[id] }));
  };

  // Build source_id for each item
  const buildSourceId = (sub: Subscription): string => {
    if (sub.category === 'hashtags') {
      // Strip "mastodon:" prefix if present (DB stores "mastodon:tagname")
      const tag = sub.source_id.replace('#', '').replace(/^mastodon:/, '');
      return `hashtag:${tag}`;
    }
    if (sub.category === 'feeds') {
      if (sub.source_id.startsWith('at://')) return `feed:${sub.source_id}`;
      // Text-based feeds are search terms — use as hashtag (the interest's keyword)
      const tag = sub.source_id.replace('#', '').replace(/^mastodon:/, '');
      // Multi-word search terms: use the first word as the hashtag
      const firstWord = tag.split(/[\s,]+/)[0];
      return `hashtag:${firstWord}`;
    }
    if (sub.category === 'follows') return `follows:${sub.source_id}`;
    if (sub.category === 'subscriptions') return `follows:${sub.source_id}`;
    return sub.source_id;
  };

  const handleToggleItem = (categoryId: string, itemId: string) => {
    // Check subscriptions first
    const sub = subscriptions.find(s => s.id === itemId);
    if (sub) {
      const sourceId = buildSourceId(sub);
      setActiveFilters(prev => {
        const next = new Set(prev);
        if (next.has(sourceId)) {
          next.delete(sourceId);
        } else {
          next.add(sourceId);
        }
        return next;
      });
      return;
    }
    // Check native follows
    const follow = nativeFollows.find((f) => f.id === itemId);
    if (follow) {
      const sourceId = `follows:${follow.actor}`;
      setActiveFilters(prev => {
        const next = new Set(prev);
        if (next.has(sourceId)) {
          next.delete(sourceId);
        } else {
          next.add(sourceId);
        }
        return next;
      });
    }
  };

  const handleDeleteItem = async (categoryId: string, itemId: string) => {
    // Delete from subscriptions
    try {
      await subscriptionApi.delete(itemId);
      setSubscriptions(prev => prev.filter(s => s.id !== itemId));
    } catch {}
    // Also remove from active filters
    const sub = subscriptions.find(s => s.id === itemId);
    if (sub) {
      const sourceId = buildSourceId(sub);
      setActiveFilters(prev => {
        const next = new Set(prev);
        next.delete(sourceId);
        return next;
      });
    }
  };

  // Search handler — searches per category
  const handleSearch = async (categoryId: string, query: string): Promise<any[]> => {
    if (categoryId === 'follows') {
      // Search for people on Bluesky + Mastodon
      try {
        const results = await feedApi.searchPeople(query);
        return results;
      } catch { return []; }
    } else if (categoryId === 'hashtags') {
      // Search Mastodon hashtags + Bluesky AppView hashtags
      try {
        const results = await feedApi.searchHashtags(query);
        return results;
      } catch { return []; }
    } else if (categoryId === 'feeds') {
      // Search Bluesky feed generators
      try {
        const results = await feedApi.searchFeeds(query);
        return results;
      } catch { return []; }
    } else if (categoryId === 'subscriptions') {
      // Search Lemmy communities
      try {
        const resp = await fetch(`${API}/api/feed/search-communities?q=${encodeURIComponent(query)}`);
        const data = await resp.json();
        return data.communities || [];
      } catch { return []; }
    } else if (categoryId === 'rss') {
      // RSS — just return the URL as a searchable result if it looks like a URL
      if (query.startsWith('http://') || query.startsWith('https://')) {
        return [{
          label: query,
          source_id: query,
          description: 'Click + to subscribe to this RSS feed',
        }];
      }
      return [];
    }
    return [];
  };

  // Global search — searches across all platforms concurrently
  const handleGlobalSearch = async (query: string, mode: string = 'all'): Promise<any[]> => {
    const results: any[] = [];
    if (mode === 'all' || mode === 'people') {
      try { results.push(...await feedApi.searchPeople(query)); } catch {}
    }
    if (mode === 'all' || mode === 'hashtags') {
      try { results.push(...await feedApi.searchHashtags(query)); } catch {}
    }
    if (mode === 'all' || mode === 'feeds') {
      try { results.push(...await feedApi.searchFeeds(query)); } catch {}
    }
    if (mode === 'all' || mode === 'communities') {
      try {
        const resp = await fetch(`${API}/api/feed/search-communities?q=${encodeURIComponent(query)}`);
        const data = await resp.json();
        results.push(...(data.communities || []));
      } catch {}
    }
    // Deduplicate by source_id
    const seen = new Set();
    return results.filter(item => {
      const key = item.source_id || item.id || item.tag || item.uri || item.did;
      if (!key || seen.has(key)) return false;
      seen.add(key);
      return true;
    });
  };

  // Add a source from search results
  const handleAddSource = async (categoryId: string, source: any) => {
    try {
      if (categoryId === 'rss') {
        // RSS — subscribe via rssApi
        await rssApi.create(source.source_id || source.label);
      } else if (categoryId === 'subscriptions') {
        // Lemmy community
        await subscriptionApi.create({
          category: categoryId,
          source_id: source.source_id,
          label: source.label,
          source: 'lemmy_community',
        });
      } else {
        await subscriptionApi.create({
          category: categoryId,
          source_id: source.source_id || source.id || source.tag || source.uri || source.did,
          label: source.label || source.handle || source.name || source.tag || source.displayName,
          source: categoryId === 'follows' ? 'bluesky_follow' : categoryId === 'hashtags' ? 'hashtag' : 'bluesky_feed',
        });
      }
      await loadSubscriptions();

      // If it's a hashtag, also save as an interest so the feed picks it up
      if (categoryId === 'hashtags') {
        const sourceId = source.source_id || source.id || source.tag || source.uri || source.did;
        if (sourceId) {
          const raw = localStorage.getItem('bytescape_interests');
          const current: string[] = raw ? JSON.parse(raw) : [];
          if (!current.includes(sourceId)) {
            current.push(sourceId);
            await saveInterests(current);
          }
        }
      }

      window.dispatchEvent(new CustomEvent('bytescape:toast', { detail: { message: 'Added to your feed!', type: 'success' } }));
      // Clear search
      setSearchTexts_helper(categoryId);
    } catch (e) {
      console.warn('Failed to add source:', e);
      window.dispatchEvent(new CustomEvent('bytescape:toast', { detail: { message: 'Failed to add source', type: 'error' } }));
    }
  };

  // Global add — determines category from source type, then delegates to handleAddSource
  const handleGlobalAdd = async (source: any) => {
    let categoryId = 'follows';
    const label = source.label || '';
    if (label.startsWith('#') || source.source_type === 'hashtag' || source.tag) categoryId = 'hashtags';
    else if (source.source_type === 'feed' || source.uri?.startsWith('at://')) categoryId = 'feeds';
    else if (source.source_type === 'community' || source.instance) categoryId = 'subscriptions';
    await handleAddSource(categoryId, source);
  };

  const [searchTexts_state, setSearchTexts_state] = useState<Record<string, string>>({});
  const setSearchTexts_helper = (catId: string) => {
    setSearchTexts_state(prev => ({ ...prev, [catId]: '' }));
  };

  // Build categories for the source-selection sidebar (AP-era categories —
  // Communities/Lemmy — removed with AD-00; platform select removed 2026-10-11).
  const categories = [
    {
      id: 'follows',
      label: 'Following',
      icon: '👤',
      searchPlaceholder: 'people/actors on Bluesky',
      expanded: !!expandedCats['follows'],
      items: [
        ...nativeFollows.map(f => ({
          id: f.id,
          label: f.label || f.actor?.split('/').pop() || 'Unknown',
          enabled: true,
          source_type: 'follows',
          source_id: `follows:${f.actor}`,
          avatar: f.avatar,
        })),
        ...subscriptions.filter(s => s.category === 'follows').map(s => ({
          id: s.id,
          label: s.label,
          enabled: true,
          source_type: 'follows',
          source_id: buildSourceId(s),
        })),
      ],
    },
    {
      id: 'feeds',
      label: 'Feeds',
      icon: '📡',
      searchPlaceholder: 'Bluesky feeds + generators',
      expanded: !!expandedCats['feeds'],
      items: subscriptions.filter(s => s.category === 'feeds').map(s => ({
        id: s.id,
        label: s.label,
        enabled: true,
        source_type: 'feed',
        source_id: buildSourceId(s),
      })),
    },
    {
      id: 'hashtags',
      label: 'Hashtags',
      icon: '#',
      searchPlaceholder: 'hashtags',
      expanded: !!expandedCats['hashtags'],
      items: subscriptions.filter(s => s.category === 'hashtags').map(s => ({
        id: s.id,
        label: s.label,
        enabled: true,
        source_type: 'hashtag',
        source_id: buildSourceId(s),
      })),
    },
  ];

  return (
    <div className="feed-layout">
      <CategorySidebar
        categories={categories}
        onToggleExpand={toggleExpand}
        onToggleItem={handleToggleItem}
        onDelete={handleDeleteItem}
        activeFilters={activeFilters}
        onGlobalSearch={handleGlobalSearch}
        onGlobalAdd={handleGlobalAdd}
        selectedSources={selectedSources}
        onToggleSource={toggleSource}
      />

      <div className="feed-main" style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
        {/* Feed-refocus tab strip: Home (always first) / saved lenses / ephemeral tabs */}
        <div className="feed-tabstrip" style={{ display: 'flex', gap: 6, alignItems: 'center', flexWrap: 'wrap', padding: '8px 2px' }}>
          <SourcesPanel
            subscriptions={subscriptions}
            onOpenSource={(key, label) => openEphemeral(key, label)}
            onSearch={handleGlobalSearch}
            onAdd={handleGlobalAdd}
          />
          <button
            className="btn feed-tab"
            onClick={goHome}
            style={{
              background: activeView.kind === 'home' ? 'var(--accent)' : 'transparent',
              color: activeView.kind === 'home' ? '#000' : 'var(--text-muted)',
              border: '1px solid var(--border-color)', borderRadius: 999,
              padding: '3px 12px', fontSize: 12, cursor: 'pointer',
            }}
          >
            🏠 Home
          </button>
          {lenses.map((l) => (
            <span key={l.id} style={{ display: 'inline-flex', alignItems: 'center', gap: 2 }}>
              <button
                className="btn feed-tab feed-tab-lens"
                onClick={() => openLens(l)}
                style={{
                  background: activeView.kind === 'lens' && activeView.id === l.id ? 'var(--accent)' : 'transparent',
                  color: activeView.kind === 'lens' && activeView.id === l.id ? '#000' : 'var(--text-muted)',
                  border: '1px solid var(--border-color)', borderRadius: 999,
                  padding: '3px 12px', fontSize: 12, cursor: 'pointer',
                }}
                title={`Saved lens: ${l.sources.join(', ')}`}
              >
                🔍 {l.name}
              </button>
              <button
                title="Remove lens"
                onClick={() => {
                  removeLens(l.id);
                  setLenses(getPrefs().lenses);
                  if (activeView.kind === 'lens' && activeView.id === l.id) setActiveView({ kind: 'home' });
                }}
                style={{ background: 'none', border: 'none', color: 'var(--text-muted)', cursor: 'pointer', fontSize: 12 }}
              >
                ×
              </button>
            </span>
          ))}
          {ephemeralTabs.map((t) => (
            <button
              key={t.key}
              className="btn feed-tab feed-tab-ephemeral"
              onClick={() => openEphemeral(t.key, t.label)}
              style={{
                background: activeView.kind === 'ephemeral' && activeView.key === t.key ? 'var(--surface-secondary, rgba(255,255,255,0.08))' : 'transparent',
                color: 'var(--text-muted)',
                border: '1px dashed var(--border-color)', borderRadius: 999,
                padding: '3px 12px', fontSize: 12, cursor: 'pointer',
              }}
            >
              {t.label}
              <span
                onClick={(e) => { e.stopPropagation(); closeEphemeral(t.key); }}
                style={{ marginLeft: 6, cursor: 'pointer', opacity: 0.7 }}
                title="Close"
              >
                ×
              </span>
            </button>
          ))}
          {activeView.kind !== 'home' && (
            <span style={{ marginLeft: 'auto', display: 'flex', gap: 6, alignItems: 'center' }}>
              {activeView.kind === 'ephemeral' && (
                <button className="btn" onClick={pinActiveView} title="Save this source view as a lens"
                  style={{ fontSize: 11, padding: '2px 10px' }}>
                  📌 Pin
                </button>
              )}
              <button className="btn" onClick={starActiveView} title="Star this source — its posts jump the queue"
                style={{ fontSize: 11, padding: '2px 10px' }}>
                ★ Star
              </button>
              {activeView.kind === 'lens' && (
                <>
                  <select
                    className="btn"
                    value=""
                    onChange={(e) => addToActiveLens(e.target.value)}
                    title="Add a source to this lens"
                    style={{ fontSize: 11, padding: '2px 6px' }}
                  >
                    <option value="">+ source</option>
                    {subscriptions.map((s) => {
                      const k = buildSourceId(s);
                      return !activeView.sources.includes(k) ? (
                        <option key={k} value={k}>{s.source_id}</option>
                      ) : null;
                    })}
                  </select>
                  {activeView.sources.map((s) => (
                    <button
                      key={s}
                      onClick={() => removeFromActiveLens(s)}
                      title="Remove from lens"
                      style={{ fontSize: 10, padding: '2px 8px', color: 'var(--text-muted)' }}
                    >
                      − {s.replace(/^(hashtag|feed|follows):/, '')}
                    </button>
                  ))}
                </>
              )}
            </span>
          )}
        </div>

      <FeedColumn
        posts={activeView.kind === 'home' ? posts : viewPosts}
        loading={activeView.kind === 'home' ? loading : viewLoading}
        error={error}
        feedMode={feedMode}
        viewMode={viewMode}
        hasLinkedAccounts={hasLinkedAccounts}
        loadingMore={activeView.kind === 'home' ? loadingMore : false}
        hasMore={activeView.kind === 'home' ? hasMore : false}
        sentinelRef={sentinelRef}
        onRetry={loadFeed}
        onInterestsSelected={handleInterestsSelected}
        onOpenInterests={() => setViewMode('interests')}
        onCloseInterests={() => setViewMode('feed')}
        activeFilters={activeFilters}
        onClearFilters={() => setActiveFilters(new Set())}
        sortMode={sortMode}
        onSortChange={(newSort) => {
          setPosts([]);
          setHasMore(false);
          setPrefetchedPage(null);
          setCursor(undefined);
          setSortMode(newSort);
        }}
      />
      </div>
      <SocialPanel onExpandChat={onExpandChat} />
      <button
        className="btn feed-compose-btn"
        style={{
          position: 'fixed', right: 24, bottom: 24, zIndex: 500,
          background: 'var(--accent)', color: '#000', fontWeight: 700,
          borderRadius: 999, padding: '12px 20px', border: 'none',
          boxShadow: '0 2px 12px rgba(0,0,0,0.4)', cursor: 'pointer',
        }}
        onClick={() => window.dispatchEvent(new Event('bytescape:openComposer'))}
        title="New post"
      >
        ✎ New post
      </button>
      {toast && (
          <div className={`toast toast-${toast.type}`}>
              {toast.message}
          </div>
      )}
    </div>
  );
}