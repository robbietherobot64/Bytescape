# Sprint 10b — Frontend Agent: Following Sidebar, Feed UX & Social Polish

**Target scope:** `bytescape-frontend/` only  
**Agent role:** Frontend TypeScript/React agent  
**Estimated effort:** ~100 modified lines across 4 files  
**Pre-requisite:** Backend Sprint 10a must be deployed (for `GET /api/feed/combined` and fixed `/api/accounts/link`)  

---

## Background Context

The frontend currently has a 3-column feed layout with:

- **FeedLayout** (orchestrator): loads subscriptions + feed posts, distributes to child components
- **CategorySidebar** (column 1): expandable categories (Follows, Feeds, Hashtags, Subscriptions) with subscription chips
- **FeedColumn** (column 2): interest picker on first visit, feed posts thereafter, gear icon for re-entry
- **SocialPanel** (column 3): friends list + chat placeholder

### What's Working
- Interest picker saves selections, bootstraps subscriptions, falls back to discover feed
- TabBar with hamburger menu, tab switching
- Feed shows real content from Bluesky + Mastodon public APIs
- `bytescape_interests_configured` flag prevents re-entering picker after saving 0 interests

### What's NOT Working
1. **Following sidebar empty after linking Bluesky** — subscription rows for `category='follows'` may fail to create during linking (slow backend), or the sidebar doesn't refresh after linking
2. **Feed doesn't show linked-account timeline when interests are configured** — `loadFeed()` calls interests first but the backend `interest_feed` does merge; the issue is that when the user has both interests AND a linked account, they only see interest content
3. **Interest picker shown on every visit for returning users with 0 interests + linked accounts** — the `bytescape_interests_configured` flag is only set when the user explicitly clicks SAVE. If they navigate away without clicking SAVE, the picker reappears on next visit — even if they have linked accounts with content. The feed should detect linked accounts and skip the picker.
4. **SocialPanel friends have no avatars** — `MutualFriend.avatar` exists in the type but is never populated (backend issue, but frontend should display it when available)
5. **Account card stats layout** — stats overflow/unlink button mangled. CSS fix described below has not been applied.
6. **Mastodon linking via OAuth fails silently** — app registration fails on restrictive instances → error caught in AccountsScreen but no OAuth redirect happens. Frontend falls through to feed with no error visible. Should offer credential-based linking as an alternative (see Sprint 10a).

---

## Required Changes

### 1. Reload subscriptions after account linking

**File:** `bytescape-frontend/src/components/Settings.tsx` (find the account linking UI)

**Problem:** When a user links a Bluesky account (via the Linked Accounts settings screen), the backend creates subscription rows for `category='follows'`. But the sidebar (`FeedLayout.tsx`) only loads subscriptions on mount via `loadSubscriptions()`. If the linking happens on a different screen, the sidebar never sees the new subscriptions.

**Solution:** After a successful `accountApi.linkWithCredentials()` call in the settings/accounts screen, dispatch a custom DOM event `bytescape:accountLinked` that `FeedLayout` listens for and triggers `loadSubscriptions()`.

**In FeedLayout.tsx**, add:
```typescript
useEffect(() => {
  const handler = () => loadSubscriptions();
  window.addEventListener('bytescape:accountLinked', handler);
  return () => window.removeEventListener('bytescape:accountLinked', handler);
}, [loadSubscriptions]);
```

**In the accounts linking component**, after successful link:
```typescript
window.dispatchEvent(new CustomEvent('bytescape:accountLinked'));
```

**If no Settings component exists yet** (the user may be linking from the TabBar dropdown), add a simple Linked Accounts screen or ensure the hamburger menu's "Accounts" menu item navigates to a screen that includes this event dispatch.

### 2. Update FeedLayout to use combined feed endpoint

**File:** `bytescape-frontend/src/components/FeedLayout.tsx`

**Current `loadFeed` flow** (lines 42-88):
```
if savedIds.length > 0:
  feedApi.interests(savedIds)
  → if 0 items: feedApi.discover()
else:
  feedApi.aggregated()
  → if 0 items: feedApi.discover()
```

**Problem:** When user has interests AND a linked Bluesky account, `feedApi.interests()` only returns interest-based public content. The linked-account timeline is only mixed in by the backend `interest_feed` endpoint (section 4), but the frontend has no way to know.

**Solution:** Replace with a single call to the new `GET /api/feed/combined` endpoint:

```typescript
const loadFeed = useCallback(async () => {
  setLoading(true);
  setError('');
  try {
    const savedIds = loadSavedInterests();
    // Use combined endpoint — merges interest content + linked-account timelines
    const result = await feedApi.combined(savedIds);
    if (result.items.length > 0) {
      setPosts(result.items);
      setFeedMode('combined');
    } else {
      const discover = await feedApi.discover();
      setPosts(discover.items);
      setFeedMode('discover');
    }
  } catch (e: any) {
    setError(e.message || 'Failed to load feed');
    setPosts([]);
  } finally {
    setLoading(false);
  }
}, []);
```

### 3. Add `combined` feed API function

**File:** `bytescape-frontend/src/utils/api.ts`

Add to the `feedApi` object:
```typescript
combined: (interestIds: string[]) =>
  api<FeedResponse>(
    interestIds.length > 0
      ? `/api/feed/combined?ids=${interestIds.map(encodeURIComponent).join(',')}`
      : '/api/feed/combined'
  ),
```

### 4. Handle `FeedMode` type update

**File:** `bytescape-frontend/src/components/FeedColumn.tsx`

**Current:** `feedMode: 'aggregated' | 'discover' | 'interests'`

**New:** Add `'combined'`:
```typescript
feedMode: 'aggregated' | 'discover' | 'interests' | 'combined';
```

Update the header text (line 186-190):
```typescript
const headerText = feedMode === 'discover'
  ? 'Discover — trending across the network'
  : feedMode === 'interests'
  ? 'Your interest feed'
  : feedMode === 'combined'
  ? 'Your unified feed'
  : 'Your unified timeline';
```

Also update the `Props` interface in `FeedColumn.tsx` to accept the new feed mode.

### 5. "No content" empty state for linked-account-only users

**File:** `bytescape-frontend/src/components/FeedColumn.tsx`, `bytescape-frontend/src/components/FeedLayout.tsx`

**Current state** (FeedColumn.tsx:163-184): When `posts.length === 0` and configure mode is done, shows:
```
NO CONTENT YET — Content matching your interests will appear here...
```

**Problem:** If user has 0 interests but a linked Bluesky account, they see this empty state.

**Fix applied in code** — FeedLayout now:
1. Imports `accountApi` and fetches `accountApi.list()` on mount
2. Passes `hasLinkedAccounts` boolean to FeedColumn
3. FeedColumn uses `posts.length === 0` guard: `showInterestsPicker = viewMode === 'interests' || (!configured && !hasLinkedAccounts && posts.length === 0)`
4. Even if `accountApi.list()` is slow, once posts are loaded they take priority over the picker

**Critical:** The `posts.length === 0` guard prevents a flash-of-picker when `accountApi.list()` hasn't resolved yet but the feed has already loaded. A brand new user with discover feed content will see the feed directly (gear icon to pick interests). A brand new user with zero content from any source will see the picker.

**In FeedColumn.tsx**, use it to control the picker AND the empty state:
```typescript
// Skip interest picker entirely if user has linked accounts (they have content)
const showInterestsPicker = (viewMode === 'interests' || !configured) && !hasLinkedAccounts;
```

This prevents the interest picker from appearing when a returning user with linked accounts and 0 interests loads the page. The feed will show their linked-account timeline content instead.

### 6. Show avatars in SocialPanel

**File:** `bytescape-frontend/src/components/SocialPanel.tsx`

**Current** (line 54-59):
```typescript
friends.map((f, i) => (
  <div key={f.handle} className="friend-item">
    <span className={`friend-status ${statusIndicator(i)}`} />
    <span className="friend-handle">{f.display_name || f.handle}</span>
  </div>
))
```

**Add avatar display** when `f.avatar` is present:
```typescript
friends.map((f, i) => (
  <div key={f.handle} className="friend-item">
    {f.avatar ? (
      <img src={f.avatar} alt="" className="friend-avatar" />
    ) : (
      <span className={`friend-status ${statusIndicator(i)}`} />
    )}
    <span className="friend-handle">{f.display_name || f.handle}</span>
  </div>
))
```

**Add CSS** in `bytescape-frontend/src/styles.css`:
```css
.friend-avatar {
  width: 24px;
  height: 24px;
  border-radius: 50%;
  object-fit: cover;
  flex-shrink: 0;
}
```

### 7. Account card stats layout fix

**File:** `bytescape-frontend/src/styles.css`, `bytescape-frontend/src/screens/AccountsScreen.tsx`

**Current state** (AccountsScreen.tsx:118-144): Each account card is structured as:
```html
<div class="account-card">
  <div class="account-card-top">    ← flex row: [provider badge] [info] [UNLINK btn]
  <div class="account-card-stats">  ← flex row: [Posts: N] [Following: N] [Followers: N]
</div>
```

**User feedback:** "The stats are still wonky, showing up overflowing to the right of the box and the unlink button is also showing up weird."

**Problem:** `.account-card` has no explicit `flex-direction: column`, and the stat elements may overflow when numbers are large. The unlink button in `.account-card-top` uses `flexShrink: 0` but the `.account-info` (flex: 1) may compress too much with long usernames + dates.

**Fix applied in code** (styles.css): `.account-card` now has `display: flex; flex-direction: column`. `.account-card-top` has `gap: 12px; min-width: 0`. `.account-card-stats` has `flex-wrap: wrap; border-top: 1px solid var(--border-dim); gap: 16px`.

---

## Files to Modify

| File | Changes |
|------|---------|
| `bytescape-frontend/src/components/FeedLayout.tsx` | Listen for `bytescape:accountLinked` → reload subscriptions; replace feed loading with `feedApi.combined()`; pass `hasLinkedAccounts` to FeedColumn (derived from `accountApi.list()` not subscriptions, which don't exist until picker saves) |
| `bytescape-frontend/src/components/FeedColumn.tsx` | Add `'combined'` to `FeedMode` union type; update header text and empty-state message; accept `hasLinkedAccounts` prop; use it to skip interest picker for linked-account users |
| `bytescape-frontend/src/components/SocialPanel.tsx` | Show avatar when available in friend items |
| `bytescape-frontend/src/screens/AccountsScreen.tsx` | Dispatch `bytescape:accountLinked` after successful link (already done ✅); add Mastodon credential-based linking option alongside OAuth (see Sprint 10a) |
| `bytescape-frontend/src/utils/api.ts` | Add `feedApi.combined()` function |
| `bytescape-frontend/src/styles.css` | Add `.friend-avatar` styles; fix `.account-card` with flex-direction column; fix `.account-card-stats` with flex-wrap and border-top |

---

## Verification

1. `npm run build` (or `npx tsc --noEmit`) must pass with zero errors
2. Manual test sequence:
   - Login → see feed (interest or discover content)
   - Link Bluesky account in Settings → sidebar "Following" section appears with subscriptions
   - Returning user with linked accounts + 0 interests → feed shows timeline posts, no interest picker
   - Configure 0 interests → click SAVE → no re-ask on next visit
   - Configure interests + link Bluesky → feed shows mixed content
   - SocialPanel shows friend avatars when available
   - Account card stats display in clean horizontal row (no overflow, unlink button properly placed)

---

## Boundaries / What to NOT Do

- **Do not** modify any Rust/backend files
- **Do not** refactor the layout structure (keep 3-column CSS Grid)
- **Do not** add new npm dependencies
- **Do not** modify the interest categories or interest source mappings
- **Do not** implement OAuth flows
- **Do not** build the post composer, chat, or other future features
- **Do not** create new React components unless absolutely necessary (prefer editing existing ones)

---

## Post-Sprint Handoff

After completion, update ROADMAP.md "Done" section with:
- Following sidebar populates from linked Bluesky account subscriptions (triggered by `bytescape:accountLinked` event)
- Feed uses combined endpoint (interest content + linked-account timeline merged)
- Returning users with linked accounts + 0 interests skip interest picker (checked via `accountApi.list()`)
- SocialPanel displays friend avatars when available
- Account card stats layout fixed (flex column, no overflow of stats/unlink button)
- Mastodon credential-based linking offered alongside OAuth in AccountsScreen
