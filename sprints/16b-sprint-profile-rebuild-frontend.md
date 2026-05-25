# Sprint 16b — Frontend: Profile Screen Complete Rebuild (MySpace + IndieWeb)

**Target:** `bytescape-frontend/` (frontend-executor)

---

## Target Scope

Rip out the entire existing profile screen and CSS. Rebuild from scratch with a MySpace-inspired 3-column layout: left sidebar (friends), center column (profile info + tabs), right sidebar (following). Three retro themes (Terminal, 1999 GeoCities, Windows XP Aero). 1999 guestbook-style wall. Full profile editing with all new fields. Profile info displayed as deletable/addable chips.

---

## Background Context

The existing `ProfileScreen.tsx` is 371 lines of functional but ugly code. It uses a single-column centered layout with overlapping avatar (negative margin hack), flat stats bar, garish theme colors that override the whole page background, and a raw `<input>` wall. The CSS in `styles.css` (lines 1430-1881) is verbose, repetitive, and clashes with the app's design.

**What we are NOT keeping:**
- The single-column layout
- The `data-theme` attribute approach with hardcoded hex colors
- The overlapping avatar with `margin: -60px`
- The flat stats bar
- The raw input wall
- The existing profile CSS (lines 1430-1881 in styles.css)

**What the backend will provide (Sprint 16a):**
- `GET /api/profile/me` and `GET /api/profile/{username}` — extended with location, website, pronouns, relationship_status, birthday, occupation, interests
- `PUT /api/profile/me` — update all fields
- `GET /api/profile/{username}/wall` — persistent guestbook posts
- `POST /api/profile/{username}/wall` — post to wall (requires mutual follows)
- `GET /api/profile/{username}/following` — who the user follows
- `GET /api/profile/{username}/friends` — mutual follows
- `GET /api/profile/{username}/feed` — paginated posts (already exists)

---

## Required Changes

### 1. Update api.ts — extend types and add new endpoints

**File:** `src/utils/api.ts`

Extend `ProfileData` interface with new fields:
```typescript
export interface ProfileData {
  id: string;
  username: string;
  display_name: string;
  bio: string;
  avatar_url: string | null;
  header_url: string | null;
  theme: string;
  custom_css: string;
  created_at: string;
  posts_count: number;
  followers_count: number;
  following_count: number;
  is_own_profile: boolean;
  is_following: boolean;
  // New fields
  location: string | null;
  website: string | null;
  pronouns: string | null;
  relationship_status: string | null;
  birthday: string | null;  // YYYY-MM-DD
  occupation: string | null;
  interests: string[];
}
```

Extend `UpdateProfileRequest`:
```typescript
export interface UpdateProfileRequest {
  display_name?: string;
  bio?: string;
  theme?: string;
  custom_css?: string;
  avatar_url?: string;
  header_url?: string;
  location?: string | null;
  website?: string | null;
  pronouns?: string | null;
  relationship_status?: string | null;
  birthday?: string | null;
  occupation?: string | null;
  interests?: string[];
}
```

Add new API functions to `profileApi`:
```typescript
wall: (username: string, limit?: number, offset?: number) =>
  api<{ items: WallPost[], has_more: boolean }>(`/api/profile/${encodeURIComponent(username)}/wall?limit=${limit}&offset=${offset}`),
postWall: (username: string, content: string) =>
  api<WallPost>(`/api/profile/${encodeURIComponent(username)}/wall`, { method: 'POST', body: JSON.stringify({ content }) }),
following: (username: string) =>
  api<FollowingView[]>(`/api/profile/${encodeURIComponent(username)}/following`),
friends: (username: string) =>
  api<FriendView[]>(`/api/profile/${encodeURIComponent(username)}/friends`),
```

Add new types:
```typescript
export interface WallPost {
  id: string;
  author: AuthorInfo;
  content: string;
  created_at: string;
}

export interface FollowingView {
  handle: string;
  display_name?: string;
  avatar?: string;
  is_local: boolean;
}

export interface FriendView {
  handle: string;
  display_name?: string;
  avatar?: string;
}
```

### 2. Complete rewrite of ProfileScreen.tsx

**File:** `src/screens/ProfileScreen.tsx` — delete entire contents and rewrite

The new component uses a **3-column layout** within the profile screen:

```
+-------------------------------------------------------------+
| HEADER BANNER (full width of center column)                  |
+-------------+---------------------------+---------------------+
|             |  AVATAR    DISPLAY NAME   |                     |
|  FRIENDS    |  +--------------------+   |   FOLLOWING         |
|  (mutual    |  | Details chips:     |   |   (all follows)    |
|   follows)  |  | location · age ·   |   |                     |
|             |  | status · pronouns  |   |                     |
|  [Widgets]  |  +--------------------+   |   [Widgets]         |
|             |                           |                     |
|             |  TABS: Wall | Posts      |                     |
|             |  +--------------------+   |                     |
|             |  | [tab content]      |   |                     |
|             |  +--------------------+   |                     |
+-------------+---------------------------+---------------------+
```

**Layout structure:**
- Outer container: `.profile-layout` with `display: grid; grid-template-columns: 240px 1fr 240px; gap: 16px;`
- Left column: `ProfileSidebarLeft` — Friends list + any widgets
- Center column: `ProfileCenter` — Header banner, avatar+details, tabs, tab content
- Right column: `ProfileSidebarRight` — Following list + any widgets
- Below the 3-column grid (still in center column): Additional sections or a full-width area for more widgets

**Avatar placement:** Center-left within the center column. NOT overlapping the banner. The avatar sits below the banner, to the left of the name/details. Approximately 150px × 150px.

**Details chips:** To the right of the avatar, arranged as removable tags. Each chip shows label + value (e.g., "📍 NYC", "💼 Developer", "❤️ Married"). Chips can be deleted (x button). In edit mode, chips can be added via dropdown or input.

**Props:** Same as before: `{ username?: string; onViewProfile?: (username: string) => void; }`

**State:**
- `profile: ProfileData | null`
- `loading`, `error`
- `activeTab: 'wall' | 'posts' | 'edit'` — tabs within the center column
- `wallPosts: WallPost[]`, `wallHasMore`, `wallOffset`
- `friends: FriendView[]`
- `following: FollowingView[]`
- `posts: FeedPost[]`, `postsHasMore`, `postsOffset`
- `editing: boolean` — toggles the Edit tab content

**Data loading:**
- On mount / username change: load profile, friends, following
- Wall tab: load wall posts on demand
- Posts tab: load posts on demand (same as before)

### 3. Create ProfileLayout sub-components

**File:** `src/screens/ProfileScreen.tsx` (inline) or separate files in `src/components/profile/`

Recommended: create a new directory `src/components/profile/` with:
- `ProfileLayout.tsx` — the 3-column grid wrapper
- `ProfileHeader.tsx` — banner + avatar + name + details
- `ProfileDetails.tsx` — the chips display/edit
- `ProfileSidebarLeft.tsx` — friends list
- `ProfileSidebarRight.tsx` — following list
- `ProfileTabs.tsx` — tab switcher (Wall | Posts | Edit)
- `ProfileWall.tsx` — 1999 guestbook wall
- `ProfilePosts.tsx` — post feed (reuses PostCard)
- `ProfileEditForm.tsx` — full edit form with all fields

**Important:** If creating separate files, the executor must create the `src/components/profile/` directory.

### 4. Profile editing UI

**File:** `src/components/profile/ProfileEditForm.tsx` (or inline in ProfileScreen)

A dedicated edit form (not inline replacement). Shown when the user clicks an "Edit Profile" button or selects the "Edit" tab.

Fields:
- Display name: text input
- Bio: textarea
- Avatar: upload button + preview
- Header: upload button + preview
- Location: text input
- Website: text input
- Pronouns: text input
- Relationship status: dropdown (Single, Married, Dating, Engaged, It's Complicated, Prefer not to say)
- Birthday: date input (YYYY-MM-DD)
- Occupation: text input
- Interests: tag input (type and press Enter to add, click x to remove)
- Theme: 3 radio buttons or visual swatches (Terminal, 1999, Windows XP)

All fields are optional. Empty string or cleared date = remove the field.

### 5. 1999 Guestbook Wall

**File:** `src/components/profile/ProfileWall.tsx`

Style requirements:
- **Header**: "Sign My Guestbook!" or "📖 Guestbook" in a retro font, possibly with a animated GIF border or marquee
- **Each entry**: 
  - Alternating row colors (light blue / white, or pastel colors)
  - Author avatar (small, 32px) + name in bold + timestamp in small gray text
  - Content text in a "handwritten" or casual font
  - Horizontal rule between entries
- **Input area**: 
  - Textarea (not single-line input) with placeholder "Write something nice..."
  - "Submit Entry" button styled like a 90s form button (beveled, gray, with border)
- **Empty state**: "No entries yet. Be the first to sign!"

For the 1999 GeoCities theme specifically, add:
- Visitor counter (static number for now, e.g., "001,247 visitors")
- "Under Construction" GIF (optional, can be CSS-only)
- Tiled star background or bright patterned background

### 6. Three retro themes

**File:** `src/styles.css` — replace lines 1430-1881 with new theme system

Each theme is a complete visual identity applied to the `.profile-layout` container. The theme name is stored in `profile.theme` and applied as a CSS class: `className={`profile-layout theme-${theme}`}`.

#### Theme A: Terminal (default)
- Background: `#0a0a0a` (near black)
- Text: `#00ff41` (bright green) for primary, `#00aa29` for muted
- Accent: `#00ff41`
- Borders: `1px solid #1a4a1a` (dark green)
- Font: `var(--font-mono)` (monospace)
- Avatar border: `2px solid #00ff41`
- Buttons: black background, green border, green text, `>` prompt prefix
- Guestbook: green text on black, ASCII art dividers

#### Theme B: 1999 GeoCities
- Background: `#000033` (dark blue) with optional starfield pattern (use CSS `background-image` with radial gradients)
- Text: `#ffffff` (white) primary, `#ffff00` (yellow) for links, `#ff00ff` (magenta) for accents
- Accent: `#ff00ff`
- Borders: `2px outset #c0c0c0` (silver 3D border)
- Font: `'Comic Sans MS', 'Chalkboard SE', sans-serif` for headings, monospace for body
- Avatar border: `3px ridge #ff00ff` with a glow
- Buttons: `background: linear-gradient(to bottom, #c0c0c0, #808080)`, `border: 2px outset`, beveled 90s button look
- Guestbook: table-style with `bgcolor` alternating `#99ccff` and `#ffffff`, blue links, underline on hover
- Links: underlined, color `#00ffff` (cyan), hover `#ffff00` (yellow)
- Visitor counter: monospace, yellow on black, with border
- Optional: `@keyframes blink` for blinking elements

#### Theme C: Windows XP Aero
- Background: `#f0f0f0` (light gray) — NOTE: this is a LIGHT theme, unlike the app's dark default
- Text: `#000000` primary, `#666666` muted
- Accent: `#0078d7` (Windows blue)
- Borders: `1px solid #0078d7` for active elements, `1px solid #d0d0d0` for panels
- Font: `Segoe UI, Tahoma, sans-serif`
- Panels: `background: linear-gradient(to bottom, #ffffff, #e8f4fc)`, `border: 1px solid #a0c4e8`, rounded corners `border-radius: 6px`
- Title bars: `background: linear-gradient(to bottom, #0078d7, #005a9e)`, white text, bold
- Buttons: `background: linear-gradient(to bottom, #ffffff, #e0e0e0)`, `border: 1px solid #adadad`, `border-radius: 3px`
- Avatar border: `2px solid #0078d7`, slight shadow
- Guestbook: white background panel with blue title bar, standard form styling

**Theme switching:** The theme class is applied to `.profile-layout`. All theme-specific styles use the class selector: `.profile-layout.theme-terminal .profile-avatar { ... }`.

**Important:** Since Windows XP is a light theme, it will clash with the dark app chrome (tab bar, sidebar). This is INTENTIONAL per the user's request: "clashing with different themes is fine, as it's part of the experience." The theme only applies below the tab bar (inside `.profile-layout`).

### 7. Delete old profile CSS

**File:** `src/styles.css`

Delete ALL lines from 1430 (`.profile-screen`) through 1881 (end of `[data-theme="ocean"] .profile-header-banner` block). 

Replace with new CSS starting at the same line. The new CSS should include:
- `.profile-layout` — grid container
- `.profile-layout.theme-terminal` — terminal theme overrides
- `.profile-layout.theme-1999` — GeoCities theme overrides  
- `.profile-layout.theme-xp` — Windows XP theme overrides
- `.profile-banner` — header banner (200px tall)
- `.profile-avatar` — avatar (150px, not using negative margin)
- `.profile-details` — details chips container
- `.profile-chip` — individual detail chip
- `.profile-chip-remove` — x button on chip
- `.profile-sidebar-left`, `.profile-sidebar-right` — sidebars
- `.profile-friend-item`, `.profile-following-item` — list items
- `.profile-tabs` — tab bar
- `.profile-tab` — individual tab
- `.profile-tab.active` — active state
- `.profile-wall` — wall container
- `.profile-wall-entry` — individual wall entry
- `.profile-wall-input` — textarea input
- `.profile-wall-submit` — submit button
- `.profile-edit-form` — edit form layout
- `.profile-edit-field` — form field wrapper
- `.profile-edit-label` — field label
- `.profile-edit-input` — text input
- `.profile-edit-textarea` — textarea
- `.profile-theme-selector` — theme radio buttons

### 8. App.tsx — no changes needed

The `viewedProfile` state and `bytescape:viewProfile` event system still works. No changes required.

### 9. TabBar.tsx — no changes needed

The `viewedProfile` prop and tab labeling still works. No changes required.

### 10. PostCard.tsx — no changes needed

Author click still dispatches the event. No changes required.

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/utils/api.ts` | Extend ProfileData, UpdateProfileRequest, profileApi namespace; add WallPost, FollowingView, FriendView types |
| `src/screens/ProfileScreen.tsx` | **Complete rewrite** — 3-column layout, all new sub-components, data loading for new endpoints |
| `src/components/profile/*.tsx` | **New files** — ProfileLayout, ProfileHeader, ProfileDetails, ProfileSidebarLeft, ProfileSidebarRight, ProfileTabs, ProfileWall, ProfilePosts, ProfileEditForm |
| `src/styles.css` | **Delete lines 1430-1881**, replace with new profile CSS including 3 theme systems |

---

## Verification

```bash
cd bytescape-frontend
npx tsc --noEmit
```

### Manual tests:
1. **Terminal theme (default)**: Profile loads with dark background, green text, monospace font
2. **1999 theme**: Switch theme → bright colors, Comic Sans feel, starfield background, beveled buttons
3. **Windows XP theme**: Switch theme → light gray panels, blue title bars, rounded corners, Segoe UI font
4. **3-column layout**: Left sidebar (friends), center (profile info + tabs), right sidebar (following)
5. **Avatar**: 150px, positioned center-left, does NOT overlap banner
6. **Details chips**: Location, birthday, occupation, etc. shown as removable chips
7. **Add chip**: In edit mode, add a detail → appears as chip
8. **Remove chip**: Click x on chip → field removed from profile
9. **Wall**: 1999 guestbook style, alternating row colors, author info, timestamp
10. **Post to wall**: As mutual follow, post succeeds and appears in wall
11. **Wall permission**: As non-mutual, post fails with error message
12. **Friends sidebar**: Lists mutual follows with avatars
13. **Following sidebar**: Lists all follows with avatars
14. **Posts tab**: Loads paginated posts via PostCard
15. **Edit form**: All fields editable, save persists, cancel reverts
16. **Theme persistence**: Change theme → save → reload → theme remembered
17. **External user**: Click external author → opens instance profile in new tab (still works)
18. **Follow button**: On other user's profile → follow/unfollow works

---

## Boundaries

- Do NOT modify backend code
- Do NOT change App.tsx, TabBar.tsx, or PostCard.tsx (they already work)
- Do NOT implement drag-and-drop widget repositioning — hardcoded 3-column layout for MVP
- Do NOT implement custom CSS injection (`custom_css` field is stored but not injected)
- Do NOT implement birthday-to-events calendar (backend stores it, frontend displays it)
- Do NOT add animated GIFs for real — use CSS animations to simulate the 90s feel
- Do NOT add a real visitor counter — use a static fake number for the 1999 theme
- Keep the wall to 50 posts per page, no edit/delete for MVP
- The 3 themes are the ONLY themes for this sprint — no theme builder or custom colors
- Do NOT add media/blog/music/events tabs yet — only Wall and Posts tabs for this sprint

---

## Post-Sprint Handoff

Update ROADMAP.md:
- Under Sprint 16, add: "Profile screen rebuilt with MySpace 3-column layout, 3 retro themes, guestbook wall, extended profile fields"
- Move "Custom Profiles" to Done if widget MVP is complete, or keep in Upcoming for drag-and-drop builder
- Add note: "Profile themes: Terminal, 1999 GeoCities, Windows XP Aero"
