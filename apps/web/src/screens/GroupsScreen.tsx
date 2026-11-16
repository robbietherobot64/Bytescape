import { useCallback, useEffect, useState } from 'react';
import FeedColumn from '../components/FeedColumn';
import { SourceSearch, SourcesPanel } from '@bytescape/events-ui';
import type { SourceCategory, SourceSearchResult } from '@bytescape/events-ui';
import {
  feedApi,
  groupsApi,
  subscriptionApi,
  type FeedPost,
  type GroupView,
  type Subscription,
  type GroupRef,
} from '../utils/api';

/**
 * Groups view — a specialized version of the main feed (owner model): same
 * layout as Feed/Events (standard tab row up top, reading column, standard
 * sources rail on the right), filtered to group-linked posts. No stories, no
 * bespoke shell. The only additions are the "extra controls" row up top (a
 * group search + follow affordance) and the `GroupPostCard` rendering (via
 * `FeedColumn`) that surfaces group identity + votes wherever a group post
 * appears.
 *
 * Population is INTEREST-BASED, not subscription-gated (design D6): the tab
 * scopes map to one parameterized backend query (`/api/feed/groups?scope=…`).
 */
const SCOPE_TABS: { id: string; icon: string; label: string }[] = [
  { id: 'home', icon: '🏠', label: 'Home' },
  { id: 'following', icon: '👥', label: 'Following' },
  { id: 'feeds', icon: '📡', label: 'Feeds' },
  { id: 'hashtags', icon: '#️⃣', label: 'Hashtags' },
  { id: 'subscriptions', icon: '⭐', label: 'Subscriptions' },
];

export default function GroupsScreen({ currentUserHandle }: { currentUserHandle?: string }) {
  const [scope, setScope] = useState('home');
  const [posts, setPosts] = useState<FeedPost[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  // Extra-controls row: group search + quick-follow (subordinate to the tabs).
  const [q, setQ] = useState('');
  const [results, setResults] = useState<GroupView[]>([]);
  const [followingIds, setFollowingIds] = useState<Set<string>>(new Set());
  const [subs, setSubs] = useState<Subscription[]>([]);

  const load = useCallback(async () => {
    setLoading(true);
    setError('');
    try {
      const res = await feedApi.groupScope(scope, 50);
      setPosts(res.items || []);
    } catch {
      setError('Could not load group posts.');
      setPosts([]);
    } finally {
      setLoading(false);
    }
  }, [scope]);

  useEffect(() => {
    load();
  }, [load]);

  // Sources rail: the user's subscriptions (for the standard sources panel).
  const loadSubs = useCallback(() => {
    subscriptionApi
      .list()
      .then(setSubs)
      .catch(() => setSubs([]));
    groupsApi
      .subscriptions()
      .then((gs) => setFollowingIds(new Set(gs.map((g) => g.actor_id))))
      .catch(() => {});
  }, []);
  useEffect(loadSubs, [loadSubs]);

  // Extra-controls: debounced group search (name/title against the registry).
  useEffect(() => {
    const needle = q.trim();
    if (needle.length < 2) {
      setResults([]);
      return;
    }
    const t = setTimeout(() => {
      groupsApi
        .list({ q: needle, limit: 6 })
        .then(setResults)
        .catch(() => setResults([]));
    }, 300);
    return () => clearTimeout(t);
  }, [q]);

  const toggleFollow = async (g: GroupView) => {
    try {
      if (followingIds.has(g.actor_id)) {
        await groupsApi.unfollow(g.actor_id);
        setFollowingIds((prev) => {
          const next = new Set(prev);
          next.delete(g.actor_id);
          return next;
        });
      } else {
        await groupsApi.follow(g.actor_id, g.title || g.name);
        setFollowingIds((prev) => new Set(prev).add(g.actor_id));
      }
      loadSubs();
      if (scope === 'subscriptions') load();
    } catch {
      /* keep UI state; the follow control is best-effort */
    }
  };

  // Standard sources rail: the viewer's subscribed groups as a source
  // category (the same "Your sources" panel the Feed renders). Kept minimal —
  // the groups view scopes content by tab, so the rail is browse/follow only.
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
  const onScope = (_item: unknown, categoryId: string) => {
    if (categoryId === 'groups') setScope('subscriptions');
  };
  const onDelete = async (categoryId: string, itemId: string) => {
    if (categoryId !== 'groups') return;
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
        {/* Extra controls up top (subordinate): group search + follow. */}
        <div className="groups-controls">
          <div className="groups-search">
            <input
              className="input-field groups-search-input"
              placeholder="Search groups to follow…"
              value={q}
              onChange={(e) => setQ(e.target.value)}
            />
            {results.length > 0 && (
              <div className="groups-search-results">
                {results.map((g) => (
                  <div key={g.actor_id} className="groups-search-item">
                    <span className="groups-search-name">
                      {g.title || g.name}
                      <span className="groups-search-instance">@{g.instance}</span>
                    </span>
                    <button
                      className={`btn groups-follow-btn${followingIds.has(g.actor_id) ? ' following' : ''}`}
                      onClick={() => toggleFollow(g)}
                    >
                      {followingIds.has(g.actor_id) ? '✓ Following' : '+ Follow'}
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>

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
          sortMode="new"
          onSortChange={() => {}}
        />
      </div>

      {/* Standard sources rail — same SourceSearch + SourcesPanel as Feed. */}
      <div className="sources-column">
        <div className="sources-search">
          <SourceSearch
            categories={categories}
            onScope={onScope}
            onGlobalSearch={async (query: string): Promise<SourceSearchResult[]> => {
              const groups = await feedApi.searchGroups(query);
              return groups as unknown as SourceSearchResult[];
            }}
            onGlobalAdd={async (source: SourceSearchResult) => {
              const actorId = (source.source_id || source.uri || '').replace(/^groups:/, '');
              if (actorId) {
                await groupsApi.follow(actorId, source.label);
                loadSubs();
              }
            }}
            onDelete={onDelete}
          />
        </div>
        <SourcesPanel
          categories={categories}
          onScope={onScope}
          onDelete={onDelete}
        />
      </div>
    </div>
  );
}

export type { GroupRef };
