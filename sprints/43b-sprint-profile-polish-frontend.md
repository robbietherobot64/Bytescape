# Sprint 43b — Profile Polish: Mobile Renderer + CSS Fixes

**Target:** `frontend-executor` | **Directory:** `bytescape-frontend/`

## Background

The profile widget grid (Sprint 18) works on desktop but is unusable on mobile: widgets are extremely narrow, drag/resize makes no sense on touch, and the entire experience needs a dedicated mobile renderer. Additionally, long usernames still spill out of Friends/Following widgets in some contexts. This sprint builds a mobile profile renderer and cleans up remaining overflow issues.

## Required Changes

### 1. Create `MobileProfileRender.tsx`

**File:** `src/components/profile/MobileProfileRender.tsx` (new)

Single-column layout that replaces `ProfileGrid` when viewport width is ≤900px. It groups widgets by type into **tabs** for primary groups and **accordion sections** within them:

- **Tab A: About Me** — `profile_header` widget (banner, avatar, name, fields), `stats`, `about`
- **Tab B: My Posts** — `navigation` (wall + posts with filter), `posts`, `photo_gallery`
- **Tab C: Connections** — `friends`, `following`
- **Tab D: More** — `wall`, `music_player`, `custom_links`, `status`

Each tab is a collapsible accordion section, not real tabs (simpler, native scroll). Keep the user's widget themes applied (CSS variables). On mobile, render the widget with CSS Grid disabled — just a vertical stack of cards with theme styling.

```typescript
import { useState } from 'react';
import type { Widget, ProfileData, WidgetTheme } from '../../utils/api';

interface Props {
  widgets: Widget[];
  themes: WidgetTheme[];
  profile: ProfileData;
  isOwn: boolean;
  isFollowing: boolean;
  onViewProfile?: (username: string) => void;
  onOpenThemeEditor?: (widgetId: string) => void;
  onWidgetDataChange?: (widgetId: string, data: Record<string, unknown>) => void;
  editForm?: Record<string, unknown>;
  onEditFormChange?: (form: Record<string, unknown>) => void;
}
```

Use the existing `renderWidget` function from `ProfileGrid.tsx` — export it or import it. Keep the same widget components so zero duplication of widget logic. Only the *layout shell* changes.

Widget grouping priority map:
```typescript
const GROUP_ORDER = ['about', 'posts', 'connections', 'more'];
const GROUP_MAP: Record<string, string> = {
  profile_header: 'about',
  avatar_name: 'about',
  stats: 'about',
  about: 'about',
  posts: 'posts',
  photo_gallery: 'posts',
  navigation: 'posts',
  wall: 'more',
  friends: 'connections',
  following: 'connections',
  music_player: 'more',
  custom_links: 'more',
  status: 'more',
};
const GROUP_LABELS: Record<string, string> = {
  about: 'About Me',
  posts: 'My Posts',
  connections: 'Connections',
  more: 'More',
};
```

### 2. Wire mobile detection into `ProfileScreen.tsx`

**File:** `src/screens/ProfileScreen.tsx:33`

Add a `useMediaQuery` hook (or simple `window.innerWidth` listener in useEffect) that sets `isMobile` state at ≤900px.

```typescript
function useMobile() {
  const [isMobile, setIsMobile] = useState(window.innerWidth <= 900);
  useEffect(() => {
    const onResize = () => setIsMobile(window.innerWidth <= 900);
    window.addEventListener('resize', onResize);
    return () => window.removeEventListener('resize', onResize);
  }, []);
  return isMobile;
}
```

In `ProfileScreen`:
- `const isMobile = useMobile();`
- If `isMobile`, render `MobileProfileRender` instead of `ProfileGrid`
- Disable editing on mobile: `setEditMode(false)` and hide edit/preview/save/cancel/add-widget buttons when `isMobile` (keep only theme-related UI if easy). Actually just hide the entire `ProfileToolbar` on mobile.
- Keep the follow button visible on mobile for other profiles.

### 3. CSS additions for mobile profile layout

**File:** `src/styles.css`

Add at the end of the file:

```css
/* Mobile Profile Layout (≤900px) */
.profile-mobile {
  display: flex;
  flex-direction: column;
  gap: 16px;
  padding: 12px;
}
.profile-mobile-group {
  border: 1px solid var(--border-color);
  border-radius: var(--radius-lg, 8px);
  overflow: hidden;
  background: var(--bg-secondary);
}
.profile-mobile-group-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 12px 16px;
  background: var(--bg-tertiary);
  border-bottom: 1px solid var(--border-color);
  cursor: pointer;
  font-family: var(--font-retro);
  font-size: 14px;
  color: var(--text-primary);
  user-select: none;
}
.profile-mobile-group-header:hover {
  background: var(--border-color);
}
.profile-mobile-group-header.active {
  border-bottom-color: var(--accent);
}
.profile-mobile-group-body {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 12px;
}
.profile-mobile-group-body.collapsed {
  display: none;
}
.profile-mobile-widget {
  padding: 12px;
  border: 1px solid var(--border-dim);
  border-radius: var(--radius, 4px);
  background: var(--widget-bg, var(--bg-secondary));
  color: var(--widget-text, var(--text-primary));
  font-family: var(--widget-font, inherit);
}
```

### 4. Fix username/following-name overflow inside widget cards

**File:** `src/styles.css`

Add extra rules after existing friend/following styles to ensure *all* contexts truncate correctly:

```css
/* Widget card overflow safety */
.widget-card .profile-friend-name,
.widget-card .profile-following-name,
.widget-card .profile-friend-handle,
.widget-card .profile-following-handle {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 100%;
}
.widget-card .profile-friend-info,
.widget-card .profile-following-info {
  min-width: 0;
  overflow: hidden;
}
```

### 5. WidgetPosts should pass filter params to API (bug)

Wait: `WidgetPosts` is a standalone widget (not inside WidgetNavigation) that renders *only* posts. But currently it calls `profileApi.feed(username)` without passing filter params, while `WidgetNavigation` does pass them. Since the user can add a `posts` widget, it should support the same filter params.

However, the `WidgetNavigation` widget already contains a Posts tab with filters. The standalone `posts` widget (`WidgetPosts.tsx`) does not need filters — it is a simple scrollable feed. The bug is the backend not filtering. Skip `WidgetPosts` frontend changes for now.

## Files to Modify

| File | Change |
|------|--------|
| `src/components/profile/MobileProfileRender.tsx` | NEW — mobile accordion renderer |
| `src/screens/ProfileScreen.tsx:33` | Add `useMobile`, conditionally render MobileProfileRender, hide ProfileToolbar on mobile |
| `src/styles.css` | Add `.profile-mobile*` and widget overflow safety rules |
| `src/components/profile/ProfileGrid.tsx:144` | Export `renderWidget` function for reuse in MobileProfileRender |

## Verification

```bash
cd bytescape-frontend
npx tsc --noEmit
npm run build
```

### Manual verification:
1. Open profile on desktop → widget grid loads normally, editing works
2. Resize browser to 800px → switches to mobile accordion layout
3. Tap accordion headers → expand/collapse groups
4. Scroll through mobile view → all widgets render vertically with theme colors intact
5. Verify no drag handles or resize controls on mobile
6. Verify `Edit` buttons hidden on mobile, follow button still visible for other profiles
7. Shrink a Friends widget to narrow width → long names truncate with `...` and don't overflow card

## Boundaries

- Do NOT modify widget internals (WidgetFriends, WidgetPosts, etc.)—only the layout shell changes
- Do NOT change the desktop profile grid behavior
- Do NOT touch backend code
- Do NOT add new widget types
- Mobile editing fully disabled (except theme switching if trivial)

## Post-Sprint Handoff

Update ROADMAP.md: remove "Widget CSS overflow" from Known Issues if verified fixed.
