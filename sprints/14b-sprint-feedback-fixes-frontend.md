# Sprint 14b — Frontend: Bug Fixes from User Feedback

**Target:** `bytescape-frontend/` (frontend-executor)

---

## Target Scope

Fix frontend bugs surfaced in user feedback: Lemmy post formatting (title at top, community chip), post action buttons non-functional, YouTube Music embed detection, success notification for credential-based linking, redirect URL port.

---

## Required Changes

### 1. Lemmy post formatting — title at top, community chip at top right

**File:** `src/components/PostCard.tsx`

When `post.source` starts with `"lemmy"`, render a different header:
- Title as a bold line at the very top
- Community name as a clickable chip at top right — opens community URL in new browser tab
- Author name below the community chip

The Lemmy post `content` field is already formatted as:
```
{title}
c/{community_name} · @{username}
{body}
```

Replace the standard header for Lemmy posts:

```tsx
{post.source.startsWith('lemmy') ? (
  <div className="post-header-lemmy">
    <div className="lemmy-title">{/* extract title from first line of content */}</div>
    <div className="lemmy-meta">
      <a className="lemmy-community-chip" 
         href={`https://lemmy.zip/c/${communityName}`}
         target="_blank" rel="noopener noreferrer">
        c/{communityName}
      </a>
      <span className="post-author-name">@{post.author.handle}</span>
      <span className="post-time">{time}</span>
    </div>
  </div>
) : (
  /* existing post-header */
)}
```

To extract title and community name from the content, parse the first two lines:
```tsx
const lines = post.content.split('\n');
const lemmyTitle = lines[0] || '';
const lemmyMetaLine = lines[1] || ''; // "c/{name} · @{username}"
const communityName = lemmyMetaLine.match(/c\/(\S+)/)?.[1] || '';
const username = lemmyMetaLine.match(/@(\S+)/)?.[1] || '';
const bodyOnly = lines.slice(2).join('\n');
```

### 2. Post action buttons — hide or disable non-functional ones

**File:** `src/components/PostCard.tsx`

The like/share/reply buttons are static spans. Until we have backend endpoints for these actions, render them as disabled/inert:

```tsx
<div className="post-actions">
  <span className="post-action disabled" title="Coming soon">♡ {post.likes_count}</span>
  <span className="post-action disabled" title="Coming soon">↻ {post.shares_count}</span>
  <span className="post-action disabled" title="Coming soon">↩ {post.replies_count}</span>
</div>
```

Or just show the counts without making them look clickable:

```tsx
<div className="post-actions">
  <span className="post-action-count">♡ {post.likes_count}</span>
  <span className="post-action-count">↻ {post.shares_count}</span>
  <span className="post-action-count">↩ {post.replies_count}</span>
</div>
```

Add CSS for `.post-action-count` as non-interactive styled counters.

### 3. YouTube Music embed detection

**File:** `src/components/PostCard.tsx`

Currently `isYouTubeUrl` checks for `youtube.com` or `youtu.be`. YouTube Music URLs use `music.youtube.com`. Add that:

```tsx
function isYouTubeUrl(url: string): boolean {
  return /youtube\.com|youtu\.be|music\.youtube\.com/.test(url);
}
```

Also update `extractYouTubeId` to handle music.youtube.com URLs:
```tsx
function extractYouTubeId(url: string): string | null {
  const patterns = [
    /(?:youtube\.com\/watch\?v=|youtu\.be\/|youtube\.com\/embed\/|music\.youtube\.com\/watch\?v=)([a-zA-Z0-9_-]{11})/,
    /youtube\.com\/shorts\/([a-zA-Z0-9_-]{11})/,
  ];
  for (const p of patterns) {
    const m = url.match(p);
    if (m) return m[1];
  }
  return null;
}
```

### 4. Success notification for credential-based linking

**File:** `src/screens/AccountsScreen.tsx`

The `handleBlueskyLink` and `handleFediverseLink` (for Lemmy) already set `formSuccess` which renders inline. Also dispatch `bytescape:accountLinked` event. 

But the App.tsx notification toast only triggers on OAuth callback URL params. Add an event listener in App.tsx for credential-based linking:

```tsx
useEffect(() => {
  const handler = () => {
    const provider = localStorage.getItem('last_linked_provider') || 'Account';
    setNotification(`${provider} linked successfully!`);
    setTimeout(() => setNotification(null), 5000);
  };
  window.addEventListener('bytescape:accountLinked', handler);
  return () => window.removeEventListener('bytescape:accountLinked', handler);
}, []);
```

And in the link handlers, save the provider before dispatching:
```tsx
localStorage.setItem('last_linked_provider', 'Mastodon');
window.dispatchEvent(new CustomEvent('bytescape:accountLinked'));
```

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/components/PostCard.tsx` | Lemmy header (title top, community chip), action buttons styling, YouTube Music detection |
| `src/styles.css` | `.post-action-count`, `.lemmy-community-chip`, `.lemmy-title`, `.post-header-lemmy` styles |
| `src/App.tsx` | Add event listener for `bytescape:accountLinked` for credential-based notification toast |
| `src/screens/AccountsScreen.tsx` | Save `last_linked_provider` before dispatching event |

---

## Verification

```bash
cd bytescape-frontend
npx tsc --noEmit
```

### Manual tests
1. **Lemmy post formatting**: Feed shows Lemmy posts with bold title at top, community chip at top right, author below
2. **Community chip click**: Opens community URL in new browser tab
3. **Action buttons**: Like/share/reply show as non-clickable counters
4. **YouTube Music**: A music.youtube.com link renders as embedded player
5. **Success notification**: Linking a Bluesky/Mastodon/Lemmy account via credentials shows notification toast

---

## Boundaries

- Do NOT modify backend code
- Do NOT implement actual like/share/reply functionality (future sprint)
- Community chip opens external browser tab for now (native routing later)
