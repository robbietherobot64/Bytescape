# Sprint 21b — Bluesky Profile Links (Frontend)

## Target Scope
`bytescape-frontend` — React/TypeScript changes for opening Bluesky profiles in bsky.app

## Background

When clicking on any non-Lemmy author avatar or handle in the feed, the frontend fires a `bytescape:viewProfile` custom event. `App.tsx` listens for this event and:

1. Cleans the handle (strips leading `@`)
2. Splits on `@` with `.filter(Boolean)`
3. If two or more parts: opens `https://{domain}/@{username}` (Mastodon style)
4. If one part: sets `viewedProfile` state → shows internal `ProfileScreen`

The problem: **Bluesky handles are displayed as `@handle.bsky.social`** — no internal `@` separator. This falls through to the one-part case, which tries to show an internal Bytescape profile. Since `@handle.bsky.social` is not a Bytescape username, `ProfileScreen` calls `profileApi.get("handle.bsky.social")` → 404 → shows "Profile not found".

### Relevant Files

| File | Lines | Purpose |
|------|-------|---------|
| `bytescape-frontend/src/App.tsx` | 109–127 | `bytescape:viewProfile` event handler |
| `bytescape-frontend/src/components/PostCard.tsx` | 174–180 | Click handler that fires the event |
| `bytescape-frontend/src/utils/api.ts` | 61 | `FeedPost` interface |

## Required Changes

### 1. Add `author_url` to `FeedPost` interface

In `bytescape-frontend/src/utils/api.ts` line ~61:

```typescript
export interface FeedPost {
  id: string;
  source: string;
  author: AuthorInfo;
  content: string;
  // ... other fields ...
  author_url?: string;   // NEW: direct link to author's profile on their platform
}
```

### 2. Populate `author_url` in backend normalization

The backend already constructs platform-specific URLs but doesn't send them. We need the backend to populate `author_url` on `FeedPost`. This is a **backend change** that the backend executor must include in sprint 21a.

In `bytescape-server/src/api/feed.rs`, add to `FeedPost` struct:
```rust
pub author_url: Option<String>,
```

And in `normalize_bluesky_post`:
```rust
let author_url = format!("https://bsky.app/profile/{}", raw_handle);
```

In `normalize_mastodon_post`:
```rust
let author_url = account["url"].as_str().map(|s| s.to_string());
```

### 3. Open `author_url` in new tab for click

In `bytescape-frontend/src/components/PostCard.tsx`, change the click handler (line ~174):

```typescript
<div className="post-author-info post-author-clickable"
     onClick={(e) => {
       e.stopPropagation();
       if (post.author_url) {
         window.open(post.author_url, '_blank');
       } else {
         window.dispatchEvent(new CustomEvent('bytescape:viewProfile', {
           detail: { handle: post.author.handle, source: post.source }
         }));
       }
     }}
     style={{ cursor: 'pointer' }}>
```

### 4. Update App.tsx event handler as fallback

Keep the existing handler as a fallback when `author_url` is absent:
```typescript
const handler = (e: Event) => {
    const { handle, source } = (e as CustomEvent).detail;
    const cleanHandle = (handle || '').replace(/^@+/, '').trim();
    if (!cleanHandle) return;
    const parts = cleanHandle.split('@').filter(Boolean);
    if (parts.length >= 2) {
        const username = parts[0];
        const domain = parts[parts.length - 1];
        window.open(`https://${domain}/@${username}`, '_blank');
    } else {
        setViewedProfile(cleanHandle);
        setOpenTabs(prev => prev.includes('Profile') ? prev : [...prev, 'Profile']);
        setActiveTab('Profile');
    }
};
```

## Files to Modify

| File | Change |
|------|--------|
| `bytescape-frontend/src/utils/api.ts` | Add `author_url?: string` to `FeedPost` |
| `bytescape-frontend/src/components/PostCard.tsx` | Open `author_url` in new tab on click |
| `bytescape-server/src/api/feed.rs` | Add `author_url` to `FeedPost` struct and populate for Bluesky + Mastodon |

## Verification

1. `npx tsc --noEmit` ✅
2. Start frontend dev server (`npm run dev`)
3. Click on a Bluesky author's avatar → opens `https://bsky.app/profile/{handle}` in new tab
4. Click on a Mastodon author's avatar → opens their instance profile in new tab
5. Click on a Bytescape author (no `author_url`) → opens internal profile as before

## Boundaries

- **Do NOT** change Lemmy profile links (Lemmy already has custom handling in PostCard.tsx)
- **Do NOT** add new UI components
- **Do NOT** change the `ProfileScreen` component

## Post-Sprint Handoff

Update `ROADMAP.md` Completed section:
```markdown
| Bluesky profile links | Clicking Bluesky author opens bsky.app in new tab |
| Mastodon profile links | Clicking Mastodon author opens their instance profile in new tab |
```
