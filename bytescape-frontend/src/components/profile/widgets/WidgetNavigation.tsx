import { useState, useEffect, useCallback } from 'react';
import type { FeedPost, WallPost, ProfileData } from '../../../utils/api';
import { profileApi } from '../../../utils/api';
import ProfileWall from '../ProfileWall';
import ProfilePosts from '../ProfilePosts';

interface Props {
  profile: ProfileData;
  isOwnProfile: boolean;
  isFollowing: boolean;
}

type NavTab = 'wall' | 'posts';

export default function WidgetNavigation({ profile, isOwnProfile, isFollowing }: Props) {
  const [activeTab, setActiveTab] = useState<NavTab>('wall');

  // Wall state
  const [wallPosts, setWallPosts] = useState<WallPost[]>([]);
  const [wallHasMore, setWallHasMore] = useState(false);
  const [wallLoading, setWallLoading] = useState(false);
  const [wallOffset, setWallOffset] = useState(0);

  // Posts state
  const [feedPosts, setFeedPosts] = useState<FeedPost[]>([]);
  const [feedHasMore, setFeedHasMore] = useState(false);
  const [feedLoading, setFeedLoading] = useState(false);
  const [feedOffset, setFeedOffset] = useState(0);

  const loadWall = useCallback(async (reset = false) => {
    const off = reset ? 0 : wallOffset;
    setWallLoading(true);
    try {
      const data = await profileApi.wall(profile.username, 50, off);
      if (reset) {
        setWallPosts(data.items);
        setWallOffset(data.items.length);
      } else {
        setWallPosts(prev => [...prev, ...data.items]);
        setWallOffset(prev => prev + data.items.length);
      }
      setWallHasMore(data.has_more);
    } catch {
      setWallHasMore(false);
    } finally {
      setWallLoading(false);
    }
  }, [profile.username, wallOffset]);

  const loadPosts = useCallback(async (reset = false) => {
    const off = reset ? 0 : feedOffset;
    setFeedLoading(true);
    try {
      const data = await profileApi.feed(profile.username, 20, off);
      if (reset) {
        setFeedPosts(data.items);
        setFeedOffset(data.items.length);
      } else {
        setFeedPosts(prev => [...prev, ...data.items]);
        setFeedOffset(prev => prev + data.items.length);
      }
      setFeedHasMore(data.has_more);
    } catch {
      setFeedHasMore(false);
    } finally {
      setFeedLoading(false);
    }
  }, [profile.username, feedOffset]);

  useEffect(() => {
    loadWall(true);
    loadPosts(true);
  }, [profile.username]);

  const handleWallPost = async (content: string) => {
    const post = await profileApi.postWall(profile.username, content);
    setWallPosts(prev => [post, ...prev]);
  };

  return (
    <div className="widget-navigation" style={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
      {/* Tabs */}
      <div className="profile-tabs" style={{ display: 'flex', borderBottom: '1px solid var(--border-color)', background: 'var(--bg-secondary)', flexShrink: 0 }}>
        <button
          className={`profile-tab ${activeTab === 'wall' ? 'active' : ''}`}
          onClick={() => setActiveTab('wall')}
          style={{ padding: '10px 24px', border: 'none', background: 'transparent', color: activeTab === 'wall' ? 'var(--text-primary)' : 'var(--text-muted)', fontFamily: 'var(--font-retro)', fontSize: '14px', cursor: 'pointer', borderBottom: activeTab === 'wall' ? '2px solid var(--accent)' : '2px solid transparent', marginBottom: '-1px', transition: 'var(--transition)' }}
        >
          Wall
        </button>
        <button
          className={`profile-tab ${activeTab === 'posts' ? 'active' : ''}`}
          onClick={() => setActiveTab('posts')}
          style={{ padding: '10px 24px', border: 'none', background: 'transparent', color: activeTab === 'posts' ? 'var(--text-primary)' : 'var(--text-muted)', fontFamily: 'var(--font-retro)', fontSize: '14px', cursor: 'pointer', borderBottom: activeTab === 'posts' ? '2px solid var(--accent)' : '2px solid transparent', marginBottom: '-1px', transition: 'var(--transition)' }}
        >
          Posts
        </button>
      </div>

      {/* Content area */}
      <div style={{ flex: 1, overflow: 'auto', padding: '12px' }}>
        {activeTab === 'wall' && (
          <ProfileWall
            posts={wallPosts}
            hasMore={wallHasMore}
            loading={wallLoading}
            onLoadMore={() => loadWall(false)}
            onPost={handleWallPost}
            canPost={isOwnProfile || isFollowing}
          />
        )}
        {activeTab === 'posts' && (
          <ProfilePosts
            posts={feedPosts}
            hasMore={feedHasMore}
            loading={feedLoading}
            onLoadMore={() => loadPosts(false)}
          />
        )}
      </div>
    </div>
  );
}
