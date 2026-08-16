import { useState, useEffect, useRef, useCallback } from 'react';
import { createPortal } from 'react-dom';
import type { FeedPost } from '../../../utils/api';
import { profileApi } from '../../../utils/api';
import ProfilePosts from '../ProfilePosts';
import ProfileTabs, { type ProfileTabId } from '../ProfileTabs';
import ComposerModal from '../../ComposerModal';
import ImportStep from '../../ImportStep';

interface Props {
  username: string;
  isOwnProfile?: boolean;
}

export default function WidgetPosts({ username, isOwnProfile = false }: Props) {
  // (fix 2.4) Per-tab state — Posts renders the profile feed; Replies and
  // Likes render a same-layout placeholder until those streams ship. The
  // tab row lives at the top of this widget, directly under the profile
  // header in the default layout.
  const [activeTab, setActiveTab] = useState<ProfileTabId>('posts');
  const [posts, setPosts] = useState<FeedPost[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [loading, setLoading] = useState(false);
  const [cursor, setCursor] = useState<string | undefined>();

  // (fix 3.1/3.2/3.4) [+] menu + composer/import modals for own profile.
  const [dropdownOpen, setDropdownOpen] = useState(false);
  const [showComposer, setShowComposer] = useState(false);
  const [showImport, setShowImport] = useState(false);
  const dropdownRef = useRef<HTMLDivElement>(null);

  const loadPosts = useCallback(async (reset = false) => {
    setLoading(true);
    try {
      const data = await profileApi.feed(username, 20, reset ? undefined : cursor);
      if (reset) {
        setPosts(data.items);
      } else {
        // Cursor pagination: guard against a server echoing the same page.
        const seen = new Set(posts.map(p => p.id));
        setPosts(prev => [...prev, ...data.items.filter(p => !seen.has(p.id))]);
      }
      setHasMore(data.has_more);
      setCursor(data.cursor);
    } catch {
      setHasMore(false);
    } finally {
      setLoading(false);
    }
  }, [username, cursor, posts]);

  useEffect(() => {
    // Reset everything when the profile being viewed changes.
    setPosts([]);
    setCursor(undefined);
    setHasMore(false);
    loadPosts(true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [username]);

  // Close the [+] dropdown on outside click or Escape (not during the tour).
  useEffect(() => {
    if (!dropdownOpen) return;
    const isTourActive = localStorage.getItem('onboarding_complete') !== 'true';
    const handleClick = (e: MouseEvent) => {
      if (isTourActive) return;
      if (dropdownRef.current && !dropdownRef.current.contains(e.target as Node)) {
        setDropdownOpen(false);
      }
    };
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !isTourActive) setDropdownOpen(false);
    };
    document.addEventListener('mousedown', handleClick);
    document.addEventListener('keydown', handleKey);
    return () => {
      document.removeEventListener('mousedown', handleClick);
      document.removeEventListener('keydown', handleKey);
    };
  }, [dropdownOpen]);

  // Tour-driven dropdown open (onboarding 'import' step targets this button).
  useEffect(() => {
    const handler = (e: Event) => {
      const detail = (e as CustomEvent).detail;
      if (detail?.action === 'openDropdown') setDropdownOpen(true);
      if (detail?.action === 'openImport') { setDropdownOpen(false); setShowImport(true); }
    };
    window.addEventListener('bytescape:tourAction', handler);
    return () => window.removeEventListener('bytescape:tourAction', handler);
  }, []);

  // Tour advance closes any open modal.
  useEffect(() => {
    const handler = () => {
      setDropdownOpen(false);
      setShowImport(false);
      setShowComposer(false);
    };
    window.addEventListener('bytescape:closeAllModals', handler);
    return () => window.removeEventListener('bytescape:closeAllModals', handler);
  }, []);

  // (fix 3.4) After publishing, re-read the feed so the new post appears
  // immediately and tell the profile screen to bump the posts stat.
  const handlePosted = () => {
    setCursor(undefined);
    loadPosts(true);
    setActiveTab('posts');
    window.dispatchEvent(new CustomEvent('bytescape:postCreated', { detail: { username } }));
    window.dispatchEvent(new Event('bytescape:refreshFeed'));
  };

  return (
    <div style={{ position: 'relative', display: 'flex', flexDirection: 'column', height: '100%' }}>
      {/* [+] button — own profile only (fix 3.1) */}
      {isOwnProfile && (
        <div ref={dropdownRef} style={{ position: 'absolute', top: 8, right: 8, zIndex: 20 }}>
          <button
            data-tour="import-button"
            onClick={() => setDropdownOpen(prev => !prev)}
            style={{
              width: 32,
              height: 32,
              borderRadius: 4,
              background: dropdownOpen ? 'var(--accent)' : 'var(--surface-secondary, var(--surface))',
              border: '1px solid var(--border-color)',
              color: dropdownOpen ? '#000' : 'var(--accent)',
              fontSize: 18,
              cursor: 'pointer',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              fontFamily: 'var(--font-retro)',
              fontWeight: 700,
            }}
          >
            +
          </button>

          {dropdownOpen && (
            <div
              style={{
                position: 'absolute',
                top: 36,
                right: 0,
                background: 'var(--bg-secondary, #1a1a2e)',
                border: '1px solid var(--border-color)',
                borderRadius: 6,
                minWidth: 160,
                zIndex: 50,
                boxShadow: '0 4px 16px rgba(0,0,0,0.4)',
                overflow: 'hidden',
              }}
            >
              <button
                data-tour="post-option"
                onClick={() => { setDropdownOpen(false); setShowComposer(true); }}
                style={{
                  display: 'block', width: '100%', padding: '10px 14px',
                  background: 'none', border: 'none', color: 'var(--text-secondary)',
                  textAlign: 'left', cursor: 'pointer', fontFamily: 'var(--font-mono)', fontSize: 13,
                }}
              >
                ✏️ Post
              </button>
              <button
                data-tour="import-option"
                onClick={() => { setDropdownOpen(false); setShowImport(true); }}
                style={{
                  display: 'block', width: '100%', padding: '10px 14px',
                  background: 'none', borderTop: '1px solid var(--border-color)', borderLeft: 'none',
                  borderRight: 'none', borderBottom: 'none',
                  color: 'var(--text-secondary)',
                  textAlign: 'left', cursor: 'pointer', fontFamily: 'var(--font-mono)', fontSize: 13,
                }}
              >
                📦 Import
              </button>
            </div>
          )}
        </div>
      )}

      {/* (fix 2.4) Tab row sits at the top of the feed widget, under the header */}
      <ProfileTabs activeTab={activeTab} onChange={setActiveTab} />

      <div style={{ flex: 1, minHeight: 0 }}>
        {activeTab === 'posts' ? (
          <ProfilePosts
            posts={posts}
            hasMore={hasMore}
            loading={loading}
            onLoadMore={() => loadPosts(false)}
          />
        ) : (
          <div className="profile-posts">
            <div className="profile-posts-empty">
              <div className="profile-posts-empty-icon">{activeTab === 'replies' ? '↩️' : '❤️'}</div>
              <div className="profile-posts-empty-title">
                {activeTab === 'replies' ? 'No replies yet' : 'No likes yet'}
              </div>
              <div className="profile-posts-empty-desc">
                {activeTab === 'replies'
                  ? `Posts ${username} has replied to will appear here.`
                  : `Posts ${username} has liked will appear here.`}
              </div>
            </div>
          </div>
        )}
      </div>

      {/* Modals — portaled to body so position:fixed works despite grid transforms */}
      {showComposer && createPortal(
        <ComposerModal
          onClose={() => setShowComposer(false)}
          onPost={() => { setShowComposer(false); handlePosted(); }}
        />,
        document.body
      )}
      {showImport && createPortal(
        <ImportStep
          onComplete={() => { setShowImport(false); handlePosted(); }}
          onSkip={() => setShowImport(false)}
        />,
        document.body
      )}
    </div>
  );
}
