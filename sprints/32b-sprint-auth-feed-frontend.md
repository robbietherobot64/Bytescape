# Sprint 32b — Auth & Feed Core Fixes (Frontend)

**Target:** `frontend-executor` | **Directory:** `bytescape-frontend/`

## Background

Sprint 30 user audit revealed critical frontend gaps. Google OAuth backend exists but has no UI button. Comments/replies only expand for Lemmy posts — Bluesky and Mastodon post threads are completely inaccessible. No reshare/boost or quote-share functionality. The post FAB is at bottom-left instead of replacing the header. These fixes gate the core feed experience.

## Required Changes

### 1. Add Google OAuth button to LoginFlow

**File:** `screens/LoginFlow.tsx`

The backend at `POST /api/auth/google` (bytescape-server/src/api/auth.rs:154-251) accepts a Google ID token and signs in/up. The frontend needs a button that:
1. Loads the Google Identity Services script
2. Opens Google One Tap or sign-in popup
3. Sends the ID token to `/api/auth/google`
4. Stores the JWT token and proceeds to boot/setup phase

**Changes to `LoginFlow.tsx`:**

Add `'google'` to the `Phase` type (line 22):
```typescript
type Phase = 'boot' | 'welcome' | 'method' | 'email-login' | 'email-signup' | 'bluesky' | 'mastodon' | 'other-fediverse' | 'google' | 'setup' | 'onboarding' | 'done';
```

Add Google to `methodOptions` (after line 72):
```typescript
{ id: 'google', label: '🔴 Google', hint: 'Sign in with your Google account' },
```

Add Google handler in `handleMethodSelect` (after line 79):
```typescript
else if (id === 'google') setPhase('google');
```

Add the Google OAuth component/phase — a screen with a "Sign in with Google" button that uses `@react-oauth/google` or a direct Google OAuth flow:
```typescript
// Google OAuth phase handler
const handleGoogleAuth = async (credentialResponse: any) => {
  setLoading(true); setError('');
  try {
    const r = await api<{ token: string }>('/api/auth/google', {
      method: 'POST',
      body: JSON.stringify({ id_token: credentialResponse.credential }),
    });
    setToken(r.token);
    setIsNewUser(true);
    setPhase('setup');
  } catch (e: any) {
    setError(typeof e === 'string' ? e : e.message || 'Google sign-in failed');
  } finally { setLoading(false); }
};
```

If `@react-oauth/google` is too heavy, use a manual approach:
- `window.open('https://accounts.google.com/o/oauth2/v2/auth?...')` popup
- Listen for redirect with `postMessage`
- The backend `google_auth` handler already expects `{ id_token }`

### 2. Implement reply/comment thread expansion for all platforms

**File:** `components/PostCard.tsx`

**Current state (line 313):** `expanded && isLemmy` — comments only expand for Lemmy posts. Bluesky and Mastodon posts show `↩ {post.replies_count}` but clicking does nothing.

**Changes:**

Add a `loadComments` function for non-Lemmy posts (after the existing Lemmy one at line 122-127):
```typescript
const fetchComments = async () => {
  if (loadingComments) return;
  setLoadingComments(true);
  try {
    const token = localStorage.getItem('bytescape_token');
    const source = post.source === 'mastodon' ? 'mastodon' : post.source.startsWith('bluesky') ? 'bluesky' : post.source;
    const res = await fetch(`${API}/api/feed/comments?post_id=${encodeURIComponent(post.id)}&source=${source}`, {
      headers: { Authorization: `Bearer ${token}` },
    });
    if (res.ok) {
      const data = await res.json();
      setComments(data.comments || data);
    }
  } catch {} finally { setLoadingComments(false); }
};
```

Modify `handleExpand` (line 119-127) to work for all platforms:
```typescript
const handleExpand = async () => {
  if (expanded) { setExpanded(false); return; }
  setExpanded(true);
  if (comments !== null) return;
  // Load comments for all platforms, not just Lemmy
  await fetchComments();
};
```

Change line 313 from `expanded && isLemmy` to just `expanded`:
```typescript
{expanded && (
  <div className="post-comments" onClick={e => e.stopPropagation()}>
    <h4 className="comments-title">Comments ({post.replies_count})</h4>
    ...
  </div>
)}
```

Also remove the `isLemmy` check from `handleExpand` (lines 122-127) — it should fetch for all platforms.

**Note:** If the backend `/api/feed/comments` endpoint only supports Lemmy (check `src/api/feed.rs`), the backend executor (32a) may need to add Bluesky/Mastodon comment fetching via their APIs. The frontend should still send the request — if it returns empty, show "No comments yet" rather than nothing.

### 3. Add reshare/boost and quote share

**File:** `components/PostCard.tsx`

**Current state (line 309):** `↻ {post.shares_count}` is display-only, not clickable.

**Add reshare handler:**
```typescript
const [resharing, setResharing] = useState(false);

const handleReshare = async () => {
  if (resharing) return;
  setResharing(true);
  try {
    const token = localStorage.getItem('bytescape_token');
    const source = post.source;
    await fetch(`${API}/api/posts/repost`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` },
      body: JSON.stringify({ post_id: post.id, source, url: post.url }),
    });
  } catch {}
  finally { setResharing(false); }
};
```

**Add quote share button:**
Add a "quote share" button near the reshare button. When clicked, open `ComposerModal` (or inline text area) with the original post embedded:
```typescript
const [quoting, setQuoting] = useState(false);
// Quote post: open composer pre-filled with the original post URL
const handleQuote = () => {
  window.dispatchEvent(new CustomEvent('bytescape:quotePost', { detail: { post } }));
};
```

Replace line 309:
```typescript
<button className="action-btn" onClick={handleReshare} disabled={resharing} title="Reshare/Boost">
  ↻ <span className="action-count">{post.shares_count}</span>
</button>
{post.source !== 'local' && (
  <button className="action-btn" onClick={handleQuote} title="Quote share">
    ✎ <span className="action-count">Quote</span>
  </button>
)}
```

**Backend dependency:** Needs `POST /api/posts/repost` endpoint that calls Bluesky `com.atproto.repo.createRecord` (repost) or Mastodon `POST /api/v1/statuses/{id}/reblog`. The backend executor (32a) should add this if it doesn't exist.

### 4. Move post button to top-left replacing header

**File:** `components/FeedColumn.tsx` + `screens/FeedScreen.tsx`

**Current state:** FeedScreen.tsx has a FAB button at bottom-left (class `composer-fab`). FeedColumn.tsx has a header showing `<h1>FEED</h1>` + `<p>{headerText}</p>` + gear icon.

**Changes to `FeedColumn.tsx`** (lines 206-216): Replace the header with a Post button:
```typescript
return (
  <div className="feed-column">
    <div className="feed-column-header">
      <div className="feed-header-row">
        <button
          className="btn post-action-btn"
          onClick={() => window.dispatchEvent(new CustomEvent('bytescape:openComposer'))}
          title="Create a post"
        >
          ✚ POST
        </button>
        <button className="feed-gear-btn" onClick={onOpenInterests} title="Edit Interests">⚙</button>
      </div>
    </div>
    ...
```

**Changes to `FeedScreen.tsx`:** Remove the FAB and listen for the custom event:
```typescript
import { useState, useEffect } from 'react';

export default function FeedScreen({ onExpandChat }: Props) {
  const [composerOpen, setComposerOpen] = useState(false);

  useEffect(() => {
    const handler = () => setComposerOpen(true);
    window.addEventListener('bytescape:openComposer', handler);
    return () => window.removeEventListener('bytescape:openComposer', handler);
  }, []);

  return (
    <>
      <FeedLayout onExpandChat={onExpandChat} />
      {composerOpen && (
        <ComposerModal onClose={() => setComposerOpen(false)} onPost={handleNewPost} />
      )}
    </>
  );
}
```

Remove the `<button className="composer-fab">` entirely.

### 5. Fix media upload

**File:** `components/ComposerModal.tsx`

**Current state:** Lines 29-40 upload files via `FormData` with `fetch` to `/api/media/upload`. The `Authorization` header is sent but `Content-Type` is not set (browser auto-sets multipart boundary).

**Check/verify:**
- The `fetch` call sends `Authorization: Bearer ${token}` — verify the token is non-null
- The response is parsed as `data.url` — verify the server returns `{ url: "..." }`
- Test: add `console.error` on failure to see the actual error

If the upload fails silently, add explicit error handling:
```typescript
for (const file of mediaFiles) {
  const formData = new FormData();
  formData.append('file', file);
  const res = await fetch(`${API}/api/media/upload`, {
    method: 'POST',
    headers: { Authorization: `Bearer ${token}` },
    body: formData,
  });
  if (!res.ok) {
    const err = await res.text();
    throw new Error(`Upload failed: ${err}`);
  }
  const data = await res.json();
  mediaUrls.push(data.url);
}
```

**CSS:** Add `.post-action-btn` styling to `styles.css` — make it look like the header replacement. Style should be a prominent button in the top-left of the feed header.

## Files to Modify

| File | Change |
|------|--------|
| `screens/LoginFlow.tsx:22` | Add `'google'` phase, Google OAuth button + handler |
| `components/PostCard.tsx:119-333` | Expand comments for all platforms (not just Lemmy), add reshare/boost button, add quote share button |
| `screens/FeedScreen.tsx:1-34` | Remove FAB button, add composer event listener |
| `components/FeedColumn.tsx:206-216` | Replace header text with POST button |
| `components/ComposerModal.tsx:29-40` | Add error handling to media upload |
| `styles.css` | Add `.post-action-btn` styling |
| `package.json` | Optionally: add `@react-oauth/google` dependency for Google sign-in |

## Verification

```bash
cd bytescape-frontend
npx tsc --noEmit
```

### Manual verification:
1. Open login flow → verify Google button appears in method selection → click → Google sign-in popup → logged in
2. Find a Bluesky post in feed → click expand/↩ → verify comments/replies load
3. Find a Mastodon post in feed → click expand/↩ → verify comments/replies load
4. Click reshare (↻) on a Bluesky/Mastodon post → verify it appears as reshared/reblogged on the source platform
5. Find "+ POST" button at top-left of feed → click → composer opens → submit → post appears
6. Verify the old bottom-left FAB is gone
7. Open composer → upload an image → verify preview shows → submit → verify media appears in post

## Boundaries

- Do NOT touch backend code (Sprint 32a handles backend)
- Do NOT touch widget grid, events, or chat system
- Do NOT implement Google Takeout import (separate sprint)
- Google OAuth may need `@react-oauth/google` npm package — if so, install it but keep it simple

## Post-Sprint Handoff

Update ROADMAP.md with Sprint 32b completed. Update kanban cards BS-84 (Google OAuth), BS-85 (reshare/boost), BS-81 (comment threads), BS-87 (post button), BS-90 (media upload frontend) to Done.
