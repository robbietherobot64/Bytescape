import { useState, useEffect, useRef } from 'react';
import PostCard from './PostCard';
import { INTEREST_CATEGORIES, getTotalInterestCount } from '../utils/interests';
import { currentUserHandle, type FeedPost } from '../utils/api';

interface Props {
  posts: FeedPost[];
  loading: boolean;
  error: string;
  feedMode: 'aggregated' | 'discover' | 'interests' | 'combined' | 'sources' | 'rss';
  viewMode?: 'feed' | 'interests';
  hasLinkedAccounts?: boolean;
  loadingMore?: boolean;
  hasMore?: boolean;
  sentinelRef?: React.RefObject<HTMLDivElement | null>;
  onRetry: () => void;
  onInterestsSelected?: (ids: string[]) => Promise<void>;
  onOpenInterests?: () => void;
  onCloseInterests?: () => void;
  activeFilters?: Set<string>;
  onClearFilters?: () => void;
  sortMode?: string;
  onSortChange?: (sort: string) => void;
  onSourceCategoriesChange?: (categories: string) => void;
}

/** Synchronous read from localStorage cache (for initial render / fallback). */
export function loadCachedInterests(): string[] {
  try {
    const raw = localStorage.getItem('bytescape_interests');
    return raw ? JSON.parse(raw) : [];
  } catch { return []; }
}

/** Authoritative fetch from backend DB. Caches in localStorage. Falls back to cache on error. */
export async function loadSavedInterests(): Promise<string[]> {
  try {
    const token = localStorage.getItem('bytescape_token') || '';
    const res = await fetch('/api/profile/me', {
      headers: token ? { 'Authorization': `Bearer ${token}` } : {},
    });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const profile = await res.json();
    const interests: string[] = profile.interests || [];
    localStorage.setItem('bytescape_interests', JSON.stringify(interests));
    localStorage.setItem('bytescape_interests_configured', 'true');
    return interests;
  } catch {
    return loadCachedInterests();
  }
}

export function hasConfiguredInterests(): boolean {
  return localStorage.getItem('bytescape_interests_configured') === 'true';
}

export async function saveInterests(ids: string[]) {
  localStorage.setItem('bytescape_interests', JSON.stringify(ids));
  localStorage.setItem('bytescape_interests_configured', 'true');
  // Persist to backend — the DB is the authoritative source of truth
  try {
    const token = localStorage.getItem('bytescape_token') || '';
    await fetch('/api/profile/me', {
      method: 'PUT',
      headers: {
        'Content-Type': 'application/json',
        'Authorization': `Bearer ${token}`,
      },
      body: JSON.stringify({ interests: ids }),
    });
  } catch (e) {
    console.warn('Failed to persist interests to backend:', e);
  }
}

export default function FeedColumn({ posts, loading, error, feedMode, viewMode, hasLinkedAccounts, loadingMore, hasMore, sentinelRef, onRetry, onInterestsSelected, onOpenInterests, onCloseInterests, activeFilters, onClearFilters, sortMode, onSortChange, onSourceCategoriesChange }: Props) {
  const [configured] = useState(hasConfiguredInterests);
  const [savedIds, setSavedIds] = useState<string[]>(loadCachedInterests);
  const [expandedCat, setExpandedCat] = useState<string | null>(INTEREST_CATEGORIES[0]?.id || null);
  const [draftIds, setDraftIds] = useState<string[]>(savedIds);
  const [bootstrapping, setBootstrapping] = useState(false);
  const [sourceFilter, setSourceFilter] = useState<string | null>(null);

  // Mobile toolbar state
  const [openDropdown, setOpenDropdown] = useState<'sources' | 'platforms' | null>(null);
  const [selectedSources, setSelectedSources] = useState<Set<string>>(new Set(['following', 'feeds', 'hashtags', 'subscriptions', 'rss']));
  const [selectedPlatforms, setSelectedPlatforms] = useState<Set<string>>(new Set(['bytescape', 'bluesky', 'mastodon', 'lemmy']));
  const toolbarRef = useRef<HTMLDivElement>(null);

  // Close dropdown on click outside
  useEffect(() => {
    if (!openDropdown) return;
    const handler = (e: MouseEvent) => {
      if (toolbarRef.current && !toolbarRef.current.contains(e.target as Node)) {
        setOpenDropdown(null);
      }
    };
    document.addEventListener('mousedown', handler);
    return () => document.removeEventListener('mousedown', handler);
  }, [openDropdown]);

  // Notify parent when Sources dropdown changes so the API call includes them
  useEffect(() => {
    if (!onSourceCategoriesChange) return;
    // All 5 selected = no filtering needed (send empty)
    if (selectedSources.size === 5 || selectedSources.size === 0) {
      onSourceCategoriesChange('');
    } else {
      onSourceCategoriesChange(Array.from(selectedSources).join(','));
    }
  }, [selectedSources, onSourceCategoriesChange]);

  const toggleSet = (setter: React.Dispatch<React.SetStateAction<Set<string>>>, key: string) => {
    setter(prev => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key); else next.add(key);
      return next;
    });
  };

  const PLATFORM_CHIPS = [
    { key: 'bytescape', label: '🏠 Bytescape' },
    { key: 'bluesky', label: '🦋 Bluesky' },
    { key: 'mastodon', label: '🐘 Mastodon' },
    { key: 'lemmy', label: '🐹 Lemmy' },
    { key: 'rss', label: '📡 RSS' },
  ];

  // Extract unique import source types from posts for filter chips
  const importSources = Array.from(new Set(posts.map(p => p.source).filter(s => ['facebook', 'instagram', 'threads', 'google'].includes(s))));

  const filteredPosts = (sourceFilter ? posts.filter(p => {
    if (sourceFilter === 'bytescape') return p.source.startsWith('bytescape');
    if (sourceFilter === 'bluesky') return p.source.startsWith('bluesky');
    if (sourceFilter === 'mastodon') return p.source.startsWith('mastodon');
    if (sourceFilter === 'lemmy') return p.source.startsWith('lemmy');
    if (sourceFilter === 'rss') return p.source === 'rss';
    return p.source === sourceFilter;
  }) : posts).filter(post => {
    // Platform filter from mobile toolbar Platforms dropdown
    // (Sources dropdown is UI-only; posts don't carry source-type metadata)
    const platform =
       (post.source.startsWith('bluesky') ? 'bluesky' :
        post.source.startsWith('mastodon') ? 'mastodon' :
        post.source.startsWith('lemmy') ? 'lemmy' :
        post.source.startsWith('bytescape') ? 'bytescape' :
        post.source === 'rss' ? 'rss' : '');
    // When all 4 platforms checked (default), include everything.
    // Unknown platforms (facebook, instagram, etc.) always pass through.
    const includePlatform = selectedPlatforms.size === 4 || selectedPlatforms.has(platform) || platform === '';
    return includePlatform;
  });

  // Show picker only if:
  // - User explicitly opened it (gear icon), OR
  // - User has no interests AND no linked accounts AND no posts loaded yet
  // Posts always take priority over the picker (prevents flash for returning users)
  const showInterestsPicker = viewMode === 'interests' || (!configured && !hasLinkedAccounts && posts.length === 0);

  if (bootstrapping) {
    return (
      <div className="feed-column">
        <div className="feed-column-header"><h1>FEED</h1><p>Setting up your feed...</p></div>
        <div className="feed-column-scroll">
          <div className="empty-feed">
            <h2>SETTING UP YOUR FEED</h2>
            <p>Subscribing to hashtags and feeds for your selected interests...</p>
          </div>
        </div>
      </div>
    );
  }

  if (loading) {
    return (
      <div className="feed-column">
        <div className="feed-column-header"><h1>FEED</h1><p>Loading...</p></div>
        <div className="feed-column-scroll">
          <div className="empty-feed"><h2>LOADING...</h2><p>Fetching content from your connected sources.</p></div>
        </div>
      </div>
    );
  }

  if (error) {
    return (
      <div className="feed-column">
        <div className="feed-column-header"><h1>FEED</h1><p>Connection error</p></div>
        <div className="feed-column-scroll">
          <div className="empty-feed">
            <h2>CONNECTION ERROR</h2><p>{error}</p>
            <button className="btn" onClick={onRetry} style={{ marginTop: 12 }}>{'>'} RETRY</button>
          </div>
        </div>
      </div>
    );
  }

  // Interest picker (initial onboarding or explicit edit mode)
  if (showInterestsPicker) {
    const editing = configured;
    return (
      <div className="feed-column">
        <div className="feed-column-header">
          <h1>{editing ? 'EDIT INTERESTS' : 'WELCOME'}</h1>
          <p>{editing ? 'Modify your interests to change your feed.' : 'Pick some interests to populate your feed. You can change these anytime.'}</p>
        </div>
        <div className="feed-column-scroll">
          <div className="inline-interest-picker">
            {INTEREST_CATEGORIES.map(cat => (
              <div key={cat.id} className="onboarding-cat">
                <div
                  className={`onboarding-cat-header ${expandedCat === cat.id ? 'expanded' : ''}`}
                  onClick={() => setExpandedCat(expandedCat === cat.id ? null : cat.id)}
                >
                  <span className="onboarding-cat-label">{cat.label}</span>
                  <span className="onboarding-cat-count">
                    {draftIds.filter(id => cat.interests.some(i => i.id === id)).length}/{cat.interests.length}
                  </span>
                  <span className={`onboarding-cat-arrow ${expandedCat === cat.id ? 'expanded' : ''}`}>▶</span>
                </div>
                {expandedCat === cat.id && (
                  <div className="onboarding-cat-interests">
                    {cat.interests.map(interest => {
                      const sel = draftIds.includes(interest.id);
                      return (
                        <span
                          key={`${interest.id}-${sel ? 'on' : 'off'}`}
                          className={`chip ${sel ? 'selected' : ''}`}
                          onClick={() => setDraftIds(prev =>
                            sel ? prev.filter(id => id !== interest.id) : [...prev, interest.id]
                          )}
                        >
                          {interest.emoji} {interest.label}
                        </span>
                      );
                    })}
                  </div>
                )}
              </div>
            ))}
          </div>
          <div className="onboarding-footer">
            <span style={{ color: 'var(--text-muted)', fontSize: 12 }}>
              {draftIds.length} of {getTotalInterestCount()} selected
            </span>
            <button
              className="btn"
              disabled={bootstrapping}
              onClick={async () => {
                if (!onInterestsSelected) return;
                setBootstrapping(true);
                await saveInterests(draftIds);
                setSavedIds(draftIds);
                try {
                  await onInterestsSelected(draftIds);
                  window.dispatchEvent(new Event('bytescape:refreshFeed'));
                  window.dispatchEvent(new Event('bytescape:profileUpdated'));
                  setBootstrapping(false);
                } catch {
                  setBootstrapping(false);
                }
              }}
              style={{ marginLeft: 16 }}
            >
              {draftIds.length > 0 ? `> FOLLOW ${draftIds.length} INTERESTS` : '> SAVE'}
            </button>
            {editing && (
              <button
                className="btn"
                onClick={() => { onCloseInterests?.(); setDraftIds([...savedIds]); }}
                style={{ marginLeft: 8 }}
              >
                CANCEL
              </button>
            )}
          </div>
        </div>
      </div>
    );
  }

  // Has interests but no posts yet
  if (posts.length === 0) {
    const emptyMsg = feedMode === 'rss'
      ? 'No RSS items yet. Add RSS feeds from Accounts.'
      : feedMode === 'combined'
      ? 'Connect more accounts or add interests to populate your feed.'
      : 'Content matching your interests will appear here once we connect to sources.';
    return (
      <div className="feed-column">
        <div className="feed-column-header">
          <div className="feed-header-row">
            <div>
              <h1>FEED</h1>
              <p>Your unified timeline</p>
            </div>
            <button className="feed-gear-btn" onClick={onOpenInterests} title="Edit Interests">⚙</button>
          </div>
        </div>
        <div className="feed-column-scroll">
          <div className="empty-feed">
            <h2>NO CONTENT YET</h2>
            <p>{emptyMsg}</p>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="feed-column">
      <div className="feed-column-header">
        <div className="feed-toolbar" ref={toolbarRef}>
          {/* ── Desktop toolbar (hidden on mobile) ── */}
          <button
            className="feed-filter-btn"
            onClick={() => window.dispatchEvent(new CustomEvent('bytescape:openSidebar'))}
            title="Filter sources"
          >☰</button>
          <select
            className="feed-source-select"
            value={sourceFilter || ''}
            onChange={e => setSourceFilter(e.target.value || null)}
          >
            <option value="">All Sources</option>
            {PLATFORM_CHIPS.map(c => (
              <option key={c.key} value={c.key}>{c.label}</option>
            ))}
            {importSources.map(s => (
              <option key={s} value={s}>{s.charAt(0).toUpperCase() + s.slice(1)}</option>
            ))}
          </select>
          <select
            className="feed-sort-select"
            value={sortMode || 'popular'}
            onChange={e => {
              const newSort = e.target.value;
              localStorage.setItem('bytescape_feed_sort', newSort);
              onSortChange?.(newSort);
            }}
            title="Sort feed"
          >
            <option value="popular">Popular</option>
            <option value="new">New</option>
          </select>
          <div className="feed-sort-toggle">
            <button
              className={`feed-sort-btn${(sortMode || 'popular') === 'popular' ? ' active' : ''}`}
              onClick={() => {
                localStorage.setItem('bytescape_feed_sort', 'popular');
                onSortChange?.('popular');
              }}
            >Popular</button>
            <button
              className={`feed-sort-btn${(sortMode || 'popular') === 'new' ? ' active' : ''}`}
              onClick={() => {
                localStorage.setItem('bytescape_feed_sort', 'new');
                onSortChange?.('new');
              }}
            >New</button>
          </div>
          <button className="feed-gear-btn" onClick={onOpenInterests} title="Edit Interests">⚙</button>

          {/* ── Mobile toolbar (shown only at ≤550px) ── */}
          <div className="feed-mobile-toolbar">
            {/* Sources dropdown */}
            <div className="feed-dropdown-wrapper">
              <button
                className={`feed-dropdown-btn${openDropdown === 'sources' ? ' open' : ''}`}
                onClick={() => setOpenDropdown(openDropdown === 'sources' ? null : 'sources')}
              >
                Sources <span className="feed-dropdown-arrow">▼</span>
              </button>
              {openDropdown === 'sources' && (
                <div className="feed-dropdown-panel">
                  <label key="all" className="feed-dropdown-item feed-dropdown-all">
                    <input
                      type="checkbox"
                      checked={selectedSources.size === 5}
                      onChange={() => {
                        if (selectedSources.size === 5) {
                          setSelectedSources(new Set());
                        } else {
                          setSelectedSources(new Set(['following', 'feeds', 'hashtags', 'subscriptions', 'rss']));
                        }
                      }}
                    />
                    <span>All</span>
                  </label>
                  <div className="feed-dropdown-divider" />
                  {['following', 'feeds', 'hashtags', 'subscriptions', 'rss'].map(key => (
                    <label key={key} className="feed-dropdown-item">
                      <input
                        type="checkbox"
                        checked={selectedSources.has(key)}
                        onChange={() => toggleSet(setSelectedSources, key)}
                      />
                      <span>{key.charAt(0).toUpperCase() + key.slice(1)}</span>
                    </label>
                  ))}
                </div>
              )}
            </div>

            {/* Platforms dropdown */}
            <div className="feed-dropdown-wrapper">
              <button
                className={`feed-dropdown-btn${openDropdown === 'platforms' ? ' open' : ''}`}
                onClick={() => setOpenDropdown(openDropdown === 'platforms' ? null : 'platforms')}
              >
                Platforms{selectedPlatforms.size < 4 ? ` (${selectedPlatforms.size}/4)` : ''} <span className="feed-dropdown-arrow">▼</span>
              </button>
              {openDropdown === 'platforms' && (
                <div className="feed-dropdown-panel">
                  <label key="all" className="feed-dropdown-item feed-dropdown-all">
                    <input
                      type="checkbox"
                      checked={selectedPlatforms.size === 4}
                      onChange={() => {
                        if (selectedPlatforms.size === 4) {
                          setSelectedPlatforms(new Set());
                        } else {
                          setSelectedPlatforms(new Set(['bytescape', 'bluesky', 'mastodon', 'lemmy']));
                        }
                      }}
                    />
                    <span>All</span>
                  </label>
                  <div className="feed-dropdown-divider" />
                  {['bytescape', 'bluesky', 'mastodon', 'lemmy'].map(key => (
                    <label key={key} className="feed-dropdown-item">
                      <input
                        type="checkbox"
                        checked={selectedPlatforms.has(key)}
                        onChange={() => toggleSet(setSelectedPlatforms, key)}
                      />
                      <span>{key.charAt(0).toUpperCase() + key.slice(1)}</span>
                    </label>
                  ))}
                </div>
              )}
            </div>

            {/* Popular / New toggle */}
            <div className="feed-sort-toggle">
              <button
                className={`feed-sort-btn${(sortMode || 'popular') === 'popular' ? ' active' : ''}`}
                onClick={() => {
                  const current = sortMode || 'popular';
                  if (current !== 'popular') {
                    localStorage.setItem('bytescape_feed_sort', 'popular');
                    onSortChange?.('popular');
                  }
                }}
              >Popular</button>
              <button
                className={`feed-sort-btn${(sortMode || 'popular') === 'new' ? ' active' : ''}`}
                onClick={() => {
                  const current = sortMode || 'popular';
                  if (current !== 'new') {
                    localStorage.setItem('bytescape_feed_sort', 'new');
                    onSortChange?.('new');
                  }
                }}
              >New</button>
            </div>
            <button className="feed-gear-btn" onClick={onOpenInterests} title="Edit Interests">⚙</button>
          </div>
        </div>
        {activeFilters && activeFilters.size > 0 && (
          <div className="active-filters-bar">
            {Array.from(activeFilters).map(filter => {
              const [type, ...rest] = filter.split(':');
              const id = rest.join(':');
              const displayLabel = type === 'hashtag' ? `#${id}`
                : type === 'follows' ? `@${id.split('/').pop() || id}`
                : id.length > 20 ? id.slice(0, 20) + '...' : id;
              return (
                <span key={filter} className="active-filter-chip" onClick={() => onClearFilters?.()}>
                  {displayLabel}
                  <span className="filter-chip-x">✕</span>
                </span>
              );
            })}
            <button className="clear-filters-btn" onClick={() => onClearFilters?.()}>Clear all</button>
          </div>
        )}
      </div>
      <div className="feed-column-scroll">
        <div className="post-list">
            {filteredPosts.length === 0 ? (
              <div className="empty-feed">
                <h2>NO CONTENT MATCHING FILTERS</h2>
                <p>Adjust your source or platform filters to see posts.</p>
              </div>
            ) : filteredPosts.map(post => (
              <PostCard key={post.id} post={post} currentUserHandle={currentUserHandle() || undefined} />
            ))}
          {loadingMore && <div className="loading-more">Loading more...</div>}
          <div ref={sentinelRef} style={{ height: 1 }} />
          {hasMore && !loadingMore && filteredPosts.length > 0 && (
            <button
              className="btn load-more-btn"
              style={{ display: 'block', margin: '12px auto' }}
              onClick={() => window.dispatchEvent(new CustomEvent('bytescape:loadMore'))}
            >
              {'>'} LOAD MORE POSTS
            </button>
          )}
          {loadingMore && (
            <div style={{ textAlign: 'center', padding: '8px', color: 'var(--text-muted)', fontSize: 13 }}>
              Loading more posts...
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
