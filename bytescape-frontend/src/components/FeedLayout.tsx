import { useState, useEffect, useCallback, useRef } from 'react';
import CategorySidebar from './CategorySidebar';
import FeedColumn, { loadSavedInterests } from './FeedColumn';
import SocialPanel from './SocialPanel';
import OAuthCallback from './OAuthCallback';
import { feedApi, subscriptionApi, rssApi, accountApi, type FeedPost, type Subscription, type RssSubscription } from '../utils/api';

type FeedPhase = 'loading' | 'callback' | 'feed';
type ViewMode = 'feed' | 'interests';

interface Props {
  onExpandChat?: () => void;
}

export default function FeedLayout({ onExpandChat }: Props) {
  const [phase, setPhase] = useState<FeedPhase>('loading');
  const [posts, setPosts] = useState<FeedPost[]>([]);
  const [subscriptions, setSubscriptions] = useState<Subscription[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState('');
  const [feedMode, setFeedMode] = useState<'aggregated' | 'discover' | 'interests' | 'combined' | 'rss'>('aggregated');
  const [rssSubscriptions, setRssSubscriptions] = useState<RssSubscription[]>([]);
  const [expandedCats, setExpandedCats] = useState<Record<string, boolean>>({});
  const [viewMode, setViewMode] = useState<ViewMode>('feed');
  const [hasLinkedAccounts, setHasLinkedAccounts] = useState(false);

  // Pagination state
  const [cursor, setCursor] = useState<string | undefined>(undefined);
  const [hasMore, setHasMore] = useState(false);
  const [loadingMore, setLoadingMore] = useState(false);
  const sentinelRef = useRef<HTMLDivElement | null>(null);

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

  const loadSubscriptions = useCallback(async () => {
    try {
      const subs = await subscriptionApi.list();
      setSubscriptions(subs);
    } catch {}
    try {
      const rssSubs = await rssApi.list();
      setRssSubscriptions(rssSubs);
    } catch {}
  }, []);

  const loadRssFeed = useCallback(async () => {
    setLoading(true);
    setError('');
    try {
      const result = await rssApi.feed();
      setPosts(result.items);
      setFeedMode('rss');
    } catch (e: any) {
      setError(e.message || 'Failed to load RSS feed');
      setPosts([]);
    } finally {
      setLoading(false);
    }
  }, []);

  const [activeRssIds, setActiveRssIds] = useState<string[]>(() => {
    try {
      const raw = localStorage.getItem('bytescape_active_rss');
      return raw ? JSON.parse(raw) : [];
    } catch { return []; }
  });

  const loadFeed = useCallback(async () => {
    const activeRss = activeRssIds.length > 0;
    if (activeRss) {
      return loadRssFeed();
    }
    setLoading(true);
    setError('');
    setCursor(undefined);
    try {
      const savedIds = loadSavedInterests();
      const result = await feedApi.combined(savedIds);
      if (result.items.length > 0) {
        setPosts(result.items);
        setFeedMode('combined');
        setCursor(result.cursor || undefined);
        setHasMore(result.has_more);
      } else {
        const discover = await feedApi.discover();
        setPosts(discover.items);
        setFeedMode('discover');
        setCursor(discover.cursor || undefined);
        setHasMore(discover.has_more);
      }
    } catch (e: any) {
      try {
        const discover = await feedApi.discover();
        setPosts(discover.items);
        setFeedMode('discover');
        setCursor(discover.cursor || undefined);
        setHasMore(discover.has_more);
      } catch (e2: any) {
        setError(e2.message || 'Failed to load feed');
        setPosts([]);
        setHasMore(false);
      }
    } finally {
      setLoading(false);
    }
  }, [activeRssIds, loadRssFeed]);

  const loadMore = useCallback(async () => {
    if (loadingMore || !hasMore || !cursor) return;
    setLoadingMore(true);
    try {
      const savedIds = loadSavedInterests();
      const result = await feedApi.combined(savedIds, cursor);
      setPosts(prev => [...prev, ...result.items]);
      setCursor(result.cursor || undefined);
      setHasMore(result.has_more);
    } catch (e: any) {
      console.warn('Failed to load more:', e);
    } finally {
      setLoadingMore(false);
    }
  }, [cursor, hasMore, loadingMore]);

  useEffect(() => {
    const handler = () => {
      loadSubscriptions();
      loadFeed();
    };
    const refreshHandler = () => {
      loadFeed();
    };
    window.addEventListener('bytescape:accountLinked', handler);
    window.addEventListener('bytescape:refreshFeed', refreshHandler);
    return () => {
      window.removeEventListener('bytescape:accountLinked', handler);
      window.removeEventListener('bytescape:refreshFeed', refreshHandler);
    };
  }, [loadSubscriptions, loadFeed]);

  useEffect(() => {
    subscriptionApi.list().then(subs => {
      setSubscriptions(subs);
      const hasBootstrapSubs = subs.some(s => s.source === 'bluesky_search' || s.source === 'bluesky_feed' || s.source === 'hashtag');
      const savedIds = loadSavedInterests();
      if (savedIds.length > 0 && !hasBootstrapSubs) {
        subscriptionApi.bootstrap(savedIds).then(() => {
          subscriptionApi.list().then(setSubscriptions);
        }).catch(() => {});
      }
    });
    rssApi.list().then(rssSubs => {
      setRssSubscriptions(rssSubs);
    }).catch(() => {});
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

  const handleToggleItem = (categoryId: string, itemId: string) => {
    if (categoryId === 'rss') {
      setActiveRssIds(prev => {
        const next = prev.includes(itemId)
          ? prev.filter(id => id !== itemId)
          : [...prev, itemId];
        localStorage.setItem('bytescape_active_rss', JSON.stringify(next));
        return next;
      });
    }
  };

  const handleToggleCategory = (categoryId: string) => {
    toggleExpand(categoryId);
    if (categoryId === 'rss' && rssSubscriptions.length > 0) {
      const allIds = rssSubscriptions.map(s => s.id);
      setActiveRssIds(allIds);
      localStorage.setItem('bytescape_active_rss', JSON.stringify(allIds));
    }
  };

  const handleDeleteItem = async (categoryId: string, itemId: string) => {
    if (categoryId === 'rss') {
      try {
        await rssApi.delete(itemId);
        setRssSubscriptions(prev => prev.filter(s => s.id !== itemId));
        setActiveRssIds(prev => {
          const next = prev.filter(id => id !== itemId);
          localStorage.setItem('bytescape_active_rss', JSON.stringify(next));
          return next;
        });
      } catch {}
    }
  };

  const categories = [
    {
      id: 'follows',
      label: 'Following',
      icon: '👤',
      expanded: !!expandedCats['follows'],
      enabled: true,
      items: subscriptions.filter(s => s.category === 'follows').map(s => ({
        id: s.id,
        label: s.label,
        enabled: s.enabled,
      })),
    },
    {
      id: 'feeds',
      label: 'Feeds',
      icon: '📡',
      expanded: !!expandedCats['feeds'],
      enabled: true,
      items: subscriptions.filter(s => s.category === 'feeds').map(s => ({
        id: s.id,
        label: s.label,
        enabled: s.enabled,
      })),
    },
    {
      id: 'hashtags',
      label: 'Hashtags',
      icon: '#',
      expanded: !!expandedCats['hashtags'],
      enabled: true,
      items: subscriptions.filter(s => s.category === 'hashtags').map(s => ({
        id: s.id,
        label: s.label,
        enabled: s.enabled,
      })),
    },
    {
      id: 'subscriptions',
      label: 'Subscriptions',
      icon: '🔔',
      expanded: !!expandedCats['subscriptions'],
      enabled: true,
      items: subscriptions.filter(s => s.category === 'subscriptions').map(s => ({
        id: s.id,
        label: s.label,
        enabled: s.enabled,
      })),
    },
    {
      id: 'rss',
      label: 'RSS Feeds',
      icon: '📰',
      expanded: !!expandedCats['rss'],
      enabled: true,
      items: rssSubscriptions.map(s => ({
        id: s.id,
        label: s.label,
        enabled: activeRssIds.includes(s.id),
      })),
    },
  ];

  return (
    <div className="feed-layout">
      <CategorySidebar
        categories={categories}
        onToggleCategory={handleToggleCategory}
        onToggleItem={handleToggleItem}
        onToggleExpand={toggleExpand}
        onDelete={handleDeleteItem}
      />

      <FeedColumn
        posts={posts}
        loading={loading}
        error={error}
        feedMode={feedMode}
        viewMode={viewMode}
        hasLinkedAccounts={hasLinkedAccounts}
        loadingMore={loadingMore}
        sentinelRef={sentinelRef}
        onRetry={loadFeed}
        onInterestsSelected={handleInterestsSelected}
        onOpenInterests={() => setViewMode('interests')}
      />
      <SocialPanel onExpandChat={onExpandChat} />
    </div>
  );
}
