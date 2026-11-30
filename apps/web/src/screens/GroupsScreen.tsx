import { useCallback, useEffect, useMemo, useState, type ReactNode } from 'react';
import FeedColumn from '../components/FeedColumn';
import { ModuleIcon } from '../components/brand/BrandArt';
import { useSuggestedGroups } from '../components/FeedLayout';
import { SourcesPanel } from '@bytescape/events-ui';
import type { SourceCategory } from '@bytescape/events-ui';
import {
  feedApi,
  groupsApi,
  subscriptionApi,
  type FeedPost,
  type Subscription,
} from '../utils/api';
import { WINDOW_OPTIONS, type WindowPref } from '../utils/feedWindow';
import { useDocumentTitle } from '../utils/useDocumentTitle';

/**
 * Groups view — a specialized version of the main feed (owner model): same
 * layout as Feed/Events (standard tab row up top, reading column, standard
 * sources rail on the right), filtered to group-linked posts. No stories.
 *
 * Search is ONLY the global search bar (upper right) — it already searches
 * groups and deep-links a result to the CommunityScreen. No other search UI in
 * the groups section (owner round 3).
 *
 * Population is INTEREST-BASED (design D6): the tab scopes map to one
 * parameterized backend query (`/api/feed/groups?scope=…`).
 */
// Tab order: Home / Following / Feeds / Hashtags / Groups — same order as the
// main feed's strip. BrandArt has no Feeds/Hashtags module icon, so those keep
// their emoji; Following and Groups use the brand glyphs.
const SCOPE_TABS: { id: string; icon: ReactNode; label: string }[] = [
  { id: 'home', icon: '🏠', label: 'Home' },
  { id: 'following', icon: <ModuleIcon name="Profile" />, label: 'Following' },
  { id: 'feeds', icon: '📡', label: 'Feeds' },
  { id: 'hashtags', icon: '#️⃣', label: 'Hashtags' },
  { id: 'subscriptions', icon: <ModuleIcon name="Groups" />, label: 'Groups' },
];

// ── Groups-scoped filter persistence ────────────────────────────────────────
// The main feed's helpers in `utils/feedWindow.ts` are hard-wired to the
// `bytescape_feed_*` keys, so Groups keeps its own copies under
// `bytescape_groups_*` — the two surfaces never bleed into each other.

const GROUPS_DATE_RE = /^\d{4}-\d{2}-\d{2}$/;

const normGroupsDate = (raw: string | null): string =>
  raw && GROUPS_DATE_RE.test(raw) ? raw : '';

/** Query params for `groupScope` — same neutrality encoding as the main
 *  feed's `windowQuery`: 'all' and an empty custom form mean no filter. */
const groupsWindowQuery = (
  pref: WindowPref,
): { window?: string; from?: string; to?: string } => {
  if (pref.preset === 'all') return {};
  if (pref.preset === 'custom') {
    const from = normGroupsDate(pref.from);
    const to = normGroupsDate(pref.to);
    if (!from && !to) return {};
    return { window: 'custom', from, to };
  }
  return { window: pref.preset };
};

const saveGroupsWindow = (pref: WindowPref): void => {
  localStorage.setItem('bytescape_groups_window', pref.preset);
  localStorage.setItem('bytescape_groups_window_from', pref.from);
  localStorage.setItem('bytescape_groups_window_to', pref.to);
};

export default function GroupsScreen({ currentUserHandle }: { currentUserHandle?: string }) {
  const [scope, setScope] = useState('home');
  const [posts, setPosts] = useState<FeedPost[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const [subs, setSubs] = useState<Subscription[]>([]);

  // Filter axes — the same client-owned prefs as the main feed, persisted
  // under the Groups-scoped keys (see the helpers above). Sort defaults to
  // 'new'; the time period defaults to 'all' (unfiltered) so the never-blank
  // groups population never shrinks to a fresh-load window on first visit.
  const [sortMode, setSortMode] = useState<string>(() => {
    const stored = localStorage.getItem('bytescape_groups_sort');
    return stored === 'popular' ? 'popular' : 'new';
  });
  const [contentTypes, setContentTypes] = useState<string[]>(() => {
    try {
      return JSON.parse(localStorage.getItem('bytescape_groups_types') || '[]');
    } catch {
      return [];
    }
  });
  const [platformFilter, setPlatformFilter] = useState<string>(() => {
    const stored = localStorage.getItem('bytescape_groups_platform') || 'all';
    return ['bytescape', 'bluesky', 'mastodon', 'lemmy', 'pixelfed'].includes(stored) ? stored : 'all';
  });
  const [windowPref, setWindowPref] = useState<WindowPref>(() => {
    const raw = localStorage.getItem('bytescape_groups_window');
    const preset = WINDOW_OPTIONS.some((o) => o.value === raw)
      ? (raw as WindowPref['preset'])
      : 'all';
    return {
      preset,
      from: normGroupsDate(localStorage.getItem('bytescape_groups_window_from')),
      to: normGroupsDate(localStorage.getItem('bytescape_groups_window_to')),
    };
  });
  useDocumentTitle('Groups');

  const load = useCallback(async () => {
    setLoading(true);
    setError('');
    try {
      const res = await feedApi.groupScope(scope, 50, {
        sort: sortMode,
        types: contentTypes.join(',') || undefined,
        platform: platformFilter,
        ...groupsWindowQuery(windowPref),
      });
      setPosts(res.items || []);
    } catch {
      setError('Could not load group posts.');
      setPosts([]);
    } finally {
      setLoading(false);
    }
  }, [scope, sortMode, contentTypes, platformFilter, windowPref]);

  useEffect(() => {
    load();
  }, [load]);

  // Sources rail: the user's subscribed groups (source='ap_group') rendered as
  // a standard source section — toggleable/removed like any other source (D4).
  const loadSubs = useCallback(() => {
    subscriptionApi.list().then(setSubs).catch(() => setSubs([]));
  }, []);
  useEffect(loadSubs, [loadSubs]);

  // Interest-driven community suggestions for the panel's Groups section.
  const { suggested, followSuggested, openSuggested } = useSuggestedGroups(loadSubs);

  // Filter handlers — each persists to its Groups key and flips state; load()
  // is keyed on the filters, so every change re-runs the one groups query.
  const changeSort = (next: string) => {
    localStorage.setItem('bytescape_groups_sort', next);
    setSortMode(next);
  };
  const changeType = (v: string) => {
    const next = v === 'all' ? [] : [v];
    localStorage.setItem('bytescape_groups_types', JSON.stringify(next));
    setContentTypes(next);
  };
  const changePlatform = (next: string) => {
    localStorage.setItem('bytescape_groups_platform', next);
    setPlatformFilter(next);
  };
  const changeWindow = (next: WindowPref) => {
    saveGroupsWindow(next);
    setWindowPref(next);
  };

  // Chips over the non-neutral axes: FeedColumn renders them with the shared
  // `.active-filter-chip`, and a click clears every filter at once (sort is a
  // view choice, not a filter — it survives a clear, like on the main feed).
  const activeFilters = useMemo(() => {
    const chips = new Set<string>();
    if (contentTypes.length > 0) chips.add(`type:${contentTypes[0]}`);
    if (platformFilter !== 'all') chips.add(`platform:${platformFilter}`);
    if (groupsWindowQuery(windowPref).window) chips.add(`window:${windowPref.preset}`);
    return chips;
  }, [contentTypes, platformFilter, windowPref]);
  const onClearFilters = useCallback(() => {
    localStorage.setItem('bytescape_groups_types', '[]');
    setContentTypes([]);
    localStorage.setItem('bytescape_groups_platform', 'all');
    setPlatformFilter('all');
    saveGroupsWindow({ preset: 'all', from: '', to: '' });
    setWindowPref({ preset: 'all', from: '', to: '' });
  }, []);

  const categories: SourceCategory[] = [
    {
      id: 'groups',
      label: 'Groups',
      icon: '👥',
      items: subs
        .filter((s) => s.category === 'groups')
        .map((s) => ({
          id: s.id,
          label: s.label,
          source_id: s.source_id,
          source_type: 'community',
          icon: s.icon,
        })),
    },
  ];
  const onScope = (_item: SourceCategory['items'][number], _categoryId: string) => {
    setScope('subscriptions');
  };
  const onDelete = async (_categoryId: string, itemId: string) => {
    const sub = subs.find((s) => s.id === itemId);
    if (sub) {
      await subscriptionApi.delete(sub.id).catch(() => {});
      await groupsApi.unfollow(sub.source_id).catch(() => {});
      loadSubs();
    }
  };

  return (
    <div className="feed-layout">
      <div
        className="feed-main"
        style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}
      >
        {/* Standard tab row — identical shape to Feed/Events. */}
        <div className="feed-tabstrip">
          {SCOPE_TABS.map((t) => (
            <button
              key={t.id}
              className={`btn feed-tab${scope === t.id ? ' active' : ''}`}
              onClick={() => setScope(t.id)}
            >
              {t.icon} {t.label}
            </button>
          ))}
        </div>

        {/* Filter bar — the main feed's action bar trimmed to what the groups
            query supports: content type, sort, and time period (platform lives
            in FeedColumn's toolbar; the active-filter chips render from
            activeFilters inside FeedColumn). */}
        <div
          className="feed-actionbar"
          style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '2px 0 8px', flexWrap: 'wrap' }}
        >
          <select
            className="feed-sort-select"
            value={contentTypes[0] || 'all'}
            onChange={(e) => changeType(e.target.value)}
            title="Filter by content type"
          >
            <option value="all">✨ All content</option>
            <option value="text">📝 Text posts</option>
            <option value="blog">✏️ Blog posts</option>
            <option value="image">📷 Images</option>
            <option value="video">▶️ Videos</option>
            <option value="link">🔗 Links</option>
            <option value="event">📅 Events</option>
            <option value="market">🛒 Classifieds</option>
            <option value="live">📡 Live streams</option>
            <option value="audio">🎙️ Audio</option>
            <option value="poll">🗳️ Polls</option>
            <option value="list">📋 Lists</option>
            <option value="other">⚙️ Other</option>
          </select>
          <select
            className="feed-sort-select"
            value={sortMode}
            onChange={(e) => changeSort(e.target.value)}
            title="Sort feed"
          >
            <option value="new">New</option>
            <option value="popular">Popular</option>
          </select>
          <select
            className="feed-sort-select feed-window-select"
            value={windowPref.preset}
            onChange={(e) => changeWindow({ ...windowPref, preset: e.target.value as WindowPref['preset'] })}
            title="Time period"
          >
            {WINDOW_OPTIONS.map((opt) => (
              <option key={opt.value} value={opt.value}>{opt.label}</option>
            ))}
          </select>
          {windowPref.preset === 'custom' && (
            <span className="feed-window-custom" title="Custom date range (UTC; empty end = open-ended)">
              <input
                type="date"
                aria-label="From date"
                value={windowPref.from}
                onChange={(e) => changeWindow({ ...windowPref, from: e.target.value })}
              />
              <span className="feed-window-custom-sep">–</span>
              <input
                type="date"
                aria-label="To date"
                value={windowPref.to}
                onChange={(e) => changeWindow({ ...windowPref, to: e.target.value })}
              />
            </span>
          )}
        </div>

        {/* Reading column — the standard FeedColumn (renders GroupPostCard for
            group posts, PostCard otherwise). */}
        <FeedColumn
          posts={posts}
          loading={loading}
          error={error}
          feedMode="combined"
          viewMode="feed"
          loadingMore={false}
          hasMore={false}
          onRetry={load}
          activeFilters={activeFilters}
          onClearFilters={onClearFilters}
          sortMode={sortMode}
          onSortChange={changeSort}
          typeFilter={contentTypes}
          onTypeChange={changeType}
          platform={platformFilter}
          onPlatformChange={changePlatform}
          windowPref={windowPref}
          onWindowChange={changeWindow}
        />
      </div>

      {/* Standard sources rail — groups as toggleable sources (D4). NO search
          box here: the ONLY search is the top-right global bar (owner round 4). */}
      <div className="sources-column">
        <SourcesPanel
          categories={categories}
          onScope={onScope}
          onDelete={onDelete}
          suggested={suggested}
          onFollowSuggested={followSuggested}
          onOpenSuggested={openSuggested}
        />
      </div>
    </div>
  );
}
