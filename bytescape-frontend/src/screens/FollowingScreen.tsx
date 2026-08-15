import { useState, useEffect } from 'react';
import { api, rssApi, type RssSubscription } from '../utils/api';

interface FollowingItem {
  id: string;
  name: string;
  handle: string;
  source: string;
  avatar?: string;
}

type SourceTab = 'all' | 'bluesky' | 'mastodon' | 'lemmy' | 'rss';

const SOURCE_TABS: { key: SourceTab; label: string }[] = [
  { key: 'all', label: 'All' },
  { key: 'bluesky', label: '🦋 Bluesky' },
  { key: 'mastodon', label: '🐘 Mastodon' },
  { key: 'lemmy', label: '🐹 Lemmy' },
  { key: 'rss', label: '📡 RSS' },
];

const SOURCE_EMOJI: Record<string, string> = {
  bluesky: '🦋',
  mastodon: '🐘',
  lemmy: '🐹',
  rss: '📡',
  bytescape: '🏠',
};

export default function FollowingScreen() {
  const [following, setFollowing] = useState<FollowingItem[]>([]);
  const [rssSubscriptions, setRssSubscriptions] = useState<RssSubscription[]>([]);
  const [loading, setLoading] = useState(true);
  const [activeTab, setActiveTab] = useState<SourceTab>('all');
  const [unfollowing, setUnfollowing] = useState<Set<string>>(new Set());

  useEffect(() => {
    loadData();
  }, []);

  async function loadData() {
    try {
      const [followData, rssData] = await Promise.allSettled([
        api<FollowingItem[]>('/api/following'),
        rssApi.list(),
      ]);
      if (followData.status === 'fulfilled') setFollowing(followData.value);
      if (rssData.status === 'fulfilled') setRssSubscriptions(rssData.value);
    } catch {
      // silent
    } finally {
      setLoading(false);
    }
  }

  async function handleUnfollow(item: FollowingItem) {
    if (unfollowing.has(item.id)) return;
    setUnfollowing(prev => new Set(prev).add(item.id));
    try {
      await api(`/api/profile/${encodeURIComponent(item.handle)}/unfollow`, { method: 'POST' });
      setFollowing(prev => prev.filter(f => f.id !== item.id));
    } catch {
      // silent
    } finally {
      setUnfollowing(prev => {
        const next = new Set(prev);
        next.delete(item.id);
        return next;
      });
    }
  }

  async function handleUnsubscribe(rss: RssSubscription) {
    try {
      await rssApi.delete(rss.id);
      setRssSubscriptions(prev => prev.filter(r => r.id !== rss.id));
    } catch {
      // silent
    }
  }

  const filteredFollowing = activeTab === 'all'
    ? following
    : following.filter(f => f.source.startsWith(activeTab));

  const filteredRss = activeTab === 'all' || activeTab === 'rss'
    ? rssSubscriptions
    : [];

  const totalCount = filteredFollowing.length + filteredRss.length;

  if (loading) {
    return (
      <div className="screen following-screen">
        <div className="following-header">
          <h1 className="following-title">Following</h1>
        </div>
        <div className="following-loading">Loading your follows...</div>
      </div>
    );
  }

  return (
    <div className="screen following-screen">
      <div className="following-header">
        <h1 className="following-title">Following</h1>
        <span className="following-count">{totalCount} account{totalCount !== 1 ? 's' : ''}</span>
      </div>

      <div className="following-tabs">
        {SOURCE_TABS.map(tab => (
          <button
            key={tab.key}
            className={`following-tab ${activeTab === tab.key ? 'active' : ''}`}
            onClick={() => setActiveTab(tab.key)}
          >
            {tab.label}
          </button>
        ))}
      </div>

      <div className="following-list">
        {filteredFollowing.map(item => {
          const emoji = SOURCE_EMOJI[item.source] || '🔗';
          return (
            <div key={item.id} className="following-card">
              <div className="following-card-avatar">
                {item.avatar
                  ? <img src={item.avatar} alt="" className="following-card-avatar-img" />
                  : <div className="following-card-avatar-placeholder">{item.name.charAt(0).toUpperCase()}</div>
                }
              </div>
              <div className="following-card-info">
                <div className="following-card-name">{item.name}</div>
                <div className="following-card-handle">
                  <span className="following-card-source-badge">{emoji} {item.source}</span>
                  {item.handle}
                </div>
              </div>
              <button
                className="btn following-card-unfollow"
                onClick={() => handleUnfollow(item)}
                disabled={unfollowing.has(item.id)}
              >
                {unfollowing.has(item.id) ? '...' : 'Unfollow'}
              </button>
            </div>
          );
        })}

        {filteredRss.map(rss => (
          <div key={rss.id} className="following-card">
            <div className="following-card-avatar">
              <div className="following-card-avatar-placeholder following-card-avatar-rss">📡</div>
            </div>
            <div className="following-card-info">
              <div className="following-card-name">{rss.label}</div>
              <div className="following-card-handle">
                <span className="following-card-source-badge">📡 RSS</span>
                {rss.url}
              </div>
            </div>
            <button
              className="btn following-card-unfollow"
              onClick={() => handleUnsubscribe(rss)}
            >
              Unsubscribe
            </button>
          </div>
        ))}

        {totalCount === 0 && (
          <div className="following-empty">
            <p>No follows yet.</p>
            <p style={{ fontSize: 12, color: 'var(--text-muted)', marginTop: 8 }}>
              Connect accounts or subscribe to RSS feeds to see them here.
            </p>
          </div>
        )}
      </div>
    </div>
  );
}
