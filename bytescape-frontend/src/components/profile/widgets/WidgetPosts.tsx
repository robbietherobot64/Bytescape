import { useState, useEffect, useCallback, lazy, Suspense } from 'react';
import type { FeedPost, NewPostData } from '../../../utils/api';
import { profileApi, currentUserHandle } from '../../../utils/api';
import ProfilePosts from '../ProfilePosts';

const ComposerModal = lazy(() => import('../../ComposerModal'));

/** Profile tab type for the Posts/Replies/Likes row (checklist 2.4). */
type ProfileTab = 'posts' | 'replies' | 'likes';

interface Props {
  username: string;
}

/**
 * WidgetPosts — profile feed widget with tab row (Posts/Replies/Likes),
 * [+] button for creating posts, and feed refresh after posting.
 * Fixes: checklist 2.4 (tabs), 3.1/3.2/3.4 ([+] button + posting).
 */
export default function WidgetPosts({ username }: Props) {
  const [posts, setPosts] = useState<FeedPost[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [loading, setLoading] = useState(false);
  const [offset, setOffset] = useState(0);
  const [activeTab, setActiveTab] = useState<ProfileTab>('posts');
  const [showComposer, setShowComposer] = useState(false);
  const [showMenu, setShowMenu] = useState(false);
  const isOwn = currentUserHandle() === username;

  const loadPosts = useCallback(async (reset = false) => {
    const off = reset ? 0 : offset;
    setLoading(true);
    try {
      const data = await profileApi.feed(username, 20, off);
      if (reset) {
        setPosts(data.items);
        setOffset(data.items.length);
      } else {
        setPosts(prev => [...prev, ...data.items]);
        setOffset(prev => prev + data.items.length);
      }
      setHasMore(data.has_more);
    } catch {
      setHasMore(false);
    } finally {
      setLoading(false);
    }
  }, [username, offset]);

  useEffect(() => {
    loadPosts(true);
    setActiveTab('posts');
  }, [username]);

  // Refresh feed when global refresh event fires (e.g. after posting)
  useEffect(() => {
    const handler = () => loadPosts(true);
    window.addEventListener('bytescape:refreshFeed', handler);
    return () => window.removeEventListener('bytescape:refreshFeed', handler);
  }, [loadPosts]);

  /** Handle post creation from ComposerModal — refreshes the feed. */
  const handlePostCreated = useCallback((_post: NewPostData) => {
    setShowComposer(false);
    loadPosts(true);
    // Update post count by re-fetching profile
    window.dispatchEvent(new Event('bytescape:profileUpdated'));
  }, [loadPosts]);

  /** Close the [+] dropdown on outside click. */
  useEffect(() => {
    if (!showMenu) return;
    const handler = (e: MouseEvent) => {
      const target = e.target as HTMLElement;
      if (!target.closest('[data-plus-menu]')) setShowMenu(false);
    };
    document.addEventListener('mousedown', handler);
    return () => document.removeEventListener('mousedown', handler);
  }, [showMenu]);

  /** Render content for Replies and Likes tabs (stubbed — empty state). */
  const renderTabContent = () => {
    if (activeTab === 'replies') {
      return (
        <div className="profile-posts-empty">
          <div className="profile-posts-empty-icon">↩️</div>
          <div className="profile-posts-empty-title">No replies yet</div>
          <div className="profile-posts-empty-desc">
            Replies to your posts will appear here.
          </div>
        </div>
      );
    }
    if (activeTab === 'likes') {
      return (
        <div className="profile-posts-empty">
          <div className="profile-posts-empty-icon">❤️</div>
          <div className="profile-posts-empty-title">No likes yet</div>
          <div className="profile-posts-empty-desc">
            Posts you like will appear here.
          </div>
        </div>
      );
    }
    return (
      <ProfilePosts
        posts={posts}
        hasMore={hasMore}
        loading={loading}
        onLoadMore={() => loadPosts(false)}
      />
    );
  };

  return (
    <div className="widget-posts-wrapper">
      {/* Profile tabs row (checklist 2.4) */}
      <div className="profile-tabs">
        {(['posts', 'replies', 'likes'] as const).map(tab => (
          <button
            key={tab}
            className={`profile-tab ${activeTab === tab ? 'active' : ''}`}
            onClick={() => setActiveTab(tab)}
          >
            {tab === 'posts' ? 'Posts' : tab === 'replies' ? 'Replies' : 'Likes'}
          </button>
        ))}
        {/* [+] button with Post/Import options (checklist 3.1/3.2) */}
        {isOwn && (
          <div style={{ marginLeft: 'auto', position: 'relative' }} data-plus-menu>
            <button
              className="profile-tab"
              onClick={() => setShowMenu(prev => !prev)}
              title="Create new"
              style={{ fontWeight: 700, fontSize: 18, lineHeight: 1 }}
            >
              +
            </button>
            {showMenu && (
              <div
                style={{
                  position: 'absolute',
                  top: '100%',
                  right: 0,
                  zIndex: 50,
                  background: 'var(--bg-secondary, #1a1a2e)',
                  border: '1px solid var(--border-color)',
                  borderRadius: 6,
                  minWidth: 140,
                  boxShadow: '0 4px 12px rgba(0,0,0,0.3)',
                }}
              >
                <button
                  style={{
                    display: 'block',
                    width: '100%',
                    padding: '10px 14px',
                    background: 'none',
                    border: 'none',
                    borderBottom: '1px solid var(--border-color)',
                    color: 'var(--text-primary)',
                    textAlign: 'left',
                    cursor: 'pointer',
                    fontFamily: 'var(--font-retro)',
                    fontSize: 14,
                  }}
                  onClick={() => { setShowMenu(false); setShowComposer(true); }}
                >
                  📝 Post
                </button>
                <button
                  style={{
                    display: 'block',
                    width: '100%',
                    padding: '10px 14px',
                    background: 'none',
                    border: 'none',
                    color: 'var(--text-primary)',
                    textAlign: 'left',
                    cursor: 'pointer',
                    fontFamily: 'var(--font-retro)',
                    fontSize: 14,
                  }}
                  onClick={() => {
                    setShowMenu(false);
                    window.dispatchEvent(new Event('bytescape:openImport'));
                  }}
                >
                  📦 Import
                </button>
              </div>
            )}
          </div>
        )}
      </div>

      {/* Tab content */}
      {renderTabContent()}

      {/* Composer modal for creating posts (checklist 3.1/3.2/3.4) */}
      {showComposer && (
        <Suspense fallback={null}>
          <ComposerModal
            onClose={() => setShowComposer(false)}
            onPost={handlePostCreated}
          />
        </Suspense>
      )}
    </div>
  );
}
