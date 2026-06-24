import { useState, useEffect, useCallback } from 'react';
import type { FeedPost, ProfileData } from '../../../utils/api';
import { profileApi } from '../../../utils/api';
import ProfilePosts from '../ProfilePosts';

interface Props {
  profile: ProfileData;
  isOwnProfile: boolean;
  isFollowing: boolean;
}

export default function WidgetNavigation({ profile, isOwnProfile }: Props) {
  const [postFilter, setPostFilter] = useState<{ source?: string; dateFrom?: string; dateTo?: string }>({});
  const [feedPosts, setFeedPosts] = useState<FeedPost[]>([]);
  const [feedHasMore, setFeedHasMore] = useState(false);
  const [feedLoading, setFeedLoading] = useState(false);
  const [feedOffset, setFeedOffset] = useState(0);
  const [feedError, setFeedError] = useState<string | null>(null);

  const loadPosts = useCallback(async (reset = false) => {
    const off = reset ? 0 : feedOffset;
    setFeedLoading(true);
    setFeedError(null);
    try {
      const data = await profileApi.feed(profile.username, 20, off, postFilter);
      if (reset) {
        setFeedPosts(data.items);
        setFeedOffset(data.items.length);
      } else {
        setFeedPosts(prev => [...prev, ...data.items]);
        setFeedOffset(prev => prev + data.items.length);
      }
      setFeedHasMore(data.has_more);
    } catch (err: any) {
      setFeedHasMore(false);
      setFeedError(err?.message || 'Failed to load posts');
    } finally {
      setFeedLoading(false);
    }
  }, [profile.username, feedOffset, postFilter.source, postFilter.dateFrom, postFilter.dateTo]);

  useEffect(() => {
    loadPosts(true);
  }, [profile.username]);

  // Reload when filters change
  useEffect(() => {
    loadPosts(true);
  }, [postFilter.source, postFilter.dateFrom, postFilter.dateTo]);

  return (
    <div className="widget-navigation" style={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
      {/* Filter bar */}
      <div className="profile-posts-filter" style={{ display: 'flex', gap: 8, padding: '8px 12px', borderBottom: '1px solid var(--border-color)', flexWrap: 'wrap', flexShrink: 0 }}>
        <select
          value={postFilter.source || ''}
          onChange={e => setPostFilter(prev => ({ ...prev, source: e.target.value || undefined }))}
          style={{ background: 'var(--bg-tertiary)', color: 'var(--text-primary)', border: '1px solid var(--border-color)', padding: '4px 8px', borderRadius: 4, fontFamily: 'var(--font-retro)', fontSize: 13 }}
        >
          <option value="">All Sources</option>
          <option value="bytescape">Bytescape</option>
          <option value="bluesky">Bluesky</option>
          <option value="mastodon">Mastodon</option>
          <option value="facebook">Facebook</option>
          <option value="instagram">Instagram</option>
          <option value="threads">Threads</option>
          <option value="rss">RSS</option>
        </select>
        <input
          type="date"
          value={postFilter.dateFrom || ''}
          onChange={e => setPostFilter(prev => ({ ...prev, dateFrom: e.target.value || undefined }))}
          placeholder="From"
          style={{ background: 'var(--bg-tertiary)', color: 'var(--text-primary)', border: '1px solid var(--border-color)', padding: '4px 8px', borderRadius: 4, fontFamily: 'var(--font-retro)', fontSize: 13 }}
        />
        <input
          type="date"
          value={postFilter.dateTo || ''}
          onChange={e => setPostFilter(prev => ({ ...prev, dateTo: e.target.value || undefined }))}
          placeholder="To"
          style={{ background: 'var(--bg-tertiary)', color: 'var(--text-primary)', border: '1px solid var(--border-color)', padding: '4px 8px', borderRadius: 4, fontFamily: 'var(--font-retro)', fontSize: 13 }}
        />
        {(postFilter.source || postFilter.dateFrom || postFilter.dateTo) && (
          <button className="btn" style={{ fontSize: 12, padding: '4px 12px' }} onClick={() => setPostFilter({})}>
            Clear
          </button>
        )}
      </div>

      {/* Content */}
      <div style={{ flex: 1, overflow: 'auto', padding: '12px' }}>
        {feedError && (
          <div style={{ padding: '12px', color: 'var(--danger)', fontSize: '13px', borderBottom: '1px solid var(--border-color)' }}>
            {feedError} <button className="btn" style={{ marginLeft: '8px', fontSize: '12px' }} onClick={() => { setFeedError(null); loadPosts(true); }}>Retry</button>
          </div>
        )}
        <ProfilePosts
          posts={feedPosts}
          hasMore={feedHasMore}
          loading={feedLoading}
          onLoadMore={() => loadPosts(false)}
        />
      </div>
    </div>
  );
}