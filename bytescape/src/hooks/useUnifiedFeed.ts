/**
 * useUnifiedFeed — Bounded-state feed data hook (v15 rebuild)
 *
 * Manages feed data retrieval, caching, pagination, and per-tab isolation
 * for the five feed tabs: All, Following, Subscribed, Groups, RSS.
 *
 * Design principles:
 * - Hard cap of 150 items per tab (prevents WebKitGTK RGBA bitmap accumulation)
 * - Cursor-based pagination (no client-side offset tracking)
 * - Stale-while-revalidate: cached data renders instantly, background refresh
 * - Per-tab isolation: inactive tabs retain state but don't fetch
 * - Source toggles on Following tab for multi-platform filtering
 *
 * Related files:
 * - src/types/index.ts — FeedPage, FeedTabState, FeedTab, LinkedFeedSource
 * - src/store/index.ts — FeedCacheStore (Zustand)
 * - src/utils/adapters.ts — adaptBlueskyPost, deduplicateFeedEntries
 * - src/screens/FeedScreen.tsx — primary consumer
 * - src/providers/DataProvider.ts — backend command bridge
 */

import { useState, useCallback, useEffect, useRef, useMemo } from 'react';
import type {
  AuthStatus,
  FeedEntry,
  FeedPage,
  FeedTab,
  GeneratorView,
  LinkedFeedSource,
  ProfileView,
} from '../types';
import { LIVE_TABS } from '../types';
import { adaptBlueskyPost, deduplicateFeedEntries } from '../utils/adapters';
import { useFeedCacheStore } from '../store';
import { useDataProvider } from '../providers';
import { isAnyVideoPlaying } from '../components/VideoPlayer';

// ═══════════════════════════════════════════════════════════════════════════════
// Re-exports for backward compatibility (consumers import from this file)
// ═══════════════════════════════════════════════════════════════════════════════

export type { FeedTab } from '../types';
export { LIVE_TABS, FEED_TAB_LABELS } from '../types';

/** Special filter token meaning "do not narrow by source". */
export const FEED_FILTER_ALL = '__all__';

/**
 * Returns custom feed URIs, excluding Bluesky's built-in following feed URI.
 */
export function customFeedUris(feeds: GeneratorView[]): string[] {
  return feeds
    .map(f => f.uri)
    .filter(uri => !uri.includes('app.bsky.feed.generator/following'));
}

// ═══════════════════════════════════════════════════════════════════════════════
// Constants
// ═══════════════════════════════════════════════════════════════════════════════

const MAX_ENTRIES = 150;        // Hard cap per tab — prevents WebKitGTK RGBA bitmap accumulation
const DEFAULT_PAGE_SIZE = 50;   // Configurable via settings — larger for richer initial load
const STALE_THRESHOLD_MS = 120_000; // 2 minutes — render cached, then background refresh
const AUTO_REFRESH_MS = 120_000;    // 2 minutes auto-refresh — slower to avoid disrupting video playback
const EXPLICIT_KEYWORDS = [
  'porn',
  'pornhub',
  'xvideos',
  'xnxx',
  'xhamster',
  'redtube',
  'onlyfans',
  'hentai',
  'nsfw',
  '18+',
  'xxx',
];
const EXPLICIT_DOMAIN_RE = /(pornhub|xvideos|xnxx|xhamster|redtube|onlyfans)\./i;

export type FeedMediaFilter = 'all' | 'images' | 'video' | 'short' | 'long' | 'articles';

interface FeedQueryIdentity {
  tab: FeedTab;
  sourceFilter: string;
  selectedFeedUris: string[];
  selectedHashtagsFilter: string[];
  mediaFilter: FeedMediaFilter;
}

/** Stable cache key for one concrete feed query identity. */
export function buildFeedQueryKey(identity: FeedQueryIdentity): string {
  return JSON.stringify({
    tab: identity.tab,
    sourceFilter: identity.sourceFilter,
    selectedFeedUris: [...identity.selectedFeedUris].sort(),
    selectedHashtagsFilter: [...identity.selectedHashtagsFilter].sort(),
    mediaFilter: identity.mediaFilter,
  });
}

/** Keep newest-first ordering while enforcing the bounded feed cap. */
export function capNewestFirstEntries(entries: FeedEntry[], maxEntries: number): FeedEntry[] {
  if (entries.length <= maxEntries) return entries;
  return entries.slice(0, maxEntries);
}

export function isLikelyExplicitEntry(entry: FeedEntry): boolean {
  const content = [
    entry.content,
    entry.link_title,
    entry.link_description,
    entry.link_url,
    entry.author_handle,
    ...(entry.media_urls || []),
  ].join(' ').toLowerCase();

  if (EXPLICIT_DOMAIN_RE.test(content)) return true;
  return EXPLICIT_KEYWORDS.some(keyword => content.includes(keyword));
}

export function hasExplicitTagOptIn(tags: string[]): boolean {
  const normalized = tags.map(tag => tag.toLowerCase());
  return normalized.some(tag => EXPLICIT_KEYWORDS.some(keyword => tag.includes(keyword)));
}

function entryHasVideo(entry: FeedEntry): boolean {
  return !!(
    entry.media_kinds?.some(k => k === 'video') ||
    entry.media_urls.some(u => /\.(mp4|webm|mov|m3u8)$/i.test(u))
  );
}

function entryHasImages(entry: FeedEntry): boolean {
  return !!(
    entry.media_urls.length > 0 &&
    (!entry.media_kinds || entry.media_kinds.some(k => k === 'image'))
  );
}

function matchesMediaFilter(entry: FeedEntry, filter: FeedMediaFilter): boolean {
  if (filter === 'all') return true;

  const hasVideo = entryHasVideo(entry);
  const hasImages = entryHasImages(entry);
  const textLen = (entry.content || '').length;
  const isArticle = entry.item_type === 'Article' || entry.item_type === 'Link' || (entry.link_url && entry.link_title);

  switch (filter) {
    case 'images':
      return hasImages && !hasVideo;
    case 'video':
      return hasVideo;
    case 'short':
      return textLen > 0 && textLen <= 300 && !hasImages && !hasVideo && !isArticle;
    case 'long':
      return textLen > 300 && !isArticle;
    case 'articles':
      return !!isArticle;
    default:
      return true;
  }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Utility: nest owner replies under parent posts
// ═══════════════════════════════════════════════════════════════════════════════

function nestOwnerReplies(entries: FeedEntry[]): FeedEntry[] {
  const uriToIndex = new Map<string, number>();
  for (let i = 0; i < entries.length; i++) {
    const e = entries[i];
    if (e.id) uriToIndex.set(e.id, i);
    if (e.original_url) uriToIndex.set(e.original_url, i);
    if (e.syndicated_uri) uriToIndex.set(e.syndicated_uri, i);
  }

  const replyIndices = new Set<number>();
  for (let i = 0; i < entries.length; i++) {
    const entry = entries[i];
    if (!entry.reply_parent_uri) continue;
    const parentIdx = uriToIndex.get(entry.reply_parent_uri);
    if (parentIdx === undefined) continue;
    const parent = entries[parentIdx];
    if (!parent.owner_replies) parent.owner_replies = [];
    parent.owner_replies.push(entry);
    replyIndices.add(i);
  }

  return entries.filter((_, i) => !replyIndices.has(i));
}

// ═══════════════════════════════════════════════════════════════════════════════
// Hook options & return types
// ═══════════════════════════════════════════════════════════════════════════════

interface UseUnifiedFeedOptions {
  auth: AuthStatus | null;
  activeTab: FeedTab;
  mediaFilter?: FeedMediaFilter;
  selectedFeedUris: string[];
  pageSize?: number;
  // Legacy compat — kept for FeedScreen but largely unused in new pipeline
  selectedHashtagsFilter?: string[];
  archiveSourceFilter?: string;
  autoRefreshFeeds?: boolean;
  /** When true, posts from followed users are excluded unless they match an active hashtag filter */
  followsDisabled?: boolean;
}

interface UseUnifiedFeedReturn {
  feedEntries: FeedEntry[];
  isLoading: boolean;
  feedError: string | null;
  hasMore: boolean;
  loadMore: () => Promise<void>;
  refresh: () => Promise<void>;
  isLoadingMore: boolean;
  // Source toggles (Following tab)
  linkedSources: LinkedFeedSource[];
  sourceToggles: Record<string, boolean>;
  setSourceToggle: (sourceId: string, enabled: boolean) => void;
  // Metadata
  savedFeeds: GeneratorView[];
  // Legacy compat — kept so FeedScreen destructuring doesn't break
  cursor: string | null;
  isFetchingMore: boolean;
  followingList: ProfileView[];
  followedHashtags: string[];
  setFollowedHashtags: (tags: string[]) => void;
  vaultSources: string[];
  archiveTotal: number;
  fetchFeed: () => Promise<void>;
  handleLoadMore: () => Promise<void>;
  setFeedEntries: React.Dispatch<React.SetStateAction<FeedEntry[]>>;
}

// ═══════════════════════════════════════════════════════════════════════════════
// Main hook
// ═══════════════════════════════════════════════════════════════════════════════

export function useUnifiedFeed({
  auth,
  activeTab,
  mediaFilter = 'all',
  selectedFeedUris,
  pageSize = DEFAULT_PAGE_SIZE,
  selectedHashtagsFilter,
  archiveSourceFilter,
  autoRefreshFeeds = true,
  followsDisabled = false,
}: UseUnifiedFeedOptions): UseUnifiedFeedReturn {
  const provider = useDataProvider();
  const feedCache = useFeedCacheStore();

  // ── Local state ──
  const [isLoading, setIsLoading] = useState(false);
  const [isLoadingMore, setIsLoadingMore] = useState(false);
  const [feedError, setFeedError] = useState<string | null>(null);
  const [savedFeeds, setSavedFeeds] = useState<GeneratorView[]>([]);
  const [linkedSources, setLinkedSources] = useState<LinkedFeedSource[]>([]);
  const [sourceToggles, setSourceTogglesState] = useState<Record<string, boolean>>({});
  const [followedHashtags, setFollowedHashtags] = useState<string[]>([]);
  const [vaultSources, setVaultSources] = useState<string[]>([]);
  const [followingList, setFollowingList] = useState<ProfileView[]>([]);
  const [archiveTotal, setArchiveTotal] = useState<number>(0);

  // Ref to prevent concurrent fetches
  const fetchingRef = useRef(false);
  const autoRefreshTimerRef = useRef<ReturnType<typeof setInterval> | null>(null);
  const mountedRef = useRef(true);

  useEffect(() => {
    mountedRef.current = true;
    return () => { mountedRef.current = false; };
  }, []);

  // ── Resolve effective source filter ──
  const effectiveSourceFilter = archiveSourceFilter && archiveSourceFilter !== FEED_FILTER_ALL
    ? archiveSourceFilter : undefined;

  // ── Resolve effective tags from followed hashtags + active hashtag filters ──
  // When specific tag chips are selected, use ONLY those (narrow view).
  // When nothing is selected (empty array), use ALL followed hashtags (broad view).
  // When __disabled__, use none.
  const effectiveTags = useMemo(() => {
    if (selectedHashtagsFilter && selectedHashtagsFilter.length > 0) {
      if (selectedHashtagsFilter.length === 1 && selectedHashtagsFilter[0] === '__disabled__') {
        return []; // Tags disabled via master checkbox
      }
      return [...selectedHashtagsFilter]; // Specific chips selected — narrow to those
    }
    return [...followedHashtags]; // No selection — show all followed
  }, [followedHashtags, selectedHashtagsFilter]);

  const hasSelectedHashtagChips = useMemo(() => {
    return !!(
      selectedHashtagsFilter &&
      selectedHashtagsFilter.length > 0 &&
      !(selectedHashtagsFilter.length === 1 && selectedHashtagsFilter[0] === '__disabled__')
    );
  }, [selectedHashtagsFilter]);

  const explicitContentOptIn = useMemo(() => {
    return hasExplicitTagOptIn(selectedHashtagsFilter ?? []);
  }, [selectedHashtagsFilter]);

  // ── Resolve effective feed URIs (user-selected or all saved) ──
  const effectiveFeedUris = useMemo(() => {
    if (selectedFeedUris.length > 0) {
      if (selectedFeedUris.length === 1 && selectedFeedUris[0] === '__disabled__') {
        return []; // Feeds disabled via master checkbox
      }
      return selectedFeedUris.filter(u => u !== '__disabled__'); // Specific chips selected
    }
    return customFeedUris(savedFeeds); // No selection — use all saved feeds
  }, [selectedFeedUris, savedFeeds]);

  const queryKey = useMemo(() => {
    return buildFeedQueryKey({
      tab: activeTab,
      sourceFilter: effectiveSourceFilter ?? FEED_FILTER_ALL,
      selectedFeedUris,
      selectedHashtagsFilter: selectedHashtagsFilter ?? [],
      mediaFilter,
    });
  }, [activeTab, effectiveSourceFilter, mediaFilter, selectedFeedUris, selectedHashtagsFilter]);

  // ── Fetch a single page from the backend ──
  const fetchPage = useCallback(async (
    tab: FeedTab,
    cursor: string | null,
    limit: number,
  ): Promise<FeedPage> => {
    const lensFetchLimit = mediaFilter === 'video' ? Math.max(limit * 4, 120) : limit;

    switch (tab) {
      case 'all': {
        const allTabTags = hasSelectedHashtagChips ? effectiveTags : [];

        // Backend returns FeedPage directly — pass tags + feed URIs
        // Query-side media filtering keeps video lens pagination stable.
        const page = await provider.getTimelineUnified({
          tags: allTabTags,
          feedUris: effectiveFeedUris,
          limit: lensFetchLimit,
          cursor,
          vaultOffset: 0,
          sourceFilter: effectiveSourceFilter ?? null,
          mediaFilter: mediaFilter === 'all' ? null : mediaFilter,
        });

        // Keep a client-side fallback media filter in case backend media-filter
        // support is unavailable or partially rolled out.
        const filteredItems = mediaFilter === 'all'
          ? page.items
          : page.items.filter(item => matchesMediaFilter(item, mediaFilter));

        return {
          items: filteredItems,
          cursor: page.cursor,
          has_more: page.has_more,
        };
      }

      case 'following': {
        // Bluesky timeline + Mastodon home timeline, merged
        const results: FeedEntry[] = [];
        let nextTimelineCursor: string | null = null;
        const enabledSources = Object.entries(sourceToggles)
          .filter(([, enabled]) => enabled)
          .map(([id]) => id);

        // If no toggles loaded yet, fetch all; otherwise respect toggles
        const fetchBluesky = enabledSources.length === 0 || enabledSources.includes('bluesky');
        const fetchMastodon = enabledSources.length === 0 || enabledSources.includes('mastodon');

        const promises: Promise<void>[] = [];

        if (fetchBluesky) {
          promises.push(
            provider.getTimeline({ limit: lensFetchLimit, cursor: cursor ?? undefined })
              .then(([posts, timelineCursor]) => {
                nextTimelineCursor = timelineCursor ?? null;
                results.push(...posts.map(adaptBlueskyPost));
              })
              .catch(() => {}) // non-critical — Bluesky may not be connected
          );
        }

        if (fetchMastodon) {
          promises.push(
            provider.mastodonGetTimeline({ limit: lensFetchLimit, maxId: cursor ?? undefined })
              .then(entries => {
                results.push(...entries);
              })
              .catch(() => {}) // non-critical — Mastodon may not be connected
          );
        }

        await Promise.all(promises);

        // Sort merged results by timestamp descending
        results.sort((a, b) => (b.timestamp || 0) - (a.timestamp || 0));
        const deduped = deduplicateFeedEntries(results);
        const filtered = mediaFilter === 'all'
          ? deduped
          : deduped.filter(item => matchesMediaFilter(item, mediaFilter));

        return {
          items: filtered.slice(0, lensFetchLimit),
          cursor: nextTimelineCursor,
          has_more: nextTimelineCursor != null,
        };
      }

      case 'subscribed': {
        // Bluesky custom feeds + Mastodon hashtag timelines, merged
        const results: FeedEntry[] = [];
        let nextUnifiedCursor: string | null = null;
        const promises: Promise<void>[] = [];
        const hashtagFetchLimit = mediaFilter === 'video'
          ? Math.max(Math.min(lensFetchLimit, 120), 40)
          : Math.min(lensFetchLimit, 20);

        // Bluesky custom feeds (if any feed URIs exist)
        if (effectiveFeedUris.length > 0) {
          promises.push(
            provider.getUnifiedFeed({
              tags: effectiveTags,
              feedUris: effectiveFeedUris,
              limit: lensFetchLimit,
              cursor,
            }).then(([posts, unifiedCursor]) => {
              nextUnifiedCursor = unifiedCursor ?? null;
              results.push(...posts.map(adaptBlueskyPost));
            }).catch(() => {})
          );
        }

        // Mastodon hashtag timelines — fetch for each followed hashtag
        for (const tag of effectiveTags) {
          promises.push(
            provider.mastodonGetHashtagTimeline({ hashtag: tag, limit: hashtagFetchLimit })
              .then(posts => {
                results.push(...posts.map(adaptBlueskyPost));
              })
              .catch(() => {}) // Mastodon may not be connected
          );
        }

        await Promise.all(promises);

        // Sort merged results by timestamp descending
        results.sort((a, b) => (b.timestamp || 0) - (a.timestamp || 0));
        const deduped = deduplicateFeedEntries(results);
        const filtered = mediaFilter === 'all'
          ? deduped
          : deduped.filter(item => matchesMediaFilter(item, mediaFilter));

        return {
          items: filtered.slice(0, lensFetchLimit),
          cursor: nextUnifiedCursor,
          has_more: nextUnifiedCursor != null,
        };
      }

      case 'groups': {
        // Backend returns FeedPage directly
        return provider.getGroupsFeed({ limit, cursor });
      }

      case 'forums': {
        const page = await provider.getTimelineUnified({
          tags: [],
          feedUris: [],
          limit: lensFetchLimit,
          cursor,
          vaultOffset: 0,
          sourceFilter: null,
          mediaFilter: mediaFilter === 'all' ? null : mediaFilter,
        });

        const threadiverseSources = ['lemmy', 'mbin', 'piefed'];
        const filteredItems = page.items.filter(item => 
          threadiverseSources.includes(item.source?.toLowerCase() || '') &&
          matchesMediaFilter(item, mediaFilter)
        );

        return {
          items: filteredItems,
          cursor: page.cursor,
          has_more: page.has_more,
        };
      }

      case 'rss': {
        // Placeholder — no RSS backend yet
        return { items: [], cursor: null, has_more: false };
      }

      default:
        return { items: [], cursor: null, has_more: false };
    }
  }, [provider, effectiveFeedUris, effectiveSourceFilter, effectiveTags, hasSelectedHashtagChips, mediaFilter, sourceToggles]);

  // ── Get cached state for active tab ──
  const getCachedState = useCallback(() => {
    return feedCache.getCache(queryKey, STALE_THRESHOLD_MS);
  }, [feedCache, queryKey]);

  // ── Core fetch: load first page or refresh ──
  // On refresh, MERGES new items with existing cache so auto-refresh
  // doesn't wipe the feed while the user is reading/watching video.
  const fetchFeed = useCallback(async () => {
    if (fetchingRef.current || !mountedRef.current) return;
    fetchingRef.current = true;
    setIsLoading(true);
    setFeedError(null);

    try {
      const page = await fetchPage(activeTab, null, pageSize);
      if (!mountedRef.current) return;

      // Merge with existing cache — prepend new items, deduplicate
      const existing = feedCache.getCache(queryKey, Infinity)?.entries ?? [];
      const merged = [...page.items, ...existing];
      const deduped = deduplicateFeedEntries(merged);
      const nested = nestOwnerReplies(deduped);
      const capped = capNewestFirstEntries(nested, MAX_ENTRIES);

      feedCache.setCache(queryKey, capped, page.cursor ?? feedCache.getCache(queryKey, Infinity)?.cursor ?? null);
    } catch (err) {
      if (mountedRef.current) {
        setFeedError(err instanceof Error ? err.message : String(err));
      }
    } finally {
      if (mountedRef.current) setIsLoading(false);
      fetchingRef.current = false;
    }
  }, [activeTab, fetchPage, pageSize, feedCache, queryKey]);

  // ── Load more (pagination) ──
  const loadMore = useCallback(async () => {
    const cached = feedCache.getCache(queryKey, Infinity);
    if (!cached?.cursor || fetchingRef.current || !mountedRef.current) return;

    fetchingRef.current = true;
    setIsLoadingMore(true);

    try {
      const page = await fetchPage(activeTab, cached.cursor, pageSize);
      if (!mountedRef.current) return;

      const merged = [...cached.entries, ...page.items];
      const deduped = deduplicateFeedEntries(merged);
      const nested = nestOwnerReplies(deduped);

      // Keep newest-first semantics in load-more just like refresh path.
      const capped = capNewestFirstEntries(nested, MAX_ENTRIES);

      feedCache.setCache(queryKey, capped, page.cursor);
    } catch (err) {
      if (mountedRef.current) {
        setFeedError(err instanceof Error ? err.message : String(err));
      }
    } finally {
      if (mountedRef.current) setIsLoadingMore(false);
      fetchingRef.current = false;
    }
  }, [activeTab, fetchPage, pageSize, feedCache, queryKey]);

  // ── Source toggle management (Following tab) ──
  const setSourceToggle = useCallback((sourceId: string, enabled: boolean) => {
    setSourceTogglesState(prev => ({ ...prev, [sourceId]: enabled }));
  }, []);

  // ── Load saved feeds + linked sources on mount ──
  useEffect(() => {
    if (!auth) return;

    // Load saved feeds
    provider.listSavedFeeds()
      .then(feeds => { if (mountedRef.current) setSavedFeeds(feeds); })
      .catch(() => {}); // non-critical

    // Load linked sources for source toggles
    import('@tauri-apps/api/core').then(({ invoke }) => {
      invoke<LinkedFeedSource[]>('get_linked_feed_sources')
        .then(sources => {
          if (!mountedRef.current) return;
          setLinkedSources(sources);
          // Initialize toggles: all connected sources enabled by default
          const toggles: Record<string, boolean> = {};
          for (const s of sources) {
            toggles[s.id] = s.connected;
          }
          setSourceTogglesState(toggles);
        })
        .catch(() => {}); // non-critical
    });

    // Load followed hashtags from local DB, then sync from Mastodon
    provider.listFollowedHashtags()
      .then(localTags => {
        if (mountedRef.current) setFollowedHashtags(localTags);
        // Sync followed tags from Mastodon instance → merge into local DB
        return provider.mastodonGetFollowedTags()
          .then(async remoteTags => {
            if (!mountedRef.current || remoteTags.length === 0) return;
            // Add any remote tags not already in local DB
            const localSet = new Set(localTags.map(t => t.toLowerCase()));
            const newTags = remoteTags.filter(t => !localSet.has(t.toLowerCase()));
            for (const tag of newTags) {
              await provider.addFollowedHashtag({ hashtag: tag }).catch(() => {});
            }
            // Re-read the full list after sync
            if (mountedRef.current && newTags.length > 0) {
              const refreshed = await provider.listFollowedHashtags().catch(() => localTags);
              if (mountedRef.current) setFollowedHashtags(refreshed);
            }
          })
          .catch(() => {}); // Mastodon may not be connected
      })
      .catch(() => {});

    // Load vault sources for platform filter dropdown
    provider.listVaultSources()
      .then(sources => { if (mountedRef.current) setVaultSources(sources); })
      .catch(() => {});

    // Load following list (contacts) for the side panel
    provider.listContacts()
      .then(contacts => { if (mountedRef.current) setFollowingList(contacts); })
      .catch(() => {});

    // Load archive total
    provider.countArchivePosts()
      .then(count => { if (mountedRef.current) setArchiveTotal(count); })
      .catch(() => {});
  }, [auth, provider]);

  // ── Re-fetch when savedFeeds resolves (fixes race where fetchFeed fires before feeds load) ──
  const savedFeedsLoadedRef = useRef(false);
  useEffect(() => {
    if (savedFeeds.length > 0 && !savedFeedsLoadedRef.current) {
      savedFeedsLoadedRef.current = true;
      // Saved feeds just loaded — re-fetch subscribed/all tabs if active
      if (activeTab === 'subscribed' || activeTab === 'all') {
        fetchFeed();
      }
    }
  }, [savedFeeds, activeTab, fetchFeed]);

  // ── Re-fetch when query identity changes (tab + source + chips + media lens) ──
  const lastQueryKeyRef = useRef<string | null>(null);
  useEffect(() => {
    if (!auth) return;
    if (lastQueryKeyRef.current === null) {
      lastQueryKeyRef.current = queryKey;
      return;
    }
    if (lastQueryKeyRef.current !== queryKey) {
      lastQueryKeyRef.current = queryKey;
      fetchFeed();
    }
  }, [auth, fetchFeed, queryKey]);

  // ── Fetch on tab switch (stale-while-revalidate) ──
  useEffect(() => {
    if (!auth) return;

    const cached = getCachedState();
    if (!cached) {
      // No cache or stale — foreground fetch
      fetchFeed();
    } else {
      // Cache exists and is fresh — background refresh
      fetchFeed();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeTab, auth, queryKey]);

  // ── Auto-refresh for live tabs ──
  useEffect(() => {
    if (autoRefreshTimerRef.current) {
      clearInterval(autoRefreshTimerRef.current);
      autoRefreshTimerRef.current = null;
    }

    if (!auth || !autoRefreshFeeds || !LIVE_TABS.includes(activeTab)) return;

    autoRefreshTimerRef.current = setInterval(() => {
      // Skip auto-refresh if a video is actively playing to prevent
      // re-renders that cause choppy playback or pipeline teardown
      if (!fetchingRef.current && mountedRef.current && !isAnyVideoPlaying()) {
        fetchFeed();
      }
    }, AUTO_REFRESH_MS);

    return () => {
      if (autoRefreshTimerRef.current) {
        clearInterval(autoRefreshTimerRef.current);
        autoRefreshTimerRef.current = null;
      }
    };
  }, [auth, activeTab, autoRefreshFeeds, fetchFeed]);

  // ── Derive current state from cache ──
  const cached = feedCache.getCache(queryKey, Infinity);
  const rawEntries = cached?.entries ?? [];
  const currentCursor = cached?.cursor ?? null;
  const hasMore = currentCursor != null;

  // ── Apply client-side filters for instant reactivity ──
  // The cache stores ALL fetched entries. Filtering happens here so
  // changing chips/dropdowns instantly narrows the visible feed without re-fetching.

  /** Extract hashtags from post text (matches FeedEntryCard's extractHashtags) */
  const extractPostTags = useCallback((text: string | undefined): Set<string> => {
    if (!text) return new Set();
    const matches = text.match(/#[\w\u00C0-\u024F\u1E00-\u1EFF]+/g);
    if (!matches) return new Set();
    return new Set(matches.map(t => t.replace(/^#/, '').toLowerCase()));
  }, []);

  // Determine filter intent from the chip state arrays
  const feedsDisabled = selectedFeedUris.length === 1 && selectedFeedUris[0] === '__disabled__';
  const tagsDisabled = selectedHashtagsFilter !== undefined
    && selectedHashtagsFilter.length === 1 && selectedHashtagsFilter[0] === '__disabled__';
  // Specific chips actively selected? (not "show all", not disabled)
  const hasSpecificTagChips = selectedHashtagsFilter !== undefined
    && selectedHashtagsFilter.length > 0
    && !tagsDisabled;

  const feedEntries = useMemo(() => {
    let entries = rawEntries;

    // Default-safe behavior: hide likely explicit content unless user explicitly
    // requested adult tags in the active hashtag chip filter.
    if (!explicitContentOptIn) {
      entries = entries.filter(entry => !isLikelyExplicitEntry(entry));
    }

    // Source filter (platform dropdown)
    if (effectiveSourceFilter) {
      entries = entries.filter(e =>
        e.source?.toLowerCase() === effectiveSourceFilter.toLowerCase()
      );
    }

    // Hashtag content filter — ONLY applies when the user has narrowed to hashtags only:
    // 1. Specific hashtag chips selected → filter to only posts with those exact #hashtags
    // 2. Both feeds AND follows disabled + tags enabled → filter by ALL followed hashtags
    // NEVER applies on the 'following' tab (that tab is purely about followed accounts).
    if (activeTab !== 'following') {
      if (hasSpecificTagChips) {
        // Scenario 1: narrow to specific selected tags
        const selectedLower = new Set(selectedHashtagsFilter!.map(t => t.toLowerCase()));
        entries = entries.filter(e => {
          const postTags = extractPostTags(e.content);
          for (const st of selectedLower) {
            if (postTags.has(st)) return true;
          }
          return false;
        });
      } else if (feedsDisabled && followsDisabled && !tagsDisabled && followedHashtags.length > 0) {
        // Scenario 2: BOTH feeds and follows off, tags on → show only hashtag-matching posts
        const allTagsLower = new Set(followedHashtags.map(t => t.toLowerCase()));
        entries = entries.filter(e => {
          const postTags = extractPostTags(e.content);
          for (const ft of allTagsLower) {
            if (postTags.has(ft)) return true;
          }
          return false;
        });
      }
    }

    return entries;
  }, [rawEntries, explicitContentOptIn, effectiveSourceFilter, hasSpecificTagChips, selectedHashtagsFilter, extractPostTags, feedsDisabled, tagsDisabled, followedHashtags, followsDisabled, activeTab]);

  // ── Merge vault sources with linked platform sources for filter dropdown ──
  // Only show sources that have a live connected account.
  // Import-only sources (facebook, instagram, etc.) are excluded from the feed
  // filter dropdown unless they correspond to a connected linked account.
  const connectedSourceIds = useMemo(() => {
    return new Set(
      linkedSources
        .filter(ls => ls.connected)
        .map(ls => ls.id.toLowerCase())
    );
  }, [linkedSources]);

  const mergedSources = useMemo(() => {
    const sources = new Set<string>();
    // Only include vault sources that match a connected linked account
    for (const vs of vaultSources) {
      if (connectedSourceIds.has(vs.toLowerCase())) {
        sources.add(vs);
      }
    }
    // Always include connected platform IDs so filter values match FeedEntry.source
    for (const ls of linkedSources) {
      if (ls.connected) sources.add(ls.id);
    }
    return Array.from(sources).sort();
  }, [vaultSources, linkedSources, connectedSourceIds]);

  // ── Legacy compat setFeedEntries — writes directly to cache ──
  const setFeedEntries: React.Dispatch<React.SetStateAction<FeedEntry[]>> = useCallback((action) => {
    const current = feedCache.getCache(queryKey, Infinity)?.entries ?? [];
    const newEntries = typeof action === 'function' ? action(current) : action;
    feedCache.setCache(queryKey, capNewestFirstEntries(newEntries, MAX_ENTRIES), currentCursor);
  }, [feedCache, queryKey, currentCursor]);

  return {
    feedEntries,
    isLoading,
    feedError,
    hasMore,
    loadMore,
    refresh: fetchFeed,
    isLoadingMore,
    linkedSources,
    sourceToggles,
    setSourceToggle,
    savedFeeds,
    // Legacy compat
    cursor: currentCursor,
    isFetchingMore: isLoadingMore,
    followingList,
    followedHashtags,
    setFollowedHashtags,
    vaultSources: mergedSources,
    archiveTotal,
    fetchFeed,
    handleLoadMore: loadMore,
    setFeedEntries,
  };
}
