import { useCallback, useEffect, useMemo, useState } from 'react';
import GroupPostCard from '../components/GroupPostCard';
import {
  feedApi,
  groupsApi,
  type FeedPost,
  type GroupView,
  type GroupSubscriptionView,
  type GroupRef,
  type GroupPostCounts,
} from '../utils/api';

/**
 * Groups screen — Lemmy/PieFed communities over ActivityPub (design D8).
 *
 * Mirrors the Feed/Events layout conventions: source tabs up top, the
 * interest-filtered content in the reading column (as `GroupPostCard`s), and
 * a right rail with the groups directory (by instance / by kind) plus the
 * user's subscribed groups. Content is fetched through the shared
 * `/api/feed/sources` path so the group cards carry full post bodies.
 */
export default function GroupsScreen({ currentUserHandle }: { currentUserHandle?: string }) {
  const [tab, setTab] = useState<'all' | 'subscriptions'>('all');
  const [directory, setDirectory] = useState<GroupView[]>([]);
  const [subs, setSubs] = useState<GroupSubscriptionView[]>([]);
  const [selected, setSelected] = useState<GroupView | null>(null);
  const [posts, setPosts] = useState<FeedPost[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [q, setQ] = useState('');

  // Right-rail directory + the caller's subscriptions.
  const loadRail = useCallback(() => {
    groupsApi.list({ limit: 60 }).then(setDirectory).catch(() => setDirectory([]));
    groupsApi.subscriptions().then(setSubs).catch(() => setSubs([]));
  }, []);
  useEffect(loadRail, [loadRail]);

  // Reading-column posts for the active tab / selected group.
  const loadPosts = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      // A selected group scopes to it; otherwise the tab decides. Group
      // browsing is per-group / per-subscription (there is no global group
      // firehose), so both unselected tabs fall back to the subscriptions
      // union — "All groups" additionally lets you pick any group below.
      const source = selected ? `groups:${selected.actor_id}` : 'subscriptions:';
      const res = await feedApi.sources(source);
      const items = (res.items || []).filter((p) => p.group);
      if (selected) {
        setPosts(items.filter((p) => p.group?.actor_id === selected.actor_id));
      } else {
        setPosts(items);
      }
    } catch {
      setError('Could not load group posts.');
      setPosts([]);
    } finally {
      setLoading(false);
    }
  }, [selected, tab]);
  useEffect(() => {
    loadPosts();
  }, [loadPosts]);

  const filteredDirectory = useMemo(() => {
    const needle = q.trim().toLowerCase();
    if (!needle) return directory;
    return directory.filter(
      (g) =>
        g.name.toLowerCase().includes(needle) ||
        (g.title || '').toLowerCase().includes(needle) ||
        g.instance.toLowerCase().includes(needle),
    );
  }, [directory, q]);

  // Group by instance for the directory rail (design D8: browse by instance).
  const byInstance = useMemo(() => {
    const map = new Map<string, GroupView[]>();
    for (const g of filteredDirectory) {
      const arr = map.get(g.instance) || [];
      arr.push(g);
      map.set(g.instance, arr);
    }
    return [...map.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  }, [filteredDirectory]);

  return (
    <div className="feed-layout">
      <div className="feed-main" style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
        {/* Source tabs up top — mirrors Feed/Events. */}
        <div className="feed-tabstrip">
          <button
            className={`btn feed-tab${!selected && tab === 'all' ? ' active' : ''}`}
            onClick={() => { setSelected(null); setTab('all'); }}
          >
            👥 All groups
          </button>
          <button
            className={`btn feed-tab${!selected && tab === 'subscriptions' ? ' active' : ''}`}
            onClick={() => { setSelected(null); setTab('subscriptions'); }}
          >
            ⭐ Subscriptions
          </button>
          {selected && (
            <span className="feed-tab-group">
              <button className="btn feed-tab active" title={selected.actor_id}>
                🏘️ {selected.title || selected.name}
              </button>
              <button className="feed-tab-close" title="Close group" onClick={() => setSelected(null)}>×</button>
            </span>
          )}
        </div>

        {selected && (
          <div className="group-screen-header">
            <div>
              <h2 className="group-screen-title">{selected.title || selected.name}</h2>
              <div className="group-screen-sub">c/{selected.name}@{selected.instance} · {selected.post_count} posts</div>
            </div>
          </div>
        )}

        <div className="feed-column" style={{ flex: 1, overflowY: 'auto', padding: '8px 0' }}>
          {loading && <div className="feed-loading">Loading group posts…</div>}
          {error && <div className="error-text">{error}</div>}
          {!loading && !error && posts.length === 0 && (
            <div className="empty-state" style={{ padding: 24, color: 'var(--text-muted)' }}>
              {tab === 'subscriptions' && !selected
                ? 'Follow groups to see their posts here.'
                : 'No group posts yet — the fediverse puller fills this as it indexes Lemmy/PieFed communities.'}
            </div>
          )}
          {posts.map((p) => (
            <GroupPostCard
              key={p.id}
              post={p}
              group={p.group as GroupRef}
              counts={countsOf(p)}
              currentUserHandle={currentUserHandle}
              onFollowChange={() => loadRail()}
            />
          ))}
        </div>
      </div>

      {/* Right rail: groups directory (by instance) + subscribed groups. */}
      <div className="sources-column">
        <div className="sources-search">
          <input
            className="input-field sidebar-search-input"
            placeholder="Search groups…"
            value={q}
            onChange={(e) => setQ(e.target.value)}
          />
        </div>
        <div className="sources-panel">
          <div className="sources-panel-header"><span>Groups directory</span></div>
          <div className="sources-panel-content">
            {byInstance.length === 0 && (
              <div className="category-empty sources-empty">No groups indexed yet.</div>
            )}
            {byInstance.map(([instance, groups]) => (
              <div key={instance} className="sources-section">
                <div className="sources-section-title">
                  <span className="sources-chevron open">v</span> 🌐 {instance} ({groups.length})
                </div>
                {groups.map((g) => (
                  <div
                    key={g.actor_id}
                    className={`sources-item${selected?.actor_id === g.actor_id ? ' active' : ''}`}
                    onClick={() => { setSelected(g); setTab('all'); }}
                  >
                    <span className="sources-dot" />
                    <span className="sources-item-label">{g.title || g.name}</span>
                    {g.following && <span title="Following">✓</span>}
                  </div>
                ))}
              </div>
            ))}
          </div>
        </div>
        <div className="sources-panel">
          <div className="sources-panel-header"><span>Your groups</span></div>
          <div className="sources-panel-content">
            {subs.length === 0 && <div className="category-empty sources-empty">Not following any groups yet.</div>}
            {subs.map((s) => (
              <div
                key={s.actor_id}
                className="sources-item"
                onClick={() => {
                  const g = directory.find((d) => d.actor_id === s.actor_id);
                  if (g) { setSelected(g); setTab('all'); }
                }}
              >
                <span className="sources-dot" />
                <span className="sources-item-label">{s.title || s.name}</span>
                <span className="text-muted" style={{ fontSize: 10 }}>@{s.instance}</span>
              </div>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}

function countsOf(p: FeedPost): GroupPostCounts | undefined {
  if (p.upvotes === undefined && p.downvotes === undefined) return undefined;
  const up = p.upvotes ?? 0;
  const down = p.downvotes ?? 0;
  const total = up + down;
  return {
    upvotes: up,
    downvotes: down,
    comments: p.replies_count || 0,
    ratio: total === 0 ? null : Math.round((up / total) * 100) / 100,
    my_vote: p.my_vote ?? null,
  };
}
