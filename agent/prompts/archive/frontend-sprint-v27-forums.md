# Sprint v27: Forums Feature Parity — Frontend Track

## Objective
Bring the Forums (Lemmy, mbin, PieFed) UI to feature parity with Mastodon and Bluesky. Users must be able to filter the feed by "Forums", see embedded images/videos from forum posts, view community badges, and subscribe to communities.

## Pre-Condition (DONE)
✅ `link_threadiverse_account` IPC command name mismatch fixed (compiles and runs).

## Tasks

### F27-1: Add "Forums" Feed Tab
**Files:** `src/types/index.ts`, `src/hooks/useUnifiedFeed.ts`, `src/screens/FeedScreen.tsx`

1. **`types/index.ts`**: Add `'forums'` to the `FeedTab` union type. Add label entry: `forums: '📋 Forums'`. Add to `LIVE_TABS` array.

2. **`useUnifiedFeed.ts`**: When `activeTab === 'forums'`:
   - Option A (simple): Filter the unified timeline response client-side by `entry.source in ['lemmy', 'mbin', 'piefed']`.
   - Option B (dedicated): Call `invoke('fetch_forums_feed', { limit, cursor })` if the backend B27-7 is available.
   - Start with Option A for immediate functionality; upgrade to Option B when backend is ready.

3. **`FeedScreen.tsx`**: The tab will render automatically from the `FEED_TAB_LABELS` map. No additional code needed.

### F27-2: Community Badge on Feed Cards
**File:** `src/components/feed/FeedEntryCard.tsx`

- When `entry.community_name` is set, render a community badge beneath the author info:
  ```
  📋 c/community_name
  ```
- Style: pill-shaped, muted background, small text, clickable (future: opens community view).
- Only render for sources `['lemmy', 'mbin', 'piefed']`.

### F27-3: Embedded Media for Forum Posts
**File:** `src/components/feed/FeedEntryCard.tsx`

- Forum posts with images already work if `media_urls` is populated correctly by the backend.
- Verify that:
  - Single images render full-width.
  - Multiple images render in the existing gallery grid.
  - Video URLs with `media_kinds: ["video"]` render in the video player.
  - External link cards (`link_url` + `link_title` + `link_thumbnail`) render as link previews.
- If any of these don't render, trace the issue to missing backend population and file a ticket.

### F27-4: Post Title Rendering for Forum Posts
**File:** `src/components/feed/FeedEntryCard.tsx`

- Forum posts (Lemmy/mbin/PieFed) have titles (like Reddit threads). Currently the `title` field exists in `FeedEntry` but may not render.
- When `entry.title` is set AND `entry.source in ['lemmy', 'mbin', 'piefed']`:
  - Render the title as a bold header above the post body.
  - Style: `font-weight: 700`, `font-size: 1.05rem`, `margin-bottom: 6px`.

### F27-5: Upvote/Downvote Display
**File:** `src/components/feed/EngagementBar.tsx`

- The EngagementBar already has conditional threadiverse rendering (line 73-78). Verify:
  - Upvote count shows with ▲ icon.
  - Downvote count shows with ▼ icon.
  - Net score displays between them.
- If interactive voting is desired (clicking to upvote), add `invoke('vote_lemmy_post', { postId, score })` — but only if backend B27 exposes this command. Otherwise, display-only for v27.

### F27-6: Subscribe to Community Action
**File:** `src/components/feed/FeedEntryCard.tsx` or new `CommunityActions.tsx`

- When viewing a forum post, offer a "Subscribe" button on the community badge.
- Calls `invoke('subscribe_lemmy_community', { instance, communityId, jwt })`.
- Shows "Subscribed ✓" state after success.
- Only available when the user has a linked forum account for that instance.

### F27-7: Forum Account Status in Settings
**File:** `src/screens/SettingsScreen.tsx`

- After successful `link_threadiverse_account`, the account should appear in the linked accounts list with proper emoji (👽 Lemmy, 📚 mbin, 🥧 PieFed) — this already works from v26 UI.
- Verify disconnect works via `unlink_account` command.
- Verify the linked account persists across app restarts.

## Guardrails
- All new components follow the modular pattern — no god files.
- Use existing CSS classes (`card`, `btn`, `text-muted`, etc.) for consistency.
- Forum-specific UI elements should degrade gracefully if the user has no linked forum accounts (hide the Forums tab entirely, or show an empty state with "Connect a forum account in Settings").
- Test with at least one real Lemmy instance (e.g., `lemmy.ml` or `lemmy.world`).
