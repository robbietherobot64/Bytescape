# Sprint 30b — RSS Feed UI & Profile Archive Filtering Frontend

**Target scope:** `bytescape-frontend/` (frontend-executor)

**Background context:**

The backend (Sprint 30a) is adding:
1. An RSS feed category to subscriptions with a new `rss` source type
2. A feed endpoint at `/api/rss/feed` that returns RSS feed items as `FeedPost` with `source="rss"`
3. Profile feed endpoint now supports `source=` and `date_from=` / `date_to=` query params
4. Google Takeout imported posts appear in profile feed with `source="google"` and `is_imported=true`

The frontend must:
- Display RSS subscriptions in the sidebar under a new "RSS" category
- Fetch RSS feed items from `/api/rss/feed` when RSS filters are active
- Add source and date filtering to the Posts widget on profiles
- Support uploading Google Takeout ZIP archives from the Accounts screen

Current state:
- `FeedLayout.tsx` (lines 136-185) renders four fixed sidebar categories: `follows`, `feeds`, `hashtags`, `subscriptions`
- `WidgetNavigation.tsx` shows only two tabs: `wall` and `posts`
- `WidgetPosts.tsx` loads posts via `profileApi.feed(username, 20, off)` with no filtering
- `AccountsScreen.tsx` currently only supports Bluesky and Fediverse linking
- `api.ts` does not have RSS or import API helpers

---

## Required changes

### 1. Add RSS and Import API types + helpers

**File:** `bytescape-frontend/src/utils/api.ts`

Add types:
```typescript
export interface RssSubscription {
  id: string;
  source: string;
  source_id: string;
  label: string;
  icon: string;
  category: 'rss';
  enabled: boolean;
  url: string;
  lastFetchedAt?: string;
  fetchError?: string;
}

export interface ImportSession {
  id: string;
  source: string;
  status: string;
  totalPosts: number;
  importedPosts: number;
  totalMedia: number;
  importedMedia: number;
  errorMessage?: string;
  startedAt?: string;
  completedAt?: string;
}
```

Add API modules:
```typescript
// ── RSS API ──
export const rssApi = {
  list: () => api<RssSubscription[]>('/api/rss/subscriptions'),
  create: (url: string, label?: string) =>
    api<RssSubscription>('/api/rss/subscriptions', {
      method: 'POST',
      body: JSON.stringify({ url, label }),
    }),
  delete: (id: string) => apiRaw(`/api/rss/subscriptions/${id}`, { method: 'DELETE' }),
  feed: () => api<FeedResponse>('/api/rss/feed'),
};

// ── Import API ──
export const importApi = {
  googleUpload: async (file: File) => {
    const fd = new FormData();
    fd.append('file', file);
    const res = await apiRaw('/api/import/google', { method: 'POST', body: fd });
    if (!res.ok) {
      const msg = await res.text();
      throw new Error(msg);
    }
    return res.json() as Promise<{ imported: number; session_id: string; errors: string[] }>;
  },
};
```

### 2. Update `FeedLayout.tsx` — add RSS category + fetch RSS feed when active

**File:** `bytescape-frontend/src/components/FeedLayout.tsx`

#### 2a. Add `rssSubscriptions` state + loading
```typescript
const [rssSubscriptions, setRssSubscriptions] = useState<RssSubscription[]>([]);
```

#### 2b. Load RSS subscriptions alongside regular subscriptions
Inside `loadSubscriptions`, also call `rssApi.list()` and merge into `subscriptions` (or keep separate if needed). Since the backend will return `category='rss'`, `subscriptionApi.list()` already includes them. But we need to make sure `FeedLayout` displays them.

#### 2c. Add RSS category to the sidebar
Add after `subscriptions`:
```typescript
{
  id: 'rss',
  label: 'RSS Feeds',
  icon: '📰',
  expanded: !!expandedCats['rss'],
  enabled: true,
  items: subscriptions.filter(s => s.category === 'rss').map(s => ({
    id: s.id,
    label: s.label,
    enabled: s.enabled,
  })),
},
```

#### 2d. Handle RSS feed aggregation
If the feed is in RSS mode (user clicked an RSS subscription or the RSS category header):
```typescript
// When activeFilters includes rss items, fetch from /api/rss/feed instead of combined
const loadRssFeed = useCallback(async () => {
  setLoading(true);
  try {
    const result = await rssApi.feed();
    setPosts(result.items);
    setFeedMode('rss');
  } catch (e: any) {
    setError(e.message || 'Failed to load RSS feed');
  } finally {
    setLoading(false);
  }
}, []);
```

In `loadFeed`, check if any RSS subscriptions are active. If yes, call `loadRssFeed()` instead of the standard combined flow.

#### 2e. Subscription state management
Persist active filters in localStorage so RSS categories stay toggled across reloads.

### 3. Update `CategorySidebar.tsx` — add RSS category icon + toggle

No structural changes needed if it's already dynamically built from the `categories` prop in `FeedLayout.tsx`. Just verify the new 'rss' category renders correctly with the same chip style.

**File:** `bytescape-frontend/src/components/CategorySidebar.tsx`

The X button on chips currently has `onClick={e => { e.stopPropagation(); }}` with no delete action. Wire it up to actually delete subscriptions:
```typescript
onDelete?: (categoryId: string, itemId: string) => void;
```

Update the chip X button:
```typescript
<span className="chip-x" onClick={e => { e.stopPropagation(); onDelete?.(cat.id, item.id); }}>×</span>
```

### 4. Update `WidgetNavigation.tsx` — add Posts filtering bar

**File:** `bytescape-frontend/src/components/profile/widgets/WidgetNavigation.tsx`

Add state:
```typescript
const [postFilter, setPostFilter] = useState<{ source?: string; dateFrom?: string; dateTo?: string }>({});
```

Add filter bar above the Posts tab:
```typescript
{activeTab === 'posts' && (
  <div className="profile-posts-filter" style={{ display: 'flex', gap: 8, padding: '8px 12px', borderBottom: '1px solid var(--border-color)', flexWrap: 'wrap' }}>
    <select
      value={postFilter.source || ''}
      onChange={e => { setPostFilter(prev => ({ ...prev, source: e.target.value || undefined })); loadPosts(true); }}
      style={{ background: 'var(--bg-tertiary)', color: 'var(--text-primary)', border: '1px solid var(--border-color)', padding: '4px 8px', borderRadius: 4, fontFamily: 'var(--font-retro)', fontSize: 13 }}
    >
      <option value="">All Sources</option>
      <option value="bytescape">Bytescape</option>
      <option value="bluesky">Bluesky</option>
      <option value="mastodon">Mastodon</option>
      <option value="google">Google</option>
      <option value="rss">RSS</option>
    </select>
    <input
      type="date"
      value={postFilter.dateFrom || ''}
      onChange={e => { setPostFilter(prev => ({ ...prev, dateFrom: e.target.value || undefined })); loadPosts(true); }}
      placeholder="From"
      style={{ background: 'var(--bg-tertiary)', color: 'var(--text-primary)', border: '1px solid var(--border-color)', padding: '4px 8px', borderRadius: 4, fontFamily: 'var(--font-retro)', fontSize: 13 }}
    />
    <input
      type="date"
      value={postFilter.dateTo || ''}
      onChange={e => { setPostFilter(prev => ({ ...prev, dateTo: e.target.value || undefined })); loadPosts(true); }}
      placeholder="To"
      style={{ background: 'var(--bg-tertiary)', color: 'var(--text-primary)', border: '1px solid var(--border-color)', padding: '4px 8px', borderRadius: 4, fontFamily: 'var(--font-retro)', fontSize: 13 }}
    />
    {(postFilter.source || postFilter.dateFrom || postFilter.dateTo) && (
      <button className="btn" style={{ fontSize: 12, padding: '4px 12px' }} onClick={() => { setPostFilter({}); loadPosts(true); }}>
        Clear filters
      </button>
    )}
  </div>
)}
```

### 5. Update `WidgetNavigation.tsx` — pass filters into loadPosts

Pass `postFilter` as dependency to `loadPosts` and update the `profileApi.feed` call:
```typescript
const loadPosts = useCallback(async (reset = false) => {
  const off = reset ? 0 : feedOffset;
  setFeedLoading(true);
  try {
    const sourceParam = postFilter.source ? `&source=${encodeURIComponent(postFilter.source)}` : '';
    const dateFromParam = postFilter.dateFrom ? `&date_from=${encodeURIComponent(postFilter.dateFrom)}` : '';
    const dateToParam = postFilter.dateTo ? `&date_to=${encodeURIComponent(postFilter.dateTo)}` : '';
    const data = await api<FeedResponse>(
      `/api/profile/${encodeURIComponent(profile.username)}/feed?limit=20&offset=${off}${sourceParam}${dateFromParam}${dateToParam}`
    );
    if (reset) {
      setFeedPosts(data.items);
      setFeedOffset(data.items.length);
    } else {
      setFeedPosts(prev => [...prev, ...data.items]);
      setFeedOffset(prev => prev + data.items.length);
    }
    setFeedHasMore(data.has_more);
  } catch {
    setFeedHasMore(false);
  } finally {
    setFeedLoading(false);
  }
}, [profile.username, feedOffset, postFilter.source, postFilter.dateFrom, postFilter.dateTo]);
```

Note: This bypasses `profileApi.feed` and uses `api<FeedResponse>()` directly, or extend `profileApi.feed` in `api.ts` to accept these query params. Better: extend `profileApi.feed`.

### 6. Extend `profileApi.feed` with filter params

**File:** `bytescape-frontend/src/utils/api.ts`

```typescript
feed: (username: string, limit = 20, offset = 0, filters?: { source?: string; dateFrom?: string; dateTo?: string }) => {
  let url = `/api/profile/${encodeURIComponent(username)}/feed?limit=${limit}&offset=${offset}`;
  if (filters?.source) url += `&source=${encodeURIComponent(filters.source)}`;
  if (filters?.dateFrom) url += `&date_from=${encodeURIComponent(filters.dateFrom)}`;
  if (filters?.dateTo) url += `&date_to=${encodeURIComponent(filters.dateTo)}`;
  return api<FeedResponse>(url);
},
```

Then `WidgetNavigation.tsx` calls `profileApi.feed(profile.username, 20, off, postFilter)`.

### 7. Update `AccountsScreen.tsx` — add Google Takeout import section

**File:** `bytescape-frontend/src/screens/AccountsScreen.tsx`

Add a new section after the linked accounts list:
```typescript
const [importFile, setImportFile] = useState<File | null>(null);
const [importing, setImporting] = useState(false);
const [importResult, setImportResult] = useState<{ imported: number; errors: string[] } | null>(null);

const handleGoogleImport = async () => {
  if (!importFile) return;
  setImporting(true);
  try {
    const result = await importApi.googleUpload(importFile);
    setImportResult(result);
    setImportFile(null);
  } catch (e: any) {
    setFormError(e.message || 'Import failed');
  } finally {
    setImporting(false);
  }
};
```

Render a card:
```typescript
<div className="account-card" style={{ marginTop: 24 }}>
  <div className="account-card-header">
    <span className="account-card-icon">📦</span>
    <div>
      <div className="account-card-name">Import Archive</div>
      <div className="account-card-handle">Google Takeout</div>
    </div>
  </div>
  <div className="account-card-body">
    <p>Upload your Google Takeout ZIP to import posts, photos, and activity.</p>
    <input
      type="file"
      accept=".zip"
      onChange={e => setImportFile(e.target.files?.[0] || null)}
      style={{ marginBottom: 8 }}
    />
    {importFile && (
      <div style={{ fontSize: 12, color: 'var(--text-muted)', marginBottom: 8 }}>
        Selected: {importFile.name} ({(importFile.size / 1024 / 1024).toFixed(1)} MB)
      </div>
    )}
    <button
      className="btn btn-primary"
      onClick={handleGoogleImport}
      disabled={!importFile || importing}
    >
      {importing ? 'Importing...' : 'Import Google Takeout'}
    </button>
    {importResult && (
      <div style={{ marginTop: 8, color: '#4caf50', fontSize: 13 }}>
        ✅ Imported {importResult.imported} posts
        {importResult.errors.length > 0 && (
          <div style={{ color: '#ff9800', fontSize: 12, marginTop: 4 }}>
            ⚠️ {importResult.errors.length} errors
          </div>
        )}
      </div>
    )}
  </div>
</div>
```

### 8. RSS feed subscription management UI

Add a simple "Add RSS Feed" form in the AccountsScreen or a new modal accessible from the Feed hamburger menu.

For simplicity, add it to `AccountsScreen.tsx` in a new card:
```typescript
const [rssUrl, setRssUrl] = useState('');

const handleAddRss = async () => {
  if (!rssUrl) return;
  setSubmitting(true);
  try {
    await rssApi.create(rssUrl);
    setRssUrl('');
    setFormSuccess('RSS feed added');
    window.dispatchEvent(new CustomEvent('bytescape:refreshFeed'));
  } catch (e: any) {
    setFormError(e.message || 'Failed to add RSS feed');
  } finally {
    setSubmitting(false);
  }
};
```

### 9. Update `FeedColumn.tsx` — support `feedMode === 'rss'`

**File:** `bytescape-frontend/src/components/FeedColumn.tsx`

Accept `feedMode` with type `'aggregated' | 'discover' | 'interests' | 'combined' | 'rss'`.

Update empty messages:
```typescript
const emptyMsg = feedMode === 'rss'
  ? 'No RSS items yet. Add RSS feeds from Accounts.'
  : feedMode === 'combined'
  ? ...
```

Update header text:
```typescript
const headerText = feedMode === 'rss'
  ? 'RSS FEED'
  : feedMode === 'discover'
  ...
```

### 10. CSS polish

Ensure filter bar elements (`<select>`, `<input type="date">`) render legibly in all themes (default, dark, synthwave, forest, ocean, terminal, GeoCities, Aero).

In `src/index.css` (or relevant CSS file):
```css
.profile-posts-filter input,
.profile-posts-filter select {
  font-family: var(--font-retro);
  font-size: 13px;
  background: var(--bg-tertiary);
  color: var(--text-primary);
  border: 1px solid var(--border-color);
}
```

---

## Files to modify

| File | Description |
|------|-------------|
| `src/utils/api.ts` | Add RSS types, RSS api, Import api, extend `profileApi.feed` |
| `src/components/FeedLayout.tsx` | Add RSS category, fetch RSS feed |
| `src/components/CategorySidebar.tsx` | Wire up chip X button for delete |
| `src/components/FeedColumn.tsx` | Support `feedMode='rss'`, empty messages |
| `src/components/profile/widgets/WidgetNavigation.tsx` | Add filter bar, pass filters to feed loader |
| `src/components/profile/ProfilePosts.tsx` | Ensure it handles filtered posts correctly (no changes needed if it already maps props) |
| `src/screens/AccountsScreen.tsx` | Add Google Takeout import UI, Add RSS feed UI |
| `src/App.css` or `src/index.css` | Filter bar CSS |

## Verification

1. `npm run build` → zero errors
2. Open Accounts screen → see "Import Archive" card with Google Takeout upload
3. Select a ZIP → click Import → shows result
4. Add RSS feed URL in Accounts → success toast → sidebar shows new "RSS Feeds" category
5. Click "RSS Feeds" category header → FeedColumn loads RSS posts
6. Go to own Profile → Posts tab → see filter bar with Source dropdown + date pickers
7. Select `source="google"` → only imported Google posts visible
8. Select `source="rss"` → only RSS posts visible
9. Select date range → only posts within range visible
10. Clear filters → all posts visible again

## Boundaries

- Do NOT modify any backend code (assuming Sprint 30a already provided the endpoints).
- Do NOT add OAuth/API integration for X/Instagram/Facebook (out of scope).
- Do NOT implement cross-platform reply (out of scope per user request).
- Do NOT persist post filters to localStorage/profile (they can be transient per session).
- RSS delete from sidebar should call `DELETE /api/rss/subscriptions/{id}`, but if that endpoint is not available, just hide it from local state.
- Do NOT attempt to preview ZIP contents before upload (just upload and let backend validate).

## Post-sprint handoff

After Sprint 30b completes successfully, ROADMAP.md should be updated to mark:
- RSS feed UI as done
- Profile archive filtering as done
- Google Takeout import UI as done

User feedback document at `sprints/user-feedback.md` should list:
1. RSS feed subscription (add, view, delete)
2. Google Takeout import
3. Profile post filtering by source and date range

Then present feedback form and wait for user sign-off before starting Sprint 31.
