# Sprint 18b — Modular Profile Widget Grid (Frontend)

**Target:** `bytescape-frontend/` (frontend-executor)

---

## Background

The profile screen is being rebuilt into a fully modular widget grid. Users can add, remove, resize, reorder, and theme individual widgets. This sprint implements the frontend UI for the widget system.

Sprint 18a (backend) adds `widget_layout` and `widget_themes` JSONB columns to the `users` table and exposes them via GET/PUT `/api/profile/me`. This sprint consumes that data.

---

## Architecture

### ProfileScreen structure (remove old 3-column grid)

Old layout: `grid-template-columns: 260px 1fr 260px` with hardcoded sidebar components.

New layout: a CSS Grid container that renders widgets from `widget_layout`. Each widget occupies `col_span` columns out of 12.

```
ProfileScreen
  ├── ProfileToolbar (edit/preview/save buttons)
  └── ProfileGrid
        ├── WidgetBanner
        ├── WidgetAbout
        ├── WidgetStats
        ├── WidgetPosts
        ├── WidgetFriends
        ├── WidgetFollowing
        ├── WidgetWall
        ├── WidgetMusicPlayer
        ├── WidgetPhotoGallery
        └── WidgetCustomLinks
```

### Widget interface

```typescript
interface Widget {
  id: string;
  widget_type: WidgetType;
  col_span: number; // 1–12
  data: Record<string, unknown>;
  theme_id: string;
}

type WidgetType =
  | 'banner'
  | 'avatar_name'   // name + avatar + bio — single widget
  | 'about'         // chips: location, age, occupation, etc.
  | 'stats'         // posts/followers/following counts
  | 'posts'
  | 'friends'
  | 'following'
  | 'wall'
  | 'music_player'
  | 'photo_gallery'
  | 'custom_links'
  | 'status';

interface ProfileWidgetThemes {
  themes: WidgetTheme[];
}

interface WidgetTheme {
  id: string;
  name: string;
  background?: string;
  border_color?: string;
  border_radius?: string;
  text_color?: string;
  font_family?: string;
  padding?: string;
  shadow?: string;
}
```

### Default layout for new users

When `widget_layout` is empty `[]`, the frontend generates a default layout:

```javascript
const DEFAULT_LAYOUT: Widget[] = [
  { id: 'banner', widget_type: 'banner', col_span: 12, data: {}, theme_id: 'default' },
  { id: 'avatar_name', widget_type: 'avatar_name', col_span: 4, data: {}, theme_id: 'default' },
  { id: 'about', widget_type: 'about', col_span: 4, data: {}, theme_id: 'default' },
  { id: 'stats', widget_type: 'stats', col_span: 4, data: {}, theme_id: 'default' },
  { id: 'posts', widget_type: 'posts', col_span: 8, data: {}, theme_id: 'default' },
  { id: 'wall', widget_type: 'wall', col_span: 4, data: {}, theme_id: 'default' },
  { id: 'friends', widget_type: 'friends', col_span: 6, data: {}, theme_id: 'default' },
  { id: 'following', widget_type: 'following', col_span: 6, data: {}, theme_id: 'default' },
];
```

Default themes:

```javascript
const DEFAULT_THEMES: WidgetTheme[] = [
  { id: 'default', name: 'Default', border_radius: '4px', padding: '16px' },
  { id: 'terminal', name: 'Terminal', background: '#111', border_color: '#1a4a1a', text_color: '#00ff41', font_family: 'var(--font-mono)', border_radius: '0px' },
  { id: 'geocities', name: '1999', background: '#000033', border_color: '#ff00ff', text_color: '#ffffff', font_family: 'Comic Sans MS', border_radius: '0px', shadow: '0 0 12px #ff00ff' },
  { id: 'aero', name: 'Aero', background: 'rgba(255,255,255,0.15)', border_color: 'rgba(255,255,255,0.3)', text_color: '#333', border_radius: '8px', shadow: '0 4px 12px rgba(0,0,0,0.1)' },
]
```

---

## Required Changes

### 1. Create `Widget` types in `api.ts`

**File:** `src/utils/api.ts` (after `FriendView`)

```typescript
export interface Widget {
  id: string;
  widget_type: string;
  col_span: number;
  data: Record<string, unknown>;
  theme_id: string;
}

export interface WidgetTheme {
  id: string;
  name: string;
  background?: string;
  border_color?: string;
  border_radius?: string;
  text_color?: string;
  font_family?: string;
  padding?: string;
  shadow?: string;
}

export interface WidgetData {
  // Banner: { image_url, editable }
  // MusicPlayer: { url, service }
  // PhotoGallery: { photos: string[] }
  // CustomLinks: { links: { label, url }[] }
  // Status: { text }
  [key: string]: unknown;
}
```

Also update `ProfileData` interface to include `widget_layout` and `widget_themes`:

```typescript
export interface ProfileData {
  // ... existing fields ...
  widget_layout: Widget[];
  widget_themes: WidgetTheme[];
}
```

### 2. Create `ProfileGrid` component

**File:** `src/components/profile/ProfileGrid.tsx`

- Receives `widgets: Widget[]`, `themes: WidgetTheme[]`, `profile: ProfileData`, `editing: boolean`, `onLayoutChange`
- Renders a CSS Grid container: `display: grid; grid-template-columns: repeat(12, 1fr); gap: 16px;`
- Maps over `widgets` and renders the appropriate widget component by `widget_type`
- Each child is wrapped in a `div` with inline styles:
  - `grid-column: span {col_span}`
  - `--widget-bg`, `--widget-border`, etc. from the resolved theme (look up `theme_id` in `themes` array)
- If `editing === true`, each widget wrapper gets:
  - A dashed border
  - A `×` delete button (top-right, absolute)
  - A `⚙` (theme) button (top-right, next to ×)
  - A left-side drag handle to move

### 3. Create individual widget components

**Directory:** `src/components/profile/widgets/`

#### `WidgetBanner.tsx`
- Banner image with bottom-anchored content
- Reuses existing `ProfileHeader.tsx` banner CSS but packaged as a standalone widget
- In edit mode: click to upload via `profileApi.uploadHeader()`

#### `WidgetAvatarName.tsx`
- Avatar image, display name, @handle, bio text
- In edit mode: click avatar to upload via `profileApi.uploadAvatar()`
- Name/bio editable inline (input fields replacing display)

#### `WidgetAbout.tsx`
- Renders chips from profile fields: location, age, birthday, occupation, relationship, pronouns, website, interests
- NOT deletable/addable (per user feedback — no add/remove chips)
- Each chip is a `div` with the theme's styling
- In edit mode: inline editing of each field (text inputs replacing chip text)

#### `WidgetStats.tsx`
- Horizontal row: posts_count, followers_count, following_count as large numbers with labels
- API-backed (data from `profile` prop, no extra fetch)

#### `WidgetPosts.tsx`
- Reuses existing `ProfilePosts.tsx`
- API-backed: calls `profileApi.feed(username)`
- Wraps in a widget card with theme styling

#### `WidgetFriends.tsx`
- Reuses existing `ProfileSidebarLeft.tsx` logic
- API-backed: calls `profileApi.friends(username)`
- Renders as a vertical list (or a grid if space allows)

#### `WidgetFollowing.tsx`
- Reuses existing `ProfileSidebarRight.tsx` logic
- API-backed: calls `profileApi.following(username)`
- Shows avatars (user requested this)

#### `WidgetWall.tsx`
- Reuses existing `ProfileWall.tsx`
- API-backed: calls `profileApi.wall(username)`

#### `WidgetMusicPlayer.tsx`
- Accepts `data: { url, service }`
- Supports: Spotify (iframe), Bandcamp (iframe), SoundCloud (iframe), YouTube Music (not supported — maybe just link), Apple Music (not supported)
- Render based on URL pattern matching
- Example Spotify: `<iframe src="https://open.spotify.com/embed/track/{id}" ...>`
- Example Bandcamp: `<iframe src="https://bandcamp.com/EmbeddedPlayer/track={id}/size=large/..." ...>`

#### `WidgetPhotoGallery.tsx`
- Accepts `data: { photos: string[] }`
- Renders a grid of thumbnails
- Click to lightbox (full-screen viewer)
- In edit mode: "+ Add Photo" button → file picker → `FormData` POST to `/api/profile/me/gallery` (backend not in scope for this sprint, save URL in `widget.data` for now)

#### `WidgetCustomLinks.tsx`
- Accepts `data: { links: { label, url }[] }`
- Renders as a vertical list with external link icons
- In edit mode: add/edit/delete rows

#### `WidgetStatus.tsx`
- Simple text status/mood line
- Accepts `data: { text }`
- Replaces the current "relationship status" — actually we should keep relationship status in About widget and make Status its own thing

### 4. Create `ProfileToolbar` component

**File:** `src/components/profile/ProfileToolbar.tsx`

Only shown when `is_own_profile`:
- **View mode**: "Edit Profile" button (pen icon)
- **Edit mode**:
  - "Preview" button (eye icon) — shows how the profile looks to others
  - "Save" button — PUT `/api/profile/me` with updated `widget_layout` and `widget_themes`
  - "Cancel" button — discards all changes, reverts to last saved layout
  - "+ Add Widget" dropdown — opens a palette of available widget types

### 5. Create `WidgetThemeEditor` modal

**File:** `src/components/profile/WidgetThemeEditor.tsx`

- Triggered by clicking `⚙` on a widget in edit mode, OR by selecting "New Theme" from a theme dropdown
- UI controls for each theme property:
  - Background color picker
  - Border color picker
  - Border radius slider (0–24px)
  - Text color picker
  - Font family dropdown (system, mono, retro, Comic Sans)
  - Padding slider (0–40px)
  - Shadow toggle + color picker
- "Save Theme" → saves as a named reusable theme (appears in dropdown)
- "Apply to this widget only" or "Apply to all widgets of this type"

### 6. Rewrite `ProfileScreen.tsx`

**File:** `src/screens/ProfileScreen.tsx`

- Remove hardcoded grid layout: `profile-layout` with `profile-sidebar-left` + `profile-center` + `profile-sidebar-right`
- Replace with `<ProfileGrid>` + `<ProfileToolbar>`
- State management:
  - `editMode: boolean` — toggles editing on/off
  - `previewMode: boolean` — toggles preview on/off (save button is disabled in preview)
  - `layout: Widget[]` — current layout state (local, not saved until user clicks Save)
  - `themes: WidgetTheme[]` — current themes state
  - For API-backed widgets: fetch their data separately and pass down as props (not stored in widget_layout)
- When profile loads: if `widget_layout` is empty `[]`, generate `DEFAULT_LAYOUT` + `DEFAULT_THEMES`
- On Save: PUT `/api/profile/me` with `{ widget_layout, widget_themes }`
- Remove old `activeTab` state and tab bar — widgets replace tabs. Posts/Wall are just two separate `WidgetPosts` + `WidgetWall` blocks.
- Remove `ProfileHeader` as a separate component — header becomes a widget too.
- On editing a content field (e.g., bio), update the profile state AND the local profile form, but only save on "Save".

### 7. Remove old profile CSS related to fixed layout

**File:** `src/styles.css`

- Remove `.profile-layout` grid definition (or keep it but make it generic for the page container, not the inner grid)
- Remove `.profile-center`, `.profile-sidebar-left`, `.profile-sidebar-right`
- Add `.profile-grid` CSS:
  ```css
  .profile-grid {
    display: grid;
    grid-template-columns: repeat(12, 1fr);
    gap: 16px;
    padding: 16px;
    max-width: 1000px;
    margin: 0 auto;
  }
  ```
- Add `.widget-card` CSS base styles:
  ```css
  .widget-card {
    background: var(--widget-bg, var(--bg-secondary));
    border: var(--widget-border, 1px solid var(--border-color));
    border-radius: var(--widget-radius, 4px);
    color: var(--widget-text, var(--text-primary));
    padding: var(--widget-padding, 16px);
    box-shadow: var(--widget-shadow, none);
    position: relative;
  }
  ```
- Add `.widget-editing` modifier for dashed borders, handles:
  ```css
  .widget-editing {
    outline: 2px dashed var(--accent);
    outline-offset: 2px;
  }
  ```

### 8. Mobile responsive: single-column collapse

**File:** `src/styles.css`

```css
@media (max-width: 900px) {
  .profile-grid {
    grid-template-columns: 1fr;
  }
}
```

When collapsed to 1 column:
- Every widget automatically spans full width
- Banner is still at top (first in widget list)
- Widgets stack vertically in the order they appear in `widget_layout`
- No drag handles shown on mobile (touch is too fiddly)

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/utils/api.ts` | Add `Widget`, `WidgetTheme`, `WidgetData` interfaces; add to `ProfileData` |
| `src/screens/ProfileScreen.tsx` | Complete rewrite: `ProfileGrid` + `ProfileToolbar`, state management, remove old tab logic |
| `src/components/profile/ProfileGrid.tsx` | NEW — grid container that maps widgets to typed components |
| `src/components/profile/ProfileToolbar.tsx` | NEW — edit/preview/save/add-widget toolbar |
| `src/components/profile/WidgetThemeEditor.tsx` | NEW — modal for customizing/saving widget themes |
| `src/components/profile/widgets/WidgetBanner.tsx` | NEW — banner widget |
| `src/components/profile/widgets/WidgetAvatarName.tsx` | NEW — avatar/name/bio widget |
| `src/components/profile/widgets/WidgetAbout.tsx` | NEW — detail chips widget |
| `src/components/profile/widgets/WidgetStats.tsx` | NEW — stats counter widget |
| `src/components/profile/widgets/WidgetPosts.tsx` | NEW — posts feed widget |
| `src/components/profile/widgets/WidgetFriends.tsx` | NEW — friends list widget |
| `src/components/profile/widgets/WidgetFollowing.tsx` | NEW — following list widget |
| `src/components/profile/widgets/WidgetWall.tsx` | NEW — wall/guestbook widget |
| `src/components/profile/widgets/WidgetMusicPlayer.tsx` | NEW — music embed widget |
| `src/components/profile/widgets/WidgetPhotoGallery.tsx` | NEW — photo grid widget |
| `src/components/profile/widgets/WidgetCustomLinks.tsx` | NEW — links list widget |
| `src/components/profile/widgets/WidgetStatus.tsx` | NEW — mood/status widget |
| `src/styles.css` | Add `.profile-grid`, `.widget-card`, `.widget-editing`, mobile CSS; remove old profile-layout grid |

## Verification

- `npm run build` (or `vite build`) must pass with zero errors
- Profile loads with default widget layout when no saved layout exists
- Edit mode shows dashed borders and edit controls on each widget
- Add Widget dropdown inserts new widget at bottom of layout
- Delete Widget removes it from layout
- Save persists layout to backend and exits edit mode
- Preview mode renders without edit chrome
- Mobile (< 900px) collapses to single column
- Posts, friends, following populate from API (Sprint 17a backend)

## Boundaries

- Do NOT implement drag-and-drop reordering for now — use "Move Up / Move Down" controls instead (simple swap in array)
- Do NOT implement backend photo gallery upload — just store URLs in widget.data
- Do NOT implement resizable col_span with a drag handle — use a dropdown in the widget config (1–12)
- Do NOT implement custom CSS override — UI theming only
- Do NOT change the existing `/api/profile/me` API contract beyond adding `widget_layout` and `widget_themes` (already handled by Sprint 18a)

## Post-Sprint Handoff

- Update `ROADMAP.md`: mark "Custom Profiles" as in-progress
- Update `user-feedback.md`: mark profile rebuild items as done
- Next sprint (19): Drag-and-drop widget reordering with `@dnd-kit`, widget resizing, photo gallery upload
