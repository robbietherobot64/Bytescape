import { useState, useEffect, useRef, useCallback } from 'react';
import { createPortal } from 'react-dom';
import type { FeedPost } from '../../../utils/api';
import { profileApi } from '../../../utils/api';
import ProfilePosts from '../ProfilePosts';
import ComposerModal from '../../ComposerModal';
import ImportStep from '../../ImportStep';

interface Props {
  username: string;
  isOwnProfile: boolean;
  editing?: boolean;
}

export default function WidgetPosts({ username, isOwnProfile, editing }: Props) {
  const [posts, setPosts] = useState<FeedPost[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [loading, setLoading] = useState(false);
  const [offset, setOffset] = useState(0);
  const [dropdownOpen, setDropdownOpen] = useState(false);
  const [showComposer, setShowComposer] = useState(false);
  const [showImport, setShowImport] = useState(false);
  const dropdownRef = useRef<HTMLDivElement>(null);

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
  }, [username]);

  // Close dropdown on outside click (skip during onboarding tour)
  useEffect(() => {
    if (!dropdownOpen) return;
    const isTourActive = localStorage.getItem('onboarding_complete') !== 'true';
    const handleClick = (e: MouseEvent) => {
      if (isTourActive) return; // don't dismiss during tour
      if (dropdownRef.current && !dropdownRef.current.contains(e.target as Node)) {
        setDropdownOpen(false);
      }
    };
    document.addEventListener('mousedown', handleClick);
    return () => document.removeEventListener('mousedown', handleClick);
  }, [dropdownOpen]);

  // Close on escape
  useEffect(() => {
    if (!dropdownOpen) return;
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setDropdownOpen(false);
    };
    document.addEventListener('keydown', handleKey);
    return () => document.removeEventListener('keydown', handleKey);
  }, [dropdownOpen]);

  // Listen for tour-driven dropdown open
  useEffect(() => {
    const handler = (e: Event) => {
      const detail = (e as CustomEvent).detail;
      if (detail?.action === 'openDropdown') setDropdownOpen(true);
      if (detail?.action === 'openImport') { setDropdownOpen(false); setShowImport(true); }
    };
    window.addEventListener('bytescape:tourAction', handler);
    return () => window.removeEventListener('bytescape:tourAction', handler);
  }, []);

  // Listen for closeAllModals event (from tour advance)
  useEffect(() => {
    const handler = () => {
      setDropdownOpen(false);
      setShowImport(false);
      setShowComposer(false);
    };
    window.addEventListener('bytescape:closeAllModals', handler);
    return () => window.removeEventListener('bytescape:closeAllModals', handler);
  }, []);

  const handlePosted = () => {
    setShowComposer(false);
    loadPosts(true);
  };

  // Hide the [+] button in edit mode to avoid overlapping .widget-controls
  const showPlusButton = isOwnProfile && !editing;

  return (
    <div style={{ position: 'relative' }}>
      {/* [+] button — own profile view mode only, positioned top-left to avoid gear overlap */}
      {showPlusButton && (
        <div ref={dropdownRef} style={{ position: 'absolute', top: 0, left: 0, zIndex: 20 }}>
          <button
            data-tour="import-button"
            aria-label="Add post or import archive"
            aria-haspopup="menu"
            aria-expanded={dropdownOpen}
            title="Add post or import archive"
            onClick={() => setDropdownOpen(prev => !prev)}
            style={{
              width: 28,
              height: 28,
              borderRadius: 4,
              background: dropdownOpen ? 'var(--accent)' : 'var(--surface-secondary)',
              border: '1px solid var(--border-color)',
              color: dropdownOpen ? '#000' : 'var(--accent)',
              fontSize: 16,
              cursor: 'pointer',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              fontFamily: 'var(--font-retro)',
              fontWeight: 700,
              transition: 'all 0.15s',
            }}
          >
            +
          </button>

          {/* Dropdown */}
          {dropdownOpen && (
            <div
              role="menu"
              style={{
                position: 'absolute',
                top: 34,
                left: 0,
                background: 'var(--bg-secondary, #1a1a2e)',
                border: '1px solid var(--border-color)',
                borderRadius: 6,
                minWidth: 150,
                zIndex: 50,
                boxShadow: '0 4px 16px rgba(0,0,0,0.4)',
                overflow: 'hidden',
              }}
            >
              <button
                role="menuitem"
                onClick={() => { setDropdownOpen(false); setShowComposer(true); }}
                style={{
                  display: 'block',
                  width: '100%',
                  padding: '10px 14px',
                  background: 'none',
                  border: 'none',
                  color: 'var(--text-secondary)',
                  textAlign: 'left',
                  cursor: 'pointer',
                  fontFamily: 'var(--font-mono)',
                  fontSize: 13,
                }}
                onMouseEnter={e => (e.currentTarget.style.background = 'rgba(255,255,255,0.05)')}
                onMouseLeave={e => (e.currentTarget.style.background = 'none')}
              >
                ✏️ Post
              </button>
              <button
                role="menuitem"
                onClick={() => { setDropdownOpen(false); setShowImport(true); }}
                style={{
                  display: 'block',
                  width: '100%',
                  padding: '10px 14px',
                  background: 'none',
                  border: 'none',
                  borderTop: '1px solid var(--border-color)',
                  color: 'var(--text-secondary)',
                  textAlign: 'left',
                  cursor: 'pointer',
                  fontFamily: 'var(--font-mono)',
                  fontSize: 13,
                }}
                onMouseEnter={e => (e.currentTarget.style.background = 'rgba(255,255,255,0.05)')}
                onMouseLeave={e => (e.currentTarget.style.background = 'none')}
              >
                📦 Import archive
              </button>
            </div>
          )}
        </div>
      )}

      <ProfilePosts
        posts={posts}
        hasMore={hasMore}
        loading={loading}
        onLoadMore={() => loadPosts(false)}
      />

      {/* Composer modal */}
      {showComposer && createPortal(
        <ComposerModal
          onClose={() => setShowComposer(false)}
          onPost={handlePosted}
        />,
        document.body
      )}

      {/* Import modal */}
      {showImport && createPortal(
        <ImportStep
          onComplete={() => { setShowImport(false); loadPosts(true); }}
          onSkip={() => setShowImport(false)}
        />,
        document.body
      )}
    </div>
  );
}
