import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { SourceSearch, SourcesPanel } from '@bytescape/events-ui';
import { ClusteredMap, MapExclusionNote, MapListToggle, groupPoints } from '@bytescape/map-ui';
import type { SourceCategory, SourceCategoryItem } from '@bytescape/events-ui';
import {
  api,
  classifiedsApi,
  subscriptionApi,
  type ClassifiedCategory,
  type ClassifiedComment,
  type ClassifiedCreateInput,
  type ClassifiedListing,
  type Subscription,
} from '../utils/api';
import {
  categoryIcon,
  categoryLabel,
  intentLabel,
  priceFieldApplies,
} from '../utils/classifieds';
import { useDocumentTitle } from '../utils/useDocumentTitle';

/** Feed-shaped scopes: the same four tabs the main feed exposes. `home` is
 *  the unscoped browse; `following`/`hashtags` are viewer-scoped; `feeds`
 *  shows listings arriving from federated marketplace feeds. */
type Scope = 'home' | 'following' | 'feeds' | 'hashtags';

const SCOPE_TABS: { id: Scope; icon: string; label: string }[] = [
  { id: 'home', icon: '🏠', label: 'Home' },
  { id: 'following', icon: '👥', label: 'Following' },
  { id: 'feeds', icon: '📡', label: 'Feeds' },
  { id: 'hashtags', icon: '#️⃣', label: 'Hashtags' },
];

const INTENTS = [
  { id: '', label: 'All types' },
  { id: 'offer', label: 'Offers' },
  { id: 'request', label: 'Wanted' },
];

/** Seller identity click-through, same treatment as post authors: federated
 *  rows open their canonical actor URL; native handles go through the app's
 *  profile router (local → Profile tab, remote handle → home domain). */
function openSellerProfile(
  e: { stopPropagation: () => void },
  listing: { author: string; author_url?: string; source: string },
) {
  e.stopPropagation();
  if (listing.author_url) {
    window.open(listing.author_url, '_blank', 'noopener,noreferrer');
    return;
  }
  window.dispatchEvent(
    new CustomEvent('bytescape:viewProfile', {
      detail: { handle: listing.author, source: listing.source },
    }),
  );
}

/** Comment thread in the listing detail pane. Mirrors PostCommentThread's
 *  markup so threads look the same across post/story/listing surfaces.
 *  App-DB comments only — not federated (see migration 112). */
function ListingComments({
  listing,
  onNotice,
}: {
  listing: ClassifiedListing;
  onNotice: (message: string) => void;
}) {
  const [items, setItems] = useState<ClassifiedComment[]>(listing.comments ?? []);
  const [count, setCount] = useState(listing.comments_count ?? 0);
  const [text, setText] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const token = localStorage.getItem('bytescape_token');

  const submit = async () => {
    if (submitting || !text.trim()) return;
    setSubmitting(true);
    try {
      const created = await classifiedsApi.comment(listing.uri, text.trim());
      setItems((prev) => [...prev, created]);
      setCount((c) => c + 1);
      setText('');
    } catch (e) {
      onNotice(e instanceof Error ? e.message : 'Could not post comment');
    } finally {
      setSubmitting(false);
    }
  };

  const remove = async (id: string) => {
    if (!window.confirm('Delete this comment?')) return;
    try {
      await classifiedsApi.deleteComment(id);
      setItems((prev) => prev.filter((c) => c.id !== id));
      setCount((c) => Math.max(0, c - 1));
    } catch (e) {
      onNotice(e instanceof Error ? e.message : 'Could not delete comment');
    }
  };

  return (
    <div className="post-comments" onClick={(e) => e.stopPropagation()}>
      <h4 className="comments-title">Comments ({count})</h4>
      {items.length === 0 ? (
        <p className="comments-loading">No comments yet.</p>
      ) : (
        items.map((c) => (
          <div key={c.id} className="comment-item">
            <div className="comment-header">
              <strong
                className="comment-author-link"
                style={{ cursor: 'pointer' }}
                onClick={(e) =>
                  openSellerProfile(e, {
                    author: c.author,
                    source: listing.source,
                  })
                }
              >
                {c.author}
              </strong>
              <span className="comment-time">{timeAgo(c.created_at)}</span>
              {c.mine && (
                <button className="comment-delete" onClick={() => remove(c.id)}>
                  Delete
                </button>
              )}
            </div>
            <p className="comment-body">{c.body}</p>
          </div>
        ))
      )}
      {token ? (
        <div className="comment-composer">
          <textarea
            value={text}
            onChange={(e) => setText(e.target.value)}
            placeholder="Add a comment…"
            maxLength={2000}
            rows={2}
          />
          <button
            className="action-btn"
            disabled={submitting || !text.trim()}
            onClick={submit}
          >
            {submitting ? 'Posting…' : 'Post comment'}
          </button>
        </div>
      ) : (
        <div className="comment-composer">
          <p className="comments-signin">Sign in to comment.</p>
          <button className="action-btn" onClick={() => { window.location.href = '/?join=1'; }}>
            Sign in
          </button>
        </div>
      )}
    </div>
  );
}

interface NativeFollow {
  id: string;
  label?: string;
  actor?: string;
  avatar?: string;
}

const API_BASE =
  (import.meta.env.VITE_API_BASE as string | undefined) ||
  (window.location.hostname === 'localhost' ? 'http://localhost:8080' : '');

/** Relative media URLs (`/uploads/...`, blob proxy) resolve against the API. */
function mediaSrc(url: string): string {
  return url.startsWith('/') ? `${API_BASE}${url}` : url;
}

function timeAgo(ts: string | null): string {
  if (!ts) return '';
  const diff = Date.now() - new Date(ts).getTime();
  if (diff < 60_000) return 'just now';
  if (diff < 3_600_000) return `${Math.floor(diff / 60_000)}m ago`;
  if (diff < 86_400_000) return `${Math.floor(diff / 3_600_000)}h ago`;
  return new Date(ts).toLocaleDateString();
}

/** A listing in the main feed's post-card shell — same header, body and
 *  action row, so classifieds read as part of the same stream. */
function ListingCard({
  listing,
  categories,
  selected,
  saved,
  revealed,
  onOpen,
  onToggleSave,
  onReveal,
}: {
  listing: ClassifiedListing;
  categories: ClassifiedCategory[];
  selected: boolean;
  saved: boolean;
  revealed: boolean;
  onOpen: () => void;
  onToggleSave: () => void;
  onReveal: () => void;
}) {
  return (
    <article
      className={`post-card listing-card${selected ? ' listing-card-selected' : ''}`}
      onClick={onOpen}
      tabIndex={0}
      role="button"
      style={{ position: 'relative' }}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          onOpen();
        }
      }}
    >
      {listing.nsfw && !revealed && (
        <button
          className="nsfw-reveal"
          onClick={(e) => { e.stopPropagation(); onReveal(); }}
          style={{
            position: 'absolute', inset: 0, zIndex: 10, width: '100%',
            background: 'rgba(0,0,0,0.55)', color: '#fff', border: 'none',
            fontSize: 15, fontWeight: 700, cursor: 'pointer',
          }}
        >
          ⚠️ NSFW — click to reveal
        </button>
      )}
      <div style={{ filter: listing.nsfw && !revealed ? 'blur(22px)' : 'none' }}>
      <div className="post-header">
        <div className="post-avatar" aria-hidden>
          <span className="post-avatar-fallback">{categoryIcon(listing.category)}</span>
        </div>
        <div
          className="post-author-info post-author-clickable"
          onClick={(e) => openSellerProfile(e, listing)}
          style={{ cursor: 'pointer' }}
        >
          <span className="post-author-name">{listing.author}</span>
          <span className="post-author-handle">
            {categoryLabel(categories, listing.category)} · {intentLabel(listing.intent)}
            {listing.nsfw ? ' · NSFW' : ''}
          </span>
        </div>
        <span className="post-time">{timeAgo(listing.created_at)}</span>
      </div>
      <div className="post-body">
        <div className="post-body-inner">
          <div className="listing-title">{listing.title}</div>
          {listing.description && <p className="listing-desc">{listing.description}</p>}
          {listing.images.length > 0 && (
            <img
              className="listing-cover"
              src={mediaSrc(listing.images[0])}
              alt=""
              loading="lazy"
            />
          )}
          <div className="listing-facts">
            {listing.price && (
              <span className="listing-price">
                {listing.price}
                {listing.currency ? ` ${listing.currency}` : ''}
              </span>
            )}
            {listing.location_text && <span>📍 {listing.location_text}</span>}
            {listing.tags.slice(0, 4).map((tag) => (
              <span key={tag} className="listing-tag">#{tag}</span>
            ))}
          </div>
        </div>
      </div>
      <div className="post-actions">
        <button
          className={`action-btn${saved ? ' has-reaction' : ''}`}
          onClick={(e) => {
            e.stopPropagation();
            onToggleSave();
          }}
          title={saved ? 'Remove from saved' : 'Save listing'}
        >
          {saved ? '★' : '☆'} <span className="action-count">{saved ? 'Saved' : 'Save'}</span>
        </button>
        {/* Source identity is a link too (same treatment as the seller):
            federated rows open their canonical page on the source site. */}
        {listing.uri.startsWith('https://') ? (
          <a
            className="listing-source"
            href={listing.uri}
            target="_blank"
            rel="noopener noreferrer"
            onClick={(e) => e.stopPropagation()}
            title="Open the original on the source site"
          >
            {listing.source} ↗
          </a>
        ) : (
          <span className="listing-source">{listing.source}</span>
        )}
      </div>
      </div>
    </article>
  );
}

export default function ExchangeScreen() {
  const [categories, setCategories] = useState<ClassifiedCategory[]>([]);
  const [feeMode, setFeeMode] = useState('test');
  const [listings, setListings] = useState<ClassifiedListing[]>([]);
  const [selected, setSelected] = useState<ClassifiedListing | null>(null);
  const [scope, setScope] = useState<Scope>('home');
  const [scopeId, setScopeId] = useState('');
  const [category, setCategory] = useState('');
  const [intent, setIntent] = useState('');
  const [query, setQuery] = useState('');
  const [sort, setSort] = useState('interests');
  // Map/list toggle (spec: Exchange map view) — the map renders the current
  // browse result set, so the toggle preserves it exactly.
  const [view, setView] = useState<'list' | 'map'>('list');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [showCreate, setShowCreate] = useState(false);
  const [showFavorites, setShowFavorites] = useState(false);
  const [showMine, setShowMine] = useState(false);
  const [favorites, setFavorites] = useState<Set<string>>(new Set());
  // Per-listing NSFW reveal (card and detail share the uri key), mirroring
  // PostCard's blur-until-revealed contract for classifieds.
  const [revealedNsfw, setRevealedNsfw] = useState<Set<string>>(new Set());
  const [retryKey, setRetryKey] = useState(0);
  const [subscriptions, setSubscriptions] = useState<Subscription[]>([]);
  const [nativeFollows, setNativeFollows] = useState<NativeFollow[]>([]);
  const createButtonRef = useRef<HTMLButtonElement>(null);
  const titleRef = useRef<HTMLInputElement>(null);

  const [title, setTitle] = useState('');
  const [description, setDescription] = useState('');
  const [newCategory, setNewCategory] = useState('for-sale');
  const [newIntent, setNewIntent] = useState<'offer' | 'request'>('offer');
  const [price, setPrice] = useState('');
  const [currency, setCurrency] = useState('USD');
  const [tags, setTags] = useState('');
  const [submitting, setSubmitting] = useState(false);
  const [formError, setFormError] = useState<string | null>(null);
  const [sensitive, setSensitive] = useState(false);
  const [imageFiles, setImageFiles] = useState<File[]>([]);
  const [locationText, setLocationText] = useState('');
  useDocumentTitle('Exchange');

  const activeCategory = useMemo(
    () => categories.find((c) => c.rkey === newCategory),
    [categories, newCategory],
  );

  // Map mode (spec: Exchange map view / Approximate pin display): pins at the
  // geocoded venue/city-level point, popup cards show the location text only
  // — never precise addresses. Listings without coordinates stay list-only.
  const mapPoints = useMemo(
    () =>
      groupPoints(
        listings,
        (l) =>
          typeof l.lat === 'number' && typeof l.lng === 'number'
            ? { lat: l.lat, lng: l.lng }
            : null,
        (l) => ({
          id: l.uri,
          title: l.title,
          thumbnail: l.images[0] ? mediaSrc(l.images[0]) : null,
          location: l.location_text,
        }),
      ),
    [listings],
  );
  const hiddenCount = listings.length - mapPoints.reduce((sum, p) => sum + p.cards.length, 0);

  useEffect(() => {
    classifiedsApi
      .categories()
      .then((r) => {
        setCategories(r.items);
        setFeeMode(r.fee_mode);
        if (r.items.length && !r.items.some((c) => c.rkey === 'for-sale')) {
          setNewCategory(r.items[0].rkey);
        }
      })
      .catch((e: Error) => setError(e.message || 'Failed to load categories'));
  }, []);

  // ── The sources rail is the main feed's: follows, feeds, hashtags ──
  const loadSources = useCallback(async () => {
    const [subs, follows] = await Promise.all([
      subscriptionApi.list().catch(() => null),
      api<{ follows: NativeFollow[] }>('/api/feed/follows').catch(() => null),
    ]);
    if (subs) {
      setSubscriptions(
        subs.filter(
          (s) =>
            s.source === 'bootstrap_hashtag' ||
            (!s.source_id.startsWith('mastodon:') && !s.source_id.startsWith('lemmy:')),
        ),
      );
    }
    if (follows) setNativeFollows(follows.follows || []);
  }, []);

  useEffect(() => {
    loadSources();
  }, [loadSources]);

  const sourceCategories: SourceCategory[] = useMemo(
    () => [
      {
        id: 'following',
        label: 'Following',
        icon: '👤',
        items: [
          ...nativeFollows.map((f) => ({
            id: f.id,
            label: f.label || f.actor?.split('/').pop() || 'Unknown',
            enabled: true,
            source_type: 'follows',
            source_id: `follows:${f.actor}`,
            avatar: f.avatar,
          })),
          ...subscriptions
            .filter((s) => s.category === 'follows')
            .map((s) => ({
              id: s.id,
              label: s.label,
              enabled: true,
              source_type: 'follows',
              source_id: `follows:${s.source_id}`,
            })),
        ],
      },
      {
        id: 'feeds',
        label: 'Feeds',
        icon: '📡',
        items: subscriptions
          .filter((s) => s.category === 'feeds')
          .map((s) => ({
            id: s.id,
            label: s.label,
            enabled: true,
            source_type: 'feed',
            source_id: `feed:${s.source_id}`,
          })),
      },
      {
        id: 'hashtags',
        label: 'Hashtags',
        icon: '#',
        items: subscriptions
          .filter((s) => s.category === 'hashtags')
          .map((s) => ({
            id: s.id,
            label: s.label,
            enabled: true,
            source_type: 'hashtag',
            source_id: `hashtag:${s.source_id}`,
          })),
      },
    ],
    [subscriptions, nativeFollows],
  );

  const buildParams = useCallback((): Record<string, string> => {
    const params: Record<string, string> = { limit: '50', sort };
    if (category) params.category = category;
    if (intent) params.intent = intent;
    if (query.trim()) params.q = query.trim();
    if (scope !== 'home') params.scope = scope;
    if (scopeId) params.scope_id = scopeId;
    return params;
  }, [category, intent, query, sort, scope, scopeId]);

  useEffect(() => {
    const timer = setTimeout(() => {
      if (showMine) {
        setLoading(true);
        setError(null);
        classifiedsApi
          .mine()
          .then((r) => setListings(r.items))
          .catch((e: Error) => { setError(e.message || 'Failed to load your listings'); setListings([]); })
          .finally(() => setLoading(false));
        return;
      }
      if (showFavorites) {
        setLoading(true);
        setError(null);
        classifiedsApi
          .favorites({ limit: '100' })
          .then((r) => {
            setListings(r.items);
            setFavorites(new Set(r.items.map((l) => l.uri)));
          })
          .catch((e: Error) => { setError(e.message || 'Failed to load favorites'); setListings([]); })
          .finally(() => setLoading(false));
        return;
      }
      setLoading(true);
      setError(null);
      classifiedsApi
        .listings(buildParams())
        .then((r) => setListings(r.items))
        .catch((e: Error) => { setError(e.message || 'Failed to load listings'); setListings([]); })
        .finally(() => setLoading(false));
    }, 250);
    return () => clearTimeout(timer);
  }, [buildParams, showFavorites, showMine, retryKey]);

  const reload = async () => {
    if (showMine || showFavorites) {
      setRetryKey((k) => k + 1);
      return;
    }
    const r = await classifiedsApi.listings(buildParams());
    setListings(r.items);
  };

  const openDetail = async (listing: ClassifiedListing) => {
    setSelected(listing);
    try {
      setSelected(await classifiedsApi.detail(listing.uri));
    } catch (e) {
      // Server drops marked listings under Exclude (403); the list row is
      // a stale pre-gate snapshot — clear it and tell the viewer why.
      if (e instanceof Error && e.message.includes('NSFW listing hidden by your preference')) {
        setSelected(null);
        setNotice('This listing is hidden by your NSFW preference.');
        return;
      }
      // List row is enough if detail refresh fails.
    }
  };

  useEffect(() => {
    if (showCreate) titleRef.current?.focus();
  }, [showCreate]);

  const closeCreate = () => {
    setShowCreate(false);
    createButtonRef.current?.focus();
  };

  const resetForm = () => {
    setTitle('');
    setDescription('');
    setNewCategory(categories[0]?.rkey || 'for-sale');
    setNewIntent('offer');
    setPrice('');
    setCurrency('USD');
    setTags('');
    setSensitive(false);
    setImageFiles([]);
    setLocationText('');
    setFormError(null);
  };

  const submit = async () => {
    if (!title.trim()) {
      setFormError('Title is required');
      return;
    }
    setSubmitting(true);
    setFormError(null);
    let uploadedImages: string[] = [];
    try {
      const token = localStorage.getItem('bytescape_token');
      for (const file of imageFiles) {
        const formData = new FormData();
        formData.append('file', file);
        const res = await fetch(`${API_BASE}/api/media/upload`, {
          method: 'POST',
          headers: token ? { Authorization: `Bearer ${token}` } : undefined,
          body: formData,
        });
        if (!res.ok) {
          throw new Error((await res.text().catch(() => '')) || 'Image upload failed');
        }
        const data = (await res.json()) as { url: string };
        uploadedImages.push(data.url);
      }
    } catch (e) {
      setFormError(e instanceof Error ? e.message : 'Image upload failed');
      setSubmitting(false);
      return;
    }
    const body: ClassifiedCreateInput = {
      title: title.trim(),
      description: description.trim(),
      category: newCategory,
      intent: newIntent,
      tags: tags.split(',').map((t) => t.trim()).filter(Boolean),
      labels: sensitive ? ['graphic-media'] : [],
      images: uploadedImages,
      location: locationText.trim() || undefined,
    };
    if (priceFieldApplies(activeCategory, newIntent) && price.trim()) {
      body.price = price.trim();
      body.currency = currency;
    }
    try {
      const r = await classifiedsApi.create(body);
      if (r.status === 'pending_payment') {
        setNotice(
          `Listing saved as a draft. Posting fee: ${(r.fee_cents / 100).toFixed(2)} ${r.currency}. Checkout is not live yet.`,
        );
        closeCreate();
      } else {
        setNotice('Listing published.');
        setShowCreate(false);
        await reload();
        if (r.uri) {
          try {
            setSelected(await classifiedsApi.detail(r.uri));
          } catch {}
        }
      }
      resetForm();
    } catch (e) {
      setFormError(e instanceof Error ? e.message : 'Failed to create listing');
    } finally {
      setSubmitting(false);
    }
  };

  const pickScope = (next: Scope) => {
    setScope(next);
    setScopeId('');
    setShowFavorites(false);
    setShowMine(false);
    setSelected(null);
  };

  const openSource = (item: SourceCategoryItem, categoryId: string) => {
    setShowFavorites(false);
    setShowMine(false);
    setSelected(null);
    if (categoryId === 'following' || categoryId === 'follows') {
      setScope('following');
      setScopeId('');
    } else if (categoryId === 'feeds') {
      setScope('feeds');
      setScopeId('');
    } else if (categoryId === 'hashtags') {
      setScope('hashtags');
      const raw = (item.source_id || '')
        .replace(/^hashtag:/, '')
        .replace(/^#/, '')
        .toLowerCase();
      setScopeId(raw.includes(':') ? raw.split(':').pop() || '' : raw);
    }
  };

  const deleteSource = async (_categoryId: string, itemId: string) => {
    try {
      await subscriptionApi.delete(itemId);
    } catch {
      // Native follows are not subscriptions — the rail refresh is the truth.
    }
    await loadSources();
  };

  const toggleFavorite = async (uri: string) => {
    const saved = favorites.has(uri);
    const next = new Set(favorites);
    if (saved) next.delete(uri);
    else next.add(uri);
    setFavorites(next);
    try {
      if (saved) await classifiedsApi.unfavorite(uri);
      else await classifiedsApi.favorite(uri);
    } catch (e) {
      setNotice(e instanceof Error ? e.message : 'Could not update favorite');
      setFavorites(favorites);
    }
  };

  const scopeHint =
    scope !== 'home' && (showMine || showFavorites)
      ? null
      : scope === 'following'
        ? 'Listings from people you follow.'
        : scope === 'feeds'
          ? 'Listings arriving from connected marketplace feeds.'
          : scope === 'hashtags'
            ? scopeId
              ? `Listings tagged #${scopeId}.`
              : 'Listings matching the hashtags you follow.'
            : null;

  return (
    <div className="feed-layout">
      <div className="feed-main" style={{ flex: 1, minWidth: 0, display: 'flex', flexDirection: 'column', minHeight: 0, overflow: 'hidden' }}>
        {/* Same tab strip as the feed: Home / Following / Feeds / Hashtags. */}
        <div className="feed-tabstrip">
          {SCOPE_TABS.map((tab) => (
            <button
              key={tab.id}
              className={`btn feed-tab${scope === tab.id && !showFavorites && !showMine ? ' active' : ''}`}
              onClick={() => pickScope(tab.id)}
            >
              {tab.icon} {tab.label}
            </button>
          ))}
          {showFavorites && <button className="btn feed-tab active">★ Saved</button>}
          {showMine && <button className="btn feed-tab active">👤 Mine</button>}
        </div>

        {/* Two flex rows: search + saved/mine toggles + the accent create
            button on row 1; category/type/sort selects and the map/list
            toggle on row 2. */}
        <div
          className="feed-actionbar"
          style={{ display: 'flex', alignItems: 'center', gap: 10, padding: '2px 0 8px', flexWrap: 'wrap' }}
        >
          <div
            style={{ display: 'flex', alignItems: 'center', gap: 10, flex: '1 1 100%' }}
          >
            <input
              className="input-field"
              type="search"
              placeholder="Search listings…"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              style={{ flex: 1, minWidth: 140, padding: '6px 10px' }}
            />
            <button
              className={showFavorites ? 'btn active' : 'btn'}
              onClick={() => {
                setShowFavorites((v) => !v);
                setShowMine(false);
                setSelected(null);
              }}
              title="Saved listings"
            >
              ★ Saved
            </button>
            <button
              className={showMine ? 'btn active' : 'btn'}
              onClick={() => {
                setShowMine((v) => !v);
                setShowFavorites(false);
                setSelected(null);
              }}
              title="Your listings"
            >
              👤 Mine
            </button>
            <button
              ref={createButtonRef}
              className="btn feed-compose-btn"
              style={{
                marginLeft: 'auto',
                background: 'var(--accent)',
                color: '#000',
                fontWeight: 700,
                borderRadius: 999,
                padding: '8px 16px',
                border: 'none',
                boxShadow: '0 2px 12px rgba(0,0,0,0.4)',
                cursor: 'pointer',
              }}
              onClick={() => setShowCreate(true)}
              title="New listing"
            >
              ✎ New listing
            </button>
          </div>
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              gap: 10,
              flexWrap: 'wrap',
              flex: '1 1 100%',
            }}
          >
            <select
              className="feed-sort-select"
              value={category}
              onChange={(e) => {
                setCategory(e.target.value);
                setSelected(null);
              }}
              title="Category"
            >
              <option value="">All categories</option>
              {categories.map((c) => (
                <option key={c.rkey} value={c.rkey}>
                  {categoryIcon(c.rkey)} {c.label}
                </option>
              ))}
            </select>
            <select
              className="feed-sort-select"
              value={intent}
              onChange={(e) => {
                setIntent(e.target.value);
                setSelected(null);
              }}
              title="Type"
            >
              {INTENTS.map((i) => (
                <option key={i.id} value={i.id}>{i.label}</option>
              ))}
            </select>
            <select
              className="feed-sort-select"
              value={sort}
              onChange={(e) => setSort(e.target.value)}
              title="Sort"
            >
              <option value="interests">For you</option>
              <option value="newest">Newest</option>
              <option value="price_asc">Price ↑</option>
              <option value="price_desc">Price ↓</option>
            </select>
            <MapListToggle value={view} onChange={setView} />
          </div>
        </div>

        {notice && <p className="listing-notice">{notice}</p>}
        {scopeHint && <p className="listing-scope-hint">{scopeHint}</p>}

        <div className="feed-column">
          <div className="feed-column-scroll">
            {selected ? (
              <div className="post-list">
                <article className="post-card listing-detail-card" style={{ position: 'relative' }}>
                  {selected.nsfw && !revealedNsfw.has(selected.uri) && (
                    <button
                      className="nsfw-reveal"
                      onClick={(e) => {
                        e.stopPropagation();
                        setRevealedNsfw((prev) => new Set(prev).add(selected.uri));
                      }}
                      style={{
                        position: 'absolute', inset: 0, zIndex: 10, width: '100%',
                        background: 'rgba(0,0,0,0.55)', color: '#fff', border: 'none',
                        fontSize: 15, fontWeight: 700, cursor: 'pointer',
                      }}
                    >
                      ⚠️ NSFW — click to reveal
                    </button>
                  )}
                  <div className="post-header">
                    <button
                      className="btn"
                      onClick={() => setSelected(null)}
                      style={{ marginRight: 4 }}
                    >
                      ← Back
                    </button>
                    <div className="post-avatar" aria-hidden>
                      <span className="post-avatar-fallback">{categoryIcon(selected.category)}</span>
                    </div>
                    <div
                      className="post-author-info post-author-clickable"
                      onClick={(e) => openSellerProfile(e, selected)}
                      style={{ cursor: 'pointer' }}
                    >
                      <span className="post-author-name">{selected.author}</span>
                      <span className="post-author-handle">
                        {categoryLabel(categories, selected.category)} · {intentLabel(selected.intent)}
                      </span>
                    </div>
                    <span className="post-time">{timeAgo(selected.created_at)}</span>
                  </div>
                  <div
                    className="post-body"
                    style={{ filter: selected.nsfw && !revealedNsfw.has(selected.uri) ? 'blur(22px)' : 'none' }}
                  >
                    <div className="post-body-inner">
                      <h2 className="listing-detail-title">
                        {selected.title}
                        {selected.nsfw && <span className="post-action-chip"> NSFW</span>}
                      </h2>
                      <div className="listing-facts">
                        {selected.price && (
                          <span className="listing-price">
                            {selected.price}
                            {selected.currency ? ` ${selected.currency}` : ''}
                          </span>
                        )}
                        {selected.location_text && <span>📍 {selected.location_text}</span>}
                        <span>Status: {selected.status}</span>
                      </div>
                      {selected.images.length > 0 && (
                        <div className={`listing-gallery${selected.images.length === 1 ? ' listing-gallery-single' : ''}`}>
                          {selected.images.map((url) => (
                            <a
                              key={url}
                              href={mediaSrc(url)}
                              target="_blank"
                              rel="noreferrer"
                              onClick={(e) => e.stopPropagation()}
                            >
                              <img src={mediaSrc(url)} alt="" loading="lazy" />
                            </a>
                          ))}
                        </div>
                      )}
                      {selected.description && <p className="listing-desc">{selected.description}</p>}
                      {selected.tags.length > 0 && (
                        <div className="listing-facts">
                          {selected.tags.map((tag) => (
                            <span key={tag} className="listing-tag">#{tag}</span>
                          ))}
                        </div>
                      )}
                    </div>
                  </div>
                  {showMine && (
                    <div className="post-actions" style={{ flexWrap: 'wrap' }}>
                      <button
                        className="action-btn"
                        onClick={async () => {
                          try {
                            const updated = await classifiedsApi.setStatus(selected.uri, 'sold');
                            setSelected(updated);
                            setNotice('Marked sold.');
                            await reload();
                          } catch (e) {
                            setNotice(e instanceof Error ? e.message : 'Could not update status');
                          }
                        }}
                      >
                        Mark sold
                      </button>
                      <button
                        className="action-btn"
                        onClick={async () => {
                          try {
                            const updated = await classifiedsApi.setStatus(selected.uri, 'withdrawn');
                            setSelected(updated);
                            setNotice('Withdrawn.');
                            await reload();
                          } catch (e) {
                            setNotice(e instanceof Error ? e.message : 'Could not update status');
                          }
                        }}
                      >
                        Withdraw
                      </button>
                      <button
                        className="action-btn"
                        onClick={async () => {
                          try {
                            const r = await classifiedsApi.renew(selected.uri);
                            if (r.status === 'pending_payment') {
                              setNotice(
                                `Renewal saved as a draft. Fee: ${((r.fee_cents || 0) / 100).toFixed(2)} ${r.currency || ''}. Checkout is not live yet.`,
                              );
                            } else if (r.listing) {
                              setSelected(r.listing);
                              setNotice('Listing renewed.');
                              await reload();
                            }
                          } catch (e) {
                            setNotice(e instanceof Error ? e.message : 'Could not renew');
                          }
                        }}
                      >
                        Renew
                      </button>
                      <button
                        className="action-btn"
                        onClick={async () => {
                          if (!window.confirm('Delete this listing from your repo?')) return;
                          try {
                            await classifiedsApi.remove(selected.uri);
                            setSelected(null);
                            setNotice('Listing deleted.');
                            await reload();
                          } catch (e) {
                            setNotice(e instanceof Error ? e.message : 'Could not delete');
                          }
                        }}
                      >
                        Delete
                      </button>
                    </div>
                  )}
                  <div className="post-actions">
                    <button className="action-btn" onClick={() => toggleFavorite(selected.uri)}>
                      {favorites.has(selected.uri) ? '★ Saved' : '☆ Save'}
                    </button>
                    {selected.author_url ? (
                      // AP-authored listings (Flohmarkt etc.) have no Bluesky
                      // DM path — the inquiry endpoint rejects them by design —
                      // so contact happens on the source site via the
                      // listing's canonical URL.
                      <a
                        className="action-btn"
                        href={selected.uri.startsWith('https://') ? selected.uri : selected.author_url}
                        target="_blank"
                        rel="noopener noreferrer"
                        title="Open the listing on its source site to contact the seller"
                      >
                        Contact on Flohmarkt ↗
                      </a>
                    ) : (
                      <button
                        className="action-btn"
                        onClick={async () => {
                          try {
                            await classifiedsApi.inquire(selected.uri, '');
                            setNotice('Message sent. Find it in Chat.');
                          } catch (e) {
                            setNotice(e instanceof Error ? e.message : 'Could not start the conversation');
                          }
                        }}
                      >
                        Message author
                      </button>
                    )}
                  </div>
                  <ListingComments listing={selected} onNotice={setNotice} />
                  <p className="listing-footnote">
                    {selected.author_url
                      ? 'This listing lives on its author’s federated marketplace instance.'
                      : 'This listing lives in its author’s AT Protocol repo.'}
                  </p>
                </article>
              </div>
            ) : view === 'map' ? (
              <div className="exchange-map">
                {loading && <div className="empty-feed"><h2>LOADING CLASSIFIEDS</h2></div>}
                {error && !loading && (
                  <div className="empty-feed">
                    <h2>CLASSIFIEDS UNAVAILABLE</h2>
                    <p>{error}</p>
                    <button className="btn" onClick={() => setRetryKey((k) => k + 1)}>Retry</button>
                  </div>
                )}
                {!loading && !error && mapPoints.length > 0 && (
                  <ClusteredMap
                    points={mapPoints}
                    onCardOpen={(uri) => {
                      const listing = listings.find((l) => l.uri === uri);
                      if (listing) void openDetail(listing);
                    }}
                    height="100%"
                  />
                )}
                {!loading && !error && mapPoints.length === 0 && (
                  <div className="empty-feed">
                    <h2>NO LOCATED LISTINGS</h2>
                    <p>
                      {listings.length === 0
                        ? 'No listings in this view.'
                        : 'None of the listings in this view carry coordinates.'}
                    </p>
                  </div>
                )}
                {!loading && !error && listings.length > 0 && (
                  <MapExclusionNote hidden={hiddenCount} />
                )}
              </div>
            ) : (
              <div className="post-list">
                {loading && <div className="empty-feed"><h2>LOADING CLASSIFIEDS</h2></div>}
                {error && !loading && (
                  <div className="empty-feed">
                    <h2>CLASSIFIEDS UNAVAILABLE</h2>
                    <p>{error}</p>
                    <button className="btn" onClick={() => setRetryKey((k) => k + 1)}>Retry</button>
                  </div>
                )}
                {!loading && !error && listings.length === 0 && (
                  <div className="empty-feed">
                    <h2>{query.trim() ? 'NO MATCHES' : 'NO LISTINGS YET'}</h2>
                    <p>
                      {query.trim()
                        ? `Nothing matches “${query.trim()}”. Try a broader search.`
                        : scope === 'following'
                          ? 'Nothing from the people you follow yet — follow more sources, or browse Home.'
                          : scope === 'hashtags'
                            ? 'No listings match the hashtags you follow yet.'
                            : scope === 'feeds'
                              ? 'No listings have arrived from connected marketplace feeds yet.'
                              : 'No classifieds have been posted or federated here yet. Be the first, or search for something specific.'}
                    </p>
                  </div>
                )}
                {!loading && listings.map((listing) => (
                  <ListingCard
                    key={listing.uri}
                    listing={listing}
                    categories={categories}
                    selected={false}
                    saved={favorites.has(listing.uri)}
                    revealed={revealedNsfw.has(listing.uri)}
                    onOpen={() => openDetail(listing)}
                    onToggleSave={() => toggleFavorite(listing.uri)}
                    onReveal={() => setRevealedNsfw((prev) => new Set(prev).add(listing.uri))}
                  />
                ))}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* Right column: the main feed's search + "Your sources" rail. */}
      <div className="sources-column">
        <div className="sources-search">
          <SourceSearch
            categories={sourceCategories}
            activeCategory={scope === 'home' ? undefined : scope}
            onScope={openSource}
            onDelete={deleteSource}
          />
        </div>
        <SourcesPanel
          categories={sourceCategories}
          onScope={openSource}
          onDelete={deleteSource}
        />
      </div>

      {showCreate && (
        <div
          className="modal-overlay"
          onClick={closeCreate}
          onKeyDown={(e) => {
            if (e.key === 'Escape') closeCreate();
          }}
        >
          <div
            className="modal-box"
            role="dialog"
            aria-modal="true"
            aria-label="Create listing"
            onClick={(e) => e.stopPropagation()}
          >
            <h2>New listing</h2>
            <div style={{ display: 'flex', gap: 8, marginBottom: 10 }}>
              <select
                className="input-field"
                value={newCategory}
                onChange={(e) => {
                  const rkey = e.target.value;
                  setNewCategory(rkey);
                  const cat = categories.find((c) => c.rkey === rkey);
                  if (cat && !cat.allows_offer) setNewIntent('request');
                  if (cat?.rkey === 'iso') setNewIntent('request');
                }}
                aria-label="Category"
              >
                {categories.map((c) => (
                  <option key={c.rkey} value={c.rkey}>
                    {categoryIcon(c.rkey)} {c.label}
                  </option>
                ))}
              </select>
              <select
                className="input-field"
                value={newIntent}
                onChange={(e) => setNewIntent(e.target.value as 'offer' | 'request')}
                aria-label="Intent"
              >
                <option value="offer" disabled={activeCategory?.allows_offer === false}>
                  Offering
                </option>
                <option value="request" disabled={activeCategory?.allows_request === false}>
                  Wanted / looking for
                </option>
              </select>
            </div>
            {activeCategory?.requires_fee && feeMode !== 'off' && (
              <p className="listing-notice">
                Posting fee: {(activeCategory.fee_cents / 100).toFixed(2)} {activeCategory.currency}
              </p>
            )}
            <input
              className="input-field"
              ref={titleRef}
              placeholder="Title"
              value={title}
              maxLength={200}
              onChange={(e) => setTitle(e.target.value)}
              aria-label="Title"
            />
            <textarea
              className="input-field"
              placeholder="Description"
              value={description}
              maxLength={5000}
              onChange={(e) => setDescription(e.target.value)}
              aria-label="Description"
            />
            {priceFieldApplies(activeCategory, newIntent) && (
              <div style={{ display: 'flex', gap: 8 }}>
                <input
                  className="input-field"
                  placeholder="Price (free text, e.g. $40)"
                  value={price}
                  maxLength={50}
                  onChange={(e) => setPrice(e.target.value)}
                  aria-label="Price"
                />
                <input
                  className="input-field"
                  placeholder="Currency"
                  value={currency}
                  maxLength={8}
                  onChange={(e) => setCurrency(e.target.value)}
                  aria-label="Currency"
                />
              </div>
            )}
            <input
              className="input-field"
              placeholder="Tags (comma separated)"
              value={tags}
              onChange={(e) => setTags(e.target.value)}
              aria-label="Tags"
            />
            <input
              className="input-field"
              placeholder="Location (venue or city, optional)"
              value={locationText}
              maxLength={200}
              onChange={(e) => setLocationText(e.target.value)}
              aria-label="Location"
            />
            <div className="composer-media-row">
              <label className="btn" htmlFor="listing-media-input">+ Images ({imageFiles.length}/8)</label>
              <input
                id="listing-media-input"
                type="file"
                accept="image/jpeg,image/png,image/webp,image/gif"
                multiple
                hidden
                onChange={(e) => {
                  const picked = Array.from(e.target.files || []);
                  setImageFiles((prev) => [...prev, ...picked].slice(0, 8));
                  e.target.value = '';
                }}
              />
              {imageFiles.length > 0 && (
                <div className="composer-media-preview">
                  {imageFiles.map((file, i) => (
                    <div key={`${file.name}-${i}`} className="media-thumb">
                      <img src={URL.createObjectURL(file)} alt="" />
                      <button
                        type="button"
                        className="media-remove"
                        onClick={() => setImageFiles((prev) => prev.filter((_, idx) => idx !== i))}
                      >
                        ×
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
            <label style={{ display: 'flex', gap: 8, alignItems: 'center', margin: '8px 0' }}>
              <input
                type="checkbox"
                checked={sensitive}
                onChange={(e) => setSensitive(e.target.checked)}
                aria-label="Mark as sensitive"
              />
              Mark as sensitive (NSFW)
            </label>
            {formError && <p className="listing-form-error">{formError}</p>}
            <div style={{ display: 'flex', gap: 8, justifyContent: 'flex-end' }}>
              <button className="btn" onClick={closeCreate}>Cancel</button>
              <button className="btn" onClick={submit} disabled={submitting}>
                {submitting ? 'Publishing…' : 'Publish'}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
