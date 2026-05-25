# Sprint 15b — Frontend: Profile Screen, Editing & Follow

**Target:** `bytescape-frontend/` (frontend-executor)

---

## Target Scope

Replace the Profile placeholder with a full two-tab profile screen (Profile landing + Posts feed). Add profile editing (bio, display_name, theme, avatar/header upload). Add author-click navigation from the feed. Add follow/unfollow buttons for other users' profiles. External users link to their instance profile page.

---

## Background Context

**Current state:**
- `ProfileScreen.tsx` exists (58 lines) but has hardcoded data and a local-only wall — **not used**
- `App.tsx:130` renders a placeholder div for the Profile tab: `"Profile and customization coming soon."`
- `PostCard.tsx:47-63` renders author info (avatar, display_name, handle) but has **no onClick handler**
- `TabBar.tsx:3` has `'Profile'` as a fixed TabName — no way to open per-user profiles
- `api.ts` has no profile API functions
- `styles.css` has basic `.profile-header`, `.profile-avatar`, `.profile-wall` styles — will need expansion
- No router — tab-based navigation only

**What we're building:**
- Profile Screen with two sub-tabs: **Profile** (landing page with bio, accounts, follows, interests, wall) and **Posts** (feed of user's posts)
- Click author in feed -> open their profile (internal tab for Bytescape users, external browser tab for Bluesky/Mastodon/Lemmy users)
- Edit own profile inline (bio, display_name, theme, avatar/header upload)
- Follow/unfollow on other users' profiles
- Theme picker (default MVP themes: default, dark, synthwave, forest, ocean)

---

## Required Changes

### 1. Add profile API functions to `api.ts`

**File:** `src/utils/api.ts`

Add new TypeScript interfaces and API namespace:

```typescript
// Types
export interface ProfileData {
  id: string;
  username: string;
  display_name: string;
  bio: string;
  avatar_url: string | null;
  header_url: string | null;
  theme: string;
  created_at: string;
  posts_count: number;
  followers_count: number;
  following_count: number;
  is_own_profile: boolean;
  is_following: boolean;
}

export interface UpdateProfileRequest {
  display_name?: string;
  bio?: string;
  theme?: string;
  avatar_url?: string;
  header_url?: string;
}

// API
export const profileApi = {
  me: () => api<ProfileData>('/api/profile/me'),
  get: (username: string) => api<ProfileData>(`/api/profile/${encodeURIComponent(username)}`),
  update: (req: UpdateProfileRequest) =>
    api<ProfileData>('/api/profile/me', { method: 'PUT', body: JSON.stringify(req) }),
  feed: (username: string, limit = 20, offset = 0) =>
    api<FeedResponse>(`/api/profile/${encodeURIComponent(username)}/feed?limit=${limit}&offset=${offset}`),
  follow: (username: string) =>
    api<{ status: string }>(`/api/profile/${encodeURIComponent(username)}/follow`, { method: 'POST' }),
  unfollow: (username: string) =>
    api<{ status: string }>(`/api/profile/${encodeURIComponent(username)}/unfollow`, { method: 'POST' }),
  relationships: (usernames: string[]) =>
    api<Record<string, boolean>>(`/api/profile/relationships?usernames=${usernames.map(encodeURIComponent).join(',')}`),
  uploadAvatar: (file: File) => {
    const fd = new FormData();
    fd.append('file', file);
    return apiRaw('/api/profile/me/avatar', { method: 'POST', body: fd });
  },
  uploadHeader: (file: File) => {
    const fd = new FormData();
    fd.append('file', file);
    return apiRaw('/api/profile/me/header', { method: 'POST', body: fd });
  },
};
```

Important: `uploadAvatar` and `uploadHeader` use `FormData` without the `Content-Type: application/json` header. Make sure `apiRaw` doesn't force JSON content-type (it currently doesn't — line 20-23 of api.ts looks fine since it only sets headers in `api()`).

### 2. Redesign `ProfileScreen.tsx` with sub-tabs

**File:** `src/screens/ProfileScreen.tsx` — rewrite entirely

The component receives an optional `username` prop. If not provided, it loads the current user's profile.

```
Props:
  username?: string    // if undefined, shows own profile via /api/profile/me
  onViewProfile?: (username: string) => void  // callback for navigating to other profiles
```

State:
- `profile: ProfileData | null`
- `loading: boolean`, `error: string | null`
- `activeSubTab: 'profile' | 'posts'`
- `editing: boolean` (only for own profile)
- `editForm: UpdateProfileRequest` (mirrored from profile while editing)

On mount: call `profileApi.me()` if no username, or `profileApi.get(username)` if username provided. Handle loading and error states.

**Sub-tab: Profile (landing)**

Layout — top to bottom:
1. **Header banner** — full-width `header_url` image (or colored placeholder if null)
2. **Avatar** — overlapping the header, large circle. Clickable for own profile (triggers upload).
3. **Name & handle** — display_name (large), @username (small). If editing: text inputs.
4. **Bio** — text. If editing: textarea.
5. **Stats bar** — posts_count | followers_count | following_count
6. **Action buttons** (for other users' profiles): Follow / Unfollow / Following button
7. **Edit button** (own profile): "Edit Profile" button toggles editing mode
8. **Theme picker** (own profile, when editing): dropdown or grid of theme options
9. **Linked Accounts** (own profile): reuse or inline a mini version of the linked accounts list from AccountsScreen. Call `accountApi.list()` to get them.
10. **Subscriptions/Interests** (own profile): call `subscriptionApi.list()` and render as chips by category.
11. **Wall** — text input + list of wall posts (keep local state for now, no backend yet)

**Sub-tab: Posts**

- Call `profileApi.feed(username, 20, 0)`
- Render list of PostCard components (reuse existing PostCard)
- "Load more" button at bottom (loads next page with offset += 20)
- Show "No posts yet" empty state

**Editing flow:**
- Click "Edit Profile" -> set `editing = true`, copy profile fields into editForm
- Edit fields inline (display_name input, bio textarea, theme picker)
- Avatar change: click on avatar -> file input -> upload -> update editForm.avatar_url
- Header change: click on header area -> file input -> upload -> update editForm.header_url
- "Save" button -> call `profileApi.update(editForm)` -> refresh profile data -> exit editing
- "Cancel" button -> discard changes -> exit editing

### 3. Theme picker component

**File:** `src/screens/ProfileScreen.tsx` (inline) or `src/components/ThemePicker.tsx` (new)

Default themes:
- `default` — dark grey/blue (current app colors)
- `dark` — pure dark theme
- `synthwave` — purple/pink
- `forest` — green/brown
- `ocean` — blue/teal

Render as a row of colored circles or rectangles. Clicking one sets `editForm.theme`.

The theme change should apply to the profile page itself (as a preview) and be persisted to the backend. For MVP, the theme only affects the profile page view (not site-wide). Apply theme class to the profile container.

### 4. Update `App.tsx` to support dynamic profile tabs

**File:** `src/App.tsx`

**Problem**: The current TabName type (`'Feed' | 'Forums' | 'Exchange' | 'Events' | 'Accounts' | 'Profile'`) can't handle per-user profile tabs like `profile:alice`.

**Approach**: Add a parallel system for dynamic profile tabs. Instead of changing TabName, track a `profileTabs` map separately and render profile screens when the active tab matches.

Option A (complex): Change TabName to support `profile:{username}` strings, modify TabBar to handle them.

Option B (simpler, recommended): Add a `viewedProfile` state in App.tsx. When a user clicks on an author:
1. If Bytescape user (author.handle is a plain username, no domain): set `viewedProfile = author.handle`, openTab('Profile')
2. If external user (has @domain in handle): open their instance profile in a new browser tab

Then in the tab-content render:
```
{activeTab === 'Profile' && (
  viewedProfile
    ? <ProfileScreen username={viewedProfile} onViewProfile={setViewedProfile} />
    : <ProfileScreen onViewProfile={setViewedProfile} />
)}
```

When user clicks "Profile" from hamburger menu without a specific user viewed: `viewedProfile = null` -> shows own profile.

Add a "back" or breadcrumb in ProfileScreen to return to own profile when viewing someone else's.

### 5. Author click handler in `PostCard.tsx`

**File:** `src/components/PostCard.tsx` (around lines 47-63)

Add onClick to the author display area. The PostCard needs to receive a callback from App.tsx.

For simplicity, use a global event or add a prop. Since PostCard currently takes `{ post: FeedPost }`, we need to either:
- Add a prop: `onAuthorClick?: (authorHandle: string, source: string) => void`
- Or dispatch a custom event: `window.dispatchEvent(new CustomEvent('bytescape:viewProfile', { detail: { handle, source } }))`

**Custom event approach (least prop drilling):**

In PostCard.tsx, wrap the author name/avatar in a clickable element:
```
<div className="post-author-info clickable" 
     onClick={(e) => {
       e.stopPropagation();
       window.dispatchEvent(new CustomEvent('bytescape:viewProfile', {
         detail: { handle: post.author.handle, source: post.source }
       }));
     }}
     style={{ cursor: 'pointer' }}
>
```

In App.tsx, add an event listener:
```
useEffect(() => {
  const handler = (e: Event) => {
    const { handle, source } = (e as CustomEvent).detail;
    if (handle.includes('@')) {
      // External user — open their instance profile
      const domain = handle.split('@').pop();
      window.open(`https://${domain}/@${handle.split('@')[0]}`, '_blank');
    } else {
      // Bytescape user — internal profile
      setViewedProfile(handle);
      openTab('Profile');
    }
  };
  window.addEventListener('bytescape:viewProfile', handler);
  return () => window.removeEventListener('bytescape:viewProfile', handler);
}, [openTab]);
```

**Determining if a handle is Bytescape vs external:**
- Bluesky authors: handles like `alice.bsky.social` (with dots, domain-like) — external
- Mastodon authors: handles like `alice@mastodon.social` (with @, domain) — external
- Lemmy authors: handles like `alice` or `alice@lemmy.zip` — external
- Bytescape authors: just plain `alice` (no @, no dots) — internal

Simpler heuristic: if handle contains `@` or looks like a domain (contains `.` and follows domain pattern), it's external. Otherwise internal. As a safe default, check if the backend has a user with this username — but that's async. Better to just check `handle.includes('@')` — if yes, external. If no `@` and no dot, internal.

Actually, the safest approach: treat all handles as potentially internal and let the profile endpoint handle it (return 404 if not found). Then have the frontend fall back to opening an external link. But that adds latency. For now, use the simple heuristic.

### 6. Update `TabBar.tsx` to handle profile tab display

**File:** `src/components/TabBar.tsx`

No type changes needed with the Option B approach from item 4. The Profile tab remains `'Profile'`. But update the tab label to show the viewed user's name when viewing a specific profile:

```
<span className="tab-label">
  {t === 'Profile' && viewedProfile ? `@${viewedProfile}` : t}
</span>
```

This requires passing `viewedProfile` prop to TabBar. Add optional prop: `viewedProfile?: string | null`.

In App.tsx, pass it:
```
<TabBar ... viewedProfile={viewedProfile} />
```

Also update `TAB_ICONS` — Profile icon stays the same.

### 7. Follow/Unfollow button logic in ProfileScreen

**File:** `src/screens/ProfileScreen.tsx`

When viewing another user's profile:
- If `profile.is_following` is true: show "Following" button (style: filled/primary). Click -> call `profileApi.unfollow(username)` -> update state.
- If `profile.is_following` is false: show "Follow" button. Click -> call `profileApi.follow(username)` -> update state.
- While API call is in flight: disable button, show spinner/text.

Refresh is_following status after API call succeeds.

### 8. CSS additions

**File:** `src/styles.css`

Add styles for:
- `.profile-screen` — main container
- `.profile-sub-tabs` — internal tab bar (Profile | Posts)
- `.profile-header-banner` — full-width header image area (200px tall, colored placeholder fallback)
- `.profile-header-banner-edit` — overlay with "Change header" on hover (own profile only)
- `.profile-avatar-large` — large circle avatar (120px), overlapping header, with upload overlay on hover
- `.profile-stats` — horizontal stats bar
- `.profile-actions` — follow/edit button area
- `.profile-section` — generic section wrapper with label
- `.profile-wall` — wall section (keep existing, enhance)
- `.profile-theme-grid` — theme picker grid
- `.theme-swatch` — individual theme circle/rectangle
- `.theme-swatch.selected` — selected state
- `.profile-accounts-mini` — compact linked accounts list
- `.profile-subscriptions-chips` — chip display for interests/subscriptions
- `.post-author-clickable` — hover state for author names in feed (underline, cursor pointer)

Keep existing `.profile-header`, `.profile-avatar`, `.profile-wall`, `.wall-post`, `.wall-avatar`, `.wall-input`, `.wall-content` styles and extend them as needed.

### 9. Theme application

When `profile.theme` is set to something other than `default`, add a CSS class to the profile screen container (e.g., `data-theme="synthwave"`). Define theme-specific CSS variables:

```
[data-theme="dark"] { --profile-bg: #111; --profile-text: #eee; }
[data-theme="synthwave"] { --profile-bg: #1a0a2e; --profile-text: #ff6ec7; }
[data-theme="forest"] { --profile-bg: #0d1f0d; --profile-text: #a8d5a8; }
[data-theme="ocean"] { --profile-bg: #0a1628; --profile-text: #7ec8e3; }
```

For MVP, theme variables apply to the profile page only. Site-wide theming comes later.

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/utils/api.ts` | Add `ProfileData`, `UpdateProfileRequest` types, `profileApi` namespace |
| `src/screens/ProfileScreen.tsx` | Complete rewrite — two-tab layout, profile data loading, edit mode, follow, wall, linked accounts, subscriptions |
| `src/App.tsx` | Add `viewedProfile` state, event listener for `bytescape:viewProfile`, pass props to TabBar and ProfileScreen, external user handling |
| `src/components/TabBar.tsx` | Add optional `viewedProfile` prop, show `@{username}` in tab label when viewing specific profile |
| `src/components/PostCard.tsx` | Add author click handler dispatching `bytescape:viewProfile` event |
| `src/styles.css` | Add all profile screen styles, theme variables, author hover state |

---

## Verification

```bash
cd bytescape-frontend
npx tsc --noEmit
```

### Manual tests:

1. **Own profile**: Click Profile tab -> loads own profile with bio, stats, accounts, subscriptions, wall
2. **Edit profile**: Click "Edit Profile" -> edit bio, display_name, theme -> Save -> data persists on reload
3. **Avatar upload**: Click avatar in edit mode -> pick file -> uploads -> URL updates
4. **Header upload**: Click header area in edit mode -> pick file -> uploads -> URL updates
5. **Author click (internal)**: Click an author name in the feed (Bytescape user) -> opens their profile in the Profile tab with Follow button
6. **Author click (external)**: Click a Bluesky/Mastodon/Lemmy author name -> opens their instance profile in a new browser tab
7. **Follow**: On another user's profile, click Follow -> button changes to "Following". Call /api/profile/{user}/follow.
8. **Unfollow**: Click "Following" button -> becomes "Follow" again. Call /api/profile/{user}/unfollow.
9. **Posts tab**: Click "Posts" sub-tab on a profile -> loads paginated post feed of that user
10. **Paginated feed**: Scroll to bottom of Posts tab -> click "Load more" to load next page
11. **Wall**: Type in wall input on own profile -> post appears in wall list (local state only)
12. **Theme picker**: In edit mode, click different theme swatches -> preview updates

---

## Boundaries

- Do NOT modify backend code
- Do NOT implement a router (react-router/wouter) — keep tab-based navigation
- Do NOT build the wall backend — wall stays local state for this sprint
- Do NOT implement site-wide theming — themes apply to profile page only
- Do NOT implement HTML/CSS customizations (the `custom_css` field is read/written but the frontend won't inject CSS yet)
- Do NOT implement drag-and-drop widgets or widget system
- Do NOT build a full image cropper/resizer — accept uploaded images as-is (backend handles size limits)
- External user profile links: use simple heuristic (has @ = external). Don't call API to check existence.
- Do NOT implement search, custom profile URLs, or profile settings import from other sites

---

## Post-Sprint Handoff

Update `ROADMAP.md`:
- Move "User Profiles" from Upcoming to Done
- Add note: "Profile screen with editing, follow/unfollow, avatar/header upload, theme picker"
- If wall is local-only: add "Profile wall is local state (no backend)" to Known Issues
- "Custom Profiles (widgets, full customization)" remains in Upcoming
