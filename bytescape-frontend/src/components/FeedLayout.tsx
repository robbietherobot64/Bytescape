import { useState, useEffect, useCallback } from 'react';
import CategorySidebar from './CategorySidebar';
import FeedColumn, { loadSavedInterests } from './FeedColumn';
import SocialPanel from './SocialPanel';
import OAuthCallback from './OAuthCallback';
import { feedApi, subscriptionApi, accountApi, type FeedPost, type Subscription } from '../utils/api';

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
  const [feedMode, setFeedMode] = useState<'aggregated' | 'discover' | 'interests' | 'combined'>('aggregated');
  const [expandedCats, setExpandedCats] = useState<Record<string, boolean>>({});
  const [viewMode, setViewMode] = useState<ViewMode>('feed');
  const [hasLinkedAccounts, setHasLinkedAccounts] = useState(false);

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
  }, []);

  const loadFeed = useCallback(async () => {
    setLoading(true);
    setError('');
    try {
      const savedIds = loadSavedInterests();
      const result = await feedApi.combined(savedIds);
      if (result.items.length > 0) {
        setPosts(result.items);
        setFeedMode('combined');
      } else {
        const discover = await feedApi.discover();
        setPosts(discover.items);
        setFeedMode('discover');
      }
    } catch (e: any) {
      try {
        const discover = await feedApi.discover();
        setPosts(discover.items);
        setFeedMode('discover');
      } catch (e2: any) {
        setError(e2.message || 'Failed to load feed');
        setPosts([]);
      }
    } finally {
      setLoading(false);
    }
  }, []);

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
  ];

  return (
    <div className="feed-layout">
      <CategorySidebar
        categories={categories}
        onToggleCategory={() => {}}
        onToggleItem={() => {}}
        onToggleExpand={toggleExpand}
      />

      <FeedColumn
        posts={posts}
        loading={loading}
        error={error}
        feedMode={feedMode}
        viewMode={viewMode}
        hasLinkedAccounts={hasLinkedAccounts}
        onRetry={loadFeed}
        onInterestsSelected={handleInterestsSelected}
        onOpenInterests={() => setViewMode('interests')}
      />
      <SocialPanel onExpandChat={onExpandChat} />
    </div>
  );
}
