import { create } from 'zustand';
import { FeedEntry, GeneratorView, ProfileView } from '../types';

export interface FeedCacheEntry {
    entries: FeedEntry[];
    cursor: string | null;
    fetchedAt: number; // epoch ms
}

export interface FeedCacheState {
    /** Cached feed data keyed by tab name */
    cache: Record<string, FeedCacheEntry>;
    setCache: (tab: string, entries: FeedEntry[], cursor: string | null) => void;
    getCache: (tab: string, maxAgeMs?: number) => FeedCacheEntry | null;
    appendCache: (tab: string, entries: FeedEntry[], cursor: string | null) => void;
    clearCache: (tab: string) => void;
    /** Remove all cache entries whose key starts with the given prefix */
    clearCachePrefix: (prefix: string) => void;
    /** Nuke all cached data — call on account disconnect */
    clearAllCaches: () => void;

    /** Cached context data */
    cachedSavedFeeds: GeneratorView[];
    setCachedSavedFeeds: (feeds: GeneratorView[]) => void;
    cachedFollowingList: ProfileView[];
    setCachedFollowingList: (list: ProfileView[]) => void;
}

const MAX_CACHE_TABS = 15;

function enforceCacheLimit(cache: Record<string, FeedCacheEntry>): Record<string, FeedCacheEntry> {
    const keys = Object.keys(cache);
    if (keys.length <= MAX_CACHE_TABS) return cache;
    // Sort keys by fetchedAt descending (newest first)
    keys.sort((a, b) => cache[b].fetchedAt - cache[a].fetchedAt);
    const newCache: Record<string, FeedCacheEntry> = {};
    for (let i = 0; i < MAX_CACHE_TABS; i++) {
        newCache[keys[i]] = cache[keys[i]];
    }
    return newCache;
}

/**
 * Zustand store for stale-while-revalidate feed caching.
 *
 * Keyed by tab name (e.g. "all", "following", custom feed URIs).
 * Also caches sidebar context data (saved feeds list, following list).
 */
export const useFeedCacheStore = create<FeedCacheState>((set, get) => ({
    cache: {},
    setCache: (tab, entries, cursor) => set((state) => {
        const newCache = {
            ...state.cache,
            [tab]: { entries, cursor, fetchedAt: Date.now() },
        };
        return { cache: enforceCacheLimit(newCache) };
    }),
    getCache: (tab, maxAgeMs = 120_000) => {
        const entry = get().cache[tab];
        if (!entry) return null;
        if (Date.now() - entry.fetchedAt > maxAgeMs) return null;
        return entry;
    },
    appendCache: (tab, newEntries, cursor) => set((state) => {
        const existing = state.cache[tab];
        const merged = existing ? [...existing.entries, ...newEntries] : newEntries;
        const newCache = {
            ...state.cache,
            [tab]: { entries: merged, cursor, fetchedAt: existing?.fetchedAt ?? Date.now() },
        };
        return { cache: enforceCacheLimit(newCache) };
    }),

    clearCache: (tab) => set((state) => {
        const { [tab]: _, ...rest } = state.cache;
        return { cache: rest };
    }),
    clearCachePrefix: (prefix) => set((state) => {
        const filtered: Record<string, FeedCacheEntry> = {};
        for (const [key, val] of Object.entries(state.cache)) {
            if (!key.startsWith(prefix)) filtered[key] = val;
        }
        return { cache: filtered };
    }),
    clearAllCaches: () => set({
        cache: {},
        cachedSavedFeeds: [],
        cachedFollowingList: [],
    }),
    cachedSavedFeeds: [],
    setCachedSavedFeeds: (feeds) => set({ cachedSavedFeeds: feeds }),
    cachedFollowingList: [],
    setCachedFollowingList: (list) => set({ cachedFollowingList: list }),
}));
