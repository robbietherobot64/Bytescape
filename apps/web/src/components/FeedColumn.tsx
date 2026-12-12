import { useState } from 'react';
import PostCard from './PostCard';
import TerminalLoader from './TerminalLoader';
import FeedSkeleton from './FeedSkeleton';
import { INTEREST_CATEGORIES, getTotalInterestCount, MAX_INTERESTS, addCustomInterest, toggleInterest } from '../utils/interests';
import InterestSuggestions from './InterestSuggestions';
import AddCustomInterest from './AddCustomInterest';
import { currentUserHandle, subscriptionApi, type FeedPost } from '../utils/api';
import { DEFAULT_WINDOW, WINDOW_OPTIONS, type WindowPref } from '../utils/feedWindow';

interface Props {
  posts: FeedPost[];
  loading: boolean;
  error: string;
  feedMode: 'aggregated' | 'discover' | 'interests' | 'combined' | 'sources' | 'rss';
  viewMode?: 'feed' | 'interests';
  /**
   * Server-authoritative interest ids of the in-flight feed request, set by
   * FeedLayout after each loadSavedInterests() (owner issue #92 round 3).
   * undefined until the first profile/me answer — the loader then falls back
   * to `savedIds` (localStorage cache) for those pre-resolve frames. Once set
   * (even an empty selection) it replaces the cache so the loading copy NEVER
   * names deselected/stale interests.
   */
  interestSources?: string[];
  loadingMore?: boolean;
  hasMore?: boolean;
  sentinelRef?: React.RefObject<HTMLDivElement | null>;
  /** The real scroller (`.feed-column-scroll`) — the window never scrolls. */
  scrollRef?: React.RefObject<HTMLDivElement | null>;
  onRetry: () => void;
  onInterestsSelected?: (ids: string[]) => Promise<void>;
  onCloseInterests?: () => void;
  activeFilters?: Set<string>;
  onClearFilters?: () => void;
  sortMode?: string;
  onSortChange?: (sort: string) => void;
  typeFilter?: string[];
  /** Content-type single-select change (mobile toolbar mirrors the desktop one). */
  onTypeChange?: (type: string) => void;
  /** Selected platform bucket ('all' | bytescape | bluesky | mastodon | lemmy | pixelfed). */
  platform?: string;
  /** Bucket key → scope-wide count, delivered with the feed response. */
  platformCounts?: Record<string, number>;
  onPlatformChange?: (platform: string) => void;
  /** Time-period filter (presets + custom range), persisted by FeedLayout. */
  windowPref?: WindowPref;
  onWindowChange?: (pref: WindowPref) => void;
}

/** Synchronous read from localStorage cache (for initial render / fallback). */
export function loadCachedInterests(): string[] {
  try {
    const raw = localStorage.getItem('bytescape_interests');
    return raw ? JSON.parse(raw) : [];
  } catch { return []; }
}

// ── /api/profile/me single-flight ──────────────────────────────────────────
// isOnboarded() and loadSavedInterests() are two questions about ONE endpoint
// and the startup chain asks both before the seed fetch can start. Without
// sharing, every answer cost its own serial round trip before first paint.
// Single-flight + a short TTL: concurrent/recent callers share one fetch;
// cacheInterests() (the universal post-write mirror) keeps the shared cache
// coherent with interest writes so no reader resolves with pre-write data.
const PROFILE_ME_TTL_MS = 10_000;
interface ProfileMe { interests: string[]; onboarded: boolean }
let profileMeCache: ProfileMe | null = null;
let profileMeCachedAt = 0;
let profileMeInflight: Promise<ProfileMe | null> | null = null;

function fetchProfileMe(): Promise<ProfileMe | null> {
  if (profileMeCache && Date.now() - profileMeCachedAt < PROFILE_ME_TTL_MS) {
    return Promise.resolve(profileMeCache);
  }
  if (profileMeInflight) return profileMeInflight;
  const p = (async (): Promise<ProfileMe | null> => {
    try {
      const token = localStorage.getItem('bytescape_token') || '';
      const res = await fetch('/api/profile/me', {
        headers: token ? { 'Authorization': `Bearer ${token}` } : {},
      });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const profile = await res.json();
      const me: ProfileMe = {
        interests: profile.interests || [],
        onboarded: profile.onboarded === true,
      };
      profileMeCache = me;
      profileMeCachedAt = Date.now();
      return me;
    } catch {
      return null;
    } finally {
      profileMeInflight = null;
    }
  })();
  profileMeInflight = p;
  return p;
}

/** Mirror the authoritative interest selection into the localStorage cache. */
export function cacheInterests(ids: string[]) {
  localStorage.setItem('bytescape_interests', JSON.stringify(ids));
  localStorage.setItem('bytescape_interests_configured', 'true');
  if (profileMeCache) {
    profileMeCache = { ...profileMeCache, interests: ids };
    profileMeCachedAt = Date.now();
  }
}

/** Authoritative fetch from backend DB. Caches in localStorage. Falls back to cache on error. */
export async function loadSavedInterests(): Promise<string[]> {
  const me = await fetchProfileMe();
  if (!me) return loadCachedInterests();
  cacheInterests(me.interests);
  return me.interests;
}

/**
 * Whether this account has completed onboarding. Authoritative = the server
 * `users.onboarded` flag (survives new browsers, and is correctly reset for a
 * re-created account). Falls back to the localStorage flag only when the server
 * can't be reached. We deliberately do NOT auto-migrate a stale localStorage
 * interest cache into the account here — that seeded a freshly-created account
 * with a deleted account's interests and skipped onboarding.
 */
export async function isOnboarded(): Promise<boolean> {
  const me = await fetchProfileMe();
  if (!me) return localStorage.getItem('bytescape_interests_configured') === 'true';
  return me.onboarded;
}

export function hasConfiguredInterests(): boolean {
  return localStorage.getItem('bytescape_interests_configured') === 'true';
}

/**
 * Single batch write for an interest selection. bootstrap() is the ONE write:
 * the server sets the interests and reconciles the source groupings (removed
 * interests lose their feeds + hashtags). A separate profile PUT would run
 * first and hide the deselection delta — the server does both atomically.
 */
export async function saveInterests(ids: string[]) {
  cacheInterests(ids);
  try {
    await subscriptionApi.bootstrap(ids);
  } catch (e) {
    console.warn('Failed to persist interests to backend:', e);
  }
}

const PLATFORM_LABELS: Record<string, string> = {
  all: 'All',
  bytescape: 'Bytescape',
  bluesky: 'Bluesky',
  mastodon: 'Mastodon & friends',
  lemmy: 'Lemmy/PieFed',
  pixelfed: 'Pixelfed',
};

export default function FeedColumn({ posts, loading, error, feedMode, viewMode, interestSources, loadingMore, hasMore, sentinelRef, scrollRef, onRetry, onInterestsSelected, onCloseInterests, activeFilters, onClearFilters, sortMode, onSortChange, typeFilter, onTypeChange, platform, windowPref, onWindowChange }: Props) {
  const [configured] = useState(hasConfiguredInterests);
  const [savedIds, setSavedIds] = useState<string[]>(loadCachedInterests);
  // Server truth for the loading copy once FeedLayout has answered (see the
  // interestSources prop); localStorage cache only for the pre-answer frames.
  const loaderSources = interestSources ?? savedIds;
  const [expandedCat, setExpandedCat] = useState<string | null>(INTEREST_CATEGORIES[0]?.id || null);
  const [draftIds, setDraftIds] = useState<string[]>(savedIds);
  const [bootstrapping, setBootstrapping] = useState(false);

  // The platform selection itself is server-driven (FeedLayout owns it and
  // sends `platform=` on the feed query); the mobile toolbar no longer renders
  // a platform picker (owner #13 — media type filter instead). This component
  // only reads `platform` for the empty-feed copy.
  const selectedPlatform = platform || 'all';

  // The picker opens only from explicit user actions (gear / nav) — never
  // automatically on load, regardless of cached interests or linked accounts.
  const showInterestsPicker = viewMode === 'interests';

  // Loading states (initial load, filter refetch, post-interests bootstrap)
  // no longer early-return into a bare interstitial: they fall through to the
  // normal render so the feed chrome (mobile toolbar, filter bar) paints
  // immediately and the scroll area fills with the terminal log + skeleton
  // cards instead of nothing (owner QA 2026-11-17 — no stall/null states).
  // Precedence below preserves the old ordering: bootstrapping > loading >
  // error > picker; the scroll content switch mirrors it.
  if (error && !bootstrapping) {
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
  if (showInterestsPicker && !bootstrapping) {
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
                <button
                  type="button"
                  className={`onboarding-cat-header ${expandedCat === cat.id ? 'expanded' : ''}`}
                  aria-expanded={expandedCat === cat.id}
                  aria-controls={`interest-cat-${cat.id}`}
                  onClick={() => setExpandedCat(expandedCat === cat.id ? null : cat.id)}
                >
                  <span className="onboarding-cat-label">{cat.label}</span>
                  <span className="onboarding-cat-count">
                    {draftIds.filter(id => cat.interests.some(i => i.id === id)).length}/{cat.interests.length}
                  </span>
                  <span className={`onboarding-cat-arrow ${expandedCat === cat.id ? 'expanded' : ''}`}>▶</span>
                </button>
                {expandedCat === cat.id && (
                  <div id={`interest-cat-${cat.id}`} className="onboarding-cat-interests">
                    {cat.interests.map(interest => {
                      const sel = draftIds.includes(interest.id);
                      return (
                        <button
                          key={interest.id}
                          type="button"
                          aria-pressed={sel}
                          className={`chip ${sel ? 'selected' : ''}`}
                          onClick={() => setDraftIds(prev => toggleInterest(prev, interest.id))}
                        >
                          {interest.emoji} {interest.label}
                        </button>
                      );
                    })}
                    <InterestSuggestions
                      interests={draftIds}
                      categoryId={cat.id}
                      onToggle={(id) => setDraftIds(prev => toggleInterest(prev, id))}
                    />
                  </div>
                )}
              </div>
            ))}
          </div>
          <AddCustomInterest
            interests={draftIds}
            onAdd={(text) => setDraftIds(prev => addCustomInterest(prev, text))}
          />
          <div className="onboarding-footer">
            <span style={{ color: 'var(--text-muted)', fontSize: 12 }}>
              {draftIds.length} of {getTotalInterestCount()} selected · max {MAX_INTERESTS}
            </span>
            <button
              className="btn"
              disabled={bootstrapping}
              onClick={async () => {
                if (!onInterestsSelected) return;
                setBootstrapping(true);
                const limited = draftIds.slice(0, MAX_INTERESTS);
                try {
                  // Batch write: PUT /api/profile/me {interests} → bootstrap subscriptions
                  await saveInterests(limited);
                  setSavedIds(limited);
                  // Refresh feed + subscriptions, then close the picker
                  await onInterestsSelected(limited);
                } catch {
                  // Keep the picker open for retry / cancel.
                } finally {
                  // Every exit path must clear this — a throw from
                  // saveInterests (once outside the try) stranded the user
                  // on the bootstrapping screen with no way out.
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

  // Empty-feed copy. Kept on the normal render path (not an early return) so
  // the mobile toolbar survives an empty result — a platform bucket with 0
  // posts must stay switchable back to All.
  // A type filter with no matches is not a sources problem — say so instead
  // of pointing at accounts/interests.
  const emptyMsg = selectedPlatform !== 'all'
    ? `No ${PLATFORM_LABELS[selectedPlatform] || selectedPlatform} posts in this feed yet \u{2014} try Platforms: All.`
    : typeFilter && typeFilter.length > 0
    ? 'No content of the selected type in your feed yet \u{2014} try \u{2728} All content.'
    : feedMode === 'rss'
    ? 'No RSS items yet. Add RSS feeds from Accounts.'
    : feedMode === 'combined'
    ? 'Connect more accounts or add interests to populate your feed.'
    : 'Content matching your interests will appear here once we connect to sources.';

  return (
    <div className="feed-column">
      <div className="feed-column-header feed-chrome-mobile">
        <div className="feed-toolbar">
          {/* Interests gear and sort moved to the action bar (2026-10-14) */}

          {/* ── Mobile toolbar (shown only at ≤550px) ── */}
          <div className="feed-mobile-toolbar">
            {/* Content-type select — mirrors the desktop action bar's
                "Filter by content type" (owner #13: media type filter, not a
                platform picker). One bucket or all content. */}
            <select
              className="feed-type-select feed-type-select-mobile"
              value={typeFilter?.[0] || 'all'}
              onChange={(e) => onTypeChange?.(e.target.value)}
              title="Filter by content type"
              aria-label="Filter by content type"
            >
              <option value="all">✨ All content</option>
              <option value="text">📝 Text</option>
              <option value="blog">✏️ Blog</option>
              <option value="image">📷 Images</option>
              <option value="video">▶️ Videos</option>
              <option value="link">🔗 Links</option>
              <option value="event">📅 Events</option>
              <option value="market">🛒 Classifieds</option>
              <option value="live">📡 Live</option>
              <option value="audio">🎙️ Audio</option>
              <option value="poll">🗳️ Polls</option>
              <option value="list">📋 Lists</option>
              <option value="other">⚙️ Other</option>
            </select>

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

            {/* Time period — filters first, then the sort above orders inside
                the window. Neutral default keeps today's unfiltered feed. */}
            <select
              className="feed-window-select feed-window-select-mobile"
              value={windowPref?.preset || DEFAULT_WINDOW.preset}
              onChange={(e) => onWindowChange?.({ ...(windowPref || DEFAULT_WINDOW), preset: e.target.value as WindowPref['preset'] })}
              title="Time period"
              aria-label="Time period"
            >
              {WINDOW_OPTIONS.map((opt) => (
                <option key={opt.value} value={opt.value}>{opt.label}</option>
              ))}
            </select>

            {/* New post — the same action as the desktop action-bar button,
                pinned right so the mobile header is one row. */}
            <button
              className="feed-compose-btn feed-compose-btn-mobile"
              onClick={() => window.dispatchEvent(new Event('bytescape:openComposer'))}
              title="New post"
            >
              ✎ Post
            </button>
          </div>
        </div>
        {windowPref?.preset === 'custom' && (
          <div className="feed-window-custom feed-window-custom-mobile">
            <input
              type="date"
              aria-label="From date"
              value={windowPref.from}
              onChange={(e) => onWindowChange?.({ ...windowPref, from: e.target.value })}
            />
            <span className="feed-window-custom-sep">–</span>
            <input
              type="date"
              aria-label="To date"
              value={windowPref.to}
              onChange={(e) => onWindowChange?.({ ...windowPref, to: e.target.value })}
            />
          </div>
        )}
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
      <div className="feed-column-scroll" ref={scrollRef}>
        <div className="post-list">
            {bootstrapping ? (
              <div className="empty-feed">
                <h2>SETTING UP YOUR FEED</h2>
                <p>Subscribing to hashtags and feeds for your selected interests...</p>
              </div>
            ) : loading ? (
              <>
                <TerminalLoader sources={loaderSources} />
                <FeedSkeleton />
              </>
            ) : posts.length === 0 ? (
              <div className="empty-feed">
                <h2>NO CONTENT YET</h2>
                <p>{emptyMsg}</p>
              </div>
            ) : posts.map(post => (
              <PostCard key={post.id} post={post} currentUserHandle={currentUserHandle() || undefined} />
            ))}
          <div ref={sentinelRef} style={{ height: 1 }} />
          {hasMore && !loadingMore && posts.length > 0 && (
            <button
              className="btn load-more-btn"
              style={{ display: 'block', margin: '12px auto' }}
              onClick={() => window.dispatchEvent(new CustomEvent('bytescape:loadMore'))}
            >
              {'>'} LOAD MORE POSTS
            </button>
          )}
          {loadingMore && !loading && <TerminalLoader sources={loaderSources} phase="page" />}
          {!loading && !loadingMore && !hasMore && posts.length > 0 && (
            <div
              data-testid="end-of-feed"
              style={{ textAlign: 'center', padding: '16px 8px 24px', color: 'var(--text-muted)', fontSize: 13, letterSpacing: '0.08em' }}
            >
              END OF FEED
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
