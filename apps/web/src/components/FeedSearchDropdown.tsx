import { useEffect, useRef, useState } from 'react';
import type { Category, CategoryItem } from './CategorySidebar';
import { feedgenApi, subscriptionApi, type FeedgenTopic } from '../utils/api';

interface Props {
  categories: Category[];
  activeCategory?: string; // 'following' | 'feeds' | 'hashtags' | undefined on Home
  onScope: (item: CategoryItem, categoryId: string) => void;
  onGlobalSearch: (query: string, mode?: string) => Promise<any[]>;
  onGlobalAdd: (source: any) => Promise<void> | void;
  /** Refresh subscriptions + feed after a generated-feed subscribe succeeds. */
  onFeedgenSubscribed?: () => void | Promise<void>;
  /** Remove a subscription — the same handler CategorySidebar's chips use. */
  onDelete: (categoryId: string, itemId: string) => void | Promise<void>;
}

const GROUP_KIND: Record<string, string[]> = {
  following: ['following', 'follows'],
  feeds: ['feed', 'feeds'],
  hashtags: ['hashtag', 'hashtags'],
};

/**
 * Relocated source search: universal over follows/feeds/hashtags, but smart —
 * the open tab's group leads and pre-filters; Home searches everything. Also
 * adds new subscriptions (the old "Search/add" bar's other job).
 */
export default function FeedSearchDropdown({ categories, activeCategory, onScope, onGlobalSearch, onGlobalAdd, onFeedgenSubscribed, onDelete }: Props) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [scope, setScope] = useState<string>(activeCategory || 'all');
  const [addResults, setAddResults] = useState<any[]>([]);
  const [searching, setSearching] = useState(false);
  const [genTopics, setGenTopics] = useState<FeedgenTopic[] | null>(null);
  const [subscribingRkey, setSubscribingRkey] = useState<string | null>(null);
  // Delete-confirmation popup, mirroring CategorySidebar's chip-x flow.
  const [deleteTarget, setDeleteTarget] = useState<{ groupId: string; item: CategoryItem } | null>(null);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (open) setScope(activeCategory || 'all');
  }, [open, activeCategory]);

  useEffect(() => {
    if (!open) return;
    const onDoc = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('mousedown', onDoc);
    return () => document.removeEventListener('mousedown', onDoc);
  }, [open]);

  // Generated feeds: fetch topic generators whenever the dropdown opens
  useEffect(() => {
    if (!open) return;
    let cancelled = false;
    feedgenApi.topics()
      .then(r => { if (!cancelled) setGenTopics(r.topics); })
      .catch(() => { if (!cancelled) setGenTopics(prev => prev ?? []); });
    return () => { cancelled = true; };
  }, [open]);

  useEffect(() => {
    if (!open || query.trim().length < 2) {
      setAddResults([]);
      return;
    }
    let cancelled = false;
    setSearching(true);
    const t = setTimeout(async () => {
      try {
        const res = await onGlobalSearch(query.trim());
        if (!cancelled) setAddResults(res.slice(0, 6));
      } catch {
        if (!cancelled) setAddResults([]);
      } finally {
        if (!cancelled) setSearching(false);
      }
    }, 350);
    return () => {
      cancelled = true;
      clearTimeout(t);
    };
  }, [query, open]);

  const matches = (item: CategoryItem) =>
    !query.trim() ||
    item.label.toLowerCase().includes(query.trim().toLowerCase());

  // Confirm-then-delete, mirroring CategorySidebar's chip-x flow: routes
  // through FeedLayout's sidebar handler (no duplicated API logic), then
  // refreshes subscriptions + feed via the existing hook.
  const confirmDelete = async () => {
    if (!deleteTarget) return;
    const { groupId, item } = deleteTarget;
    setDeleteTarget(null);
    await onDelete(groupId, item.id);
    await onFeedgenSubscribed?.();
  };

  const genQuery = query.trim().toLowerCase();
  const matchedTopics = (genTopics ?? []).filter((t) =>
    !genQuery ||
    t.name.toLowerCase().includes(genQuery) ||
    t.description.toLowerCase().includes(genQuery) ||
    t.tags.some((tag) => tag.toLowerCase().includes(genQuery))
  );
  const showGenGroup = (scope === 'all' || scope === 'feeds') && genTopics !== null && matchedTopics.length > 0;

  // Generated topics already subscribed: topic rkey vs the feeds group's
  // source_id tail ("feed:at://<did>/<rkey>" → "<rkey>").
  const feedsGroup = categories.find((c) => GROUP_KIND['feeds']?.some((k) => c.id.toLowerCase().includes(k)));
  const subscribedFeedByRkey: Record<string, CategoryItem> = {};
  feedsGroup?.items.forEach((it) => {
    const tail = it.source_id.split('/').pop();
    if (tail) subscribedFeedByRkey[tail] = it;
  });

  const visibleGroups = categories
    .filter((c) => {
      if (scope === 'all') return true;
      return GROUP_KIND[scope]?.some((k) => c.id.toLowerCase().includes(k));
    })
    .map((c) => ({ ...c, items: c.items.filter(matches) }))
    .filter((c) => c.items.length > 0 || !query.trim());

  // Smart ordering: the open tab's group first; on Home the natural order holds.
  if (scope === 'all' && activeCategory) {
    visibleGroups.sort((a, b) => {
      const aKey = GROUP_KIND[activeCategory]?.some((k) => a.id.toLowerCase().includes(k)) ? 0 : 1;
      const bKey = GROUP_KIND[activeCategory]?.some((k) => b.id.toLowerCase().includes(k)) ? 0 : 1;
      return aKey - bKey;
    });
  }

  return (
    <div className="feed-search-dropdown" ref={ref}>
      <input
        className="input-field feed-search-bar"
        placeholder="🔍 Search…"
        value={query}
        onChange={(e) => { setQuery(e.target.value); setOpen(true); }}
        onFocus={() => setOpen(true)}
      />
      {open && (
        <div className="feed-search-panel">
          <div className="feed-search-scopes">
            {[
              { id: 'all', label: 'All' },
              { id: 'following', label: '👥' },
              { id: 'feeds', label: '📡' },
              { id: 'hashtags', label: '#️⃣' },
            ].map((s) => (
              <button
                key={s.id}
                className={`feed-search-scope${scope === s.id ? ' active' : ''}`}
                onClick={() => setScope(s.id)}
              >
                {s.label}
              </button>
            ))}
          </div>
          <div className="feed-search-results">
            {visibleGroups.map((group) => (
              <div key={group.id} className="feed-search-group">
                <div className="feed-search-group-title">
                  {group.icon} {group.label}
                </div>
                {group.items.slice(0, 8).map((item) => (
                  <button
                    key={item.id}
                    className="feed-search-item"
                    onClick={() => {
                      onScope(item, group.id);
                      setOpen(false);
                      setQuery('');
                    }}
                  >
                    {item.avatar ? <img src={item.avatar} alt="" className="feed-search-avatar" /> : null}
                    <span className="feed-search-item-label">{item.label}</span>
                    <span
                      className="chip-x"
                      title={`Remove ${item.label}`}
                      onClick={(e) => {
                        e.stopPropagation(); // remove must never trigger onScope
                        setDeleteTarget({ groupId: group.id, item });
                      }}
                    >×</span>
                  </button>
                ))}
                {group.items.length > 8 && (
                  <div className="feed-search-more">+{group.items.length - 8} more…</div>
                )}
              </div>
            ))}
            {showGenGroup && (
              <div className="feed-search-group">
                <div className="feed-search-group-title">✨ Generated feeds</div>
                {matchedTopics.slice(0, 8).map((t) => {
                  const subscribedFeed = subscribedFeedByRkey[t.rkey];
                  return (
                    <div key={t.rkey} className="feed-search-item feed-search-add-row">
                      <span className="feed-search-item-label" title={t.description}>{t.name}</span>
                      <button
                        className={`btn feed-search-add-btn${subscribedFeed ? ' feed-search-subscribed' : ''}`}
                        disabled={subscribingRkey === t.rkey}
                        onClick={async () => {
                          if (subscribedFeed && feedsGroup) {
                            // Already subscribed → same confirm/delete path as chip-x,
                            // resolving the subscription from the feeds group items.
                            setDeleteTarget({ groupId: feedsGroup.id, item: subscribedFeed });
                            return;
                          }
                          setSubscribingRkey(t.rkey);
                          try {
                            const { at_uri } = await feedgenApi.publish(t.rkey);
                            await subscriptionApi.create({
                              source: 'bytescape_feed',
                              source_id: at_uri,
                              label: t.name,
                              icon: '✨',
                              category: 'feeds',
                            });
                            window.dispatchEvent(new CustomEvent('bytescape:toast', { detail: { message: `Subscribed to ${t.name}!`, type: 'success' } }));
                            await onFeedgenSubscribed?.();
                            setOpen(false);
                            setQuery('');
                          } catch (e) {
                            window.dispatchEvent(new CustomEvent('bytescape:toast', {
                              detail: { message: e instanceof Error ? e.message : 'Failed to subscribe', type: 'error' },
                            }));
                          } finally {
                            setSubscribingRkey(null);
                          }
                        }}
                      >
                        {subscribingRkey === t.rkey ? '…' : subscribedFeed ? '✓ Subscribed' : '＋ Subscribe'}
                      </button>
                    </div>
                  );
                })}
                {matchedTopics.length > 8 && (
                  <div className="feed-search-more">+{matchedTopics.length - 8} more…</div>
                )}
              </div>
            )}
            {query.trim().length >= 2 && (
              <div className="feed-search-group">
                <div className="feed-search-group-title">
                  {searching ? 'Searching Bluesky…' : 'Add new'}
                </div>
                {addResults.map((r, i) => (
                  <div key={r.source_id || r.id || i} className="feed-search-item feed-search-add-row">
                    <span className="feed-search-item-label">{r.label}</span>
                    <button
                      className="btn feed-search-add-btn"
                      onClick={async () => {
                        await onGlobalAdd(r);
                        setOpen(false);
                        setQuery('');
                      }}
                    >
                      ＋ Add
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>
        </div>
      )}
      {/* Delete confirmation popup — same markup/classes as CategorySidebar */}
      {deleteTarget && (
        <div className="delete-confirm-overlay" onClick={() => setDeleteTarget(null)}>
          <div className="delete-confirm-popup" onClick={(e) => e.stopPropagation()}>
            <h3 className="delete-confirm-title">Delete this source?</h3>
            <p className="delete-confirm-name">"{deleteTarget.item.label}"</p>
            <p className="delete-confirm-warning">This will remove it from your feed. You can always add it again later.</p>
            <div className="delete-confirm-buttons">
              <button
                className="btn delete-confirm-cancel"
                onClick={() => setDeleteTarget(null)}
                autoFocus
              >Cancel</button>
              <button
                className="btn delete-confirm-delete"
                onClick={confirmDelete}
              >🔴 DELETE</button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
