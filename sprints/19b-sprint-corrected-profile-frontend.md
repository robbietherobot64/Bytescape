# Sprint 19b — Corrected Modular Profile (Frontend)

**Target:** `bytescape-frontend/` (frontend-executor)

---

## Background

Sprint 18b built a generic 12-column flow grid where widgets stack vertically like a dashboard. The user wants a **Wix-style page builder**: widgets are draggable and resizable on a fixed grid, preserving the classic profile structure as the default layout.

**What Sprint 18b got wrong:**
- Banner, avatar, and about info were separate widgets instead of one overlaid header widget
- Used a CSS flow grid instead of a fixed-position drag/resize grid
- No concept of sidebars or expansion zones
- Posts and wall were separate widgets instead of tabs inside a navigation module

**What Sprint 19b must build:**
- `react-grid-layout` with 20 columns and drag/resize
- One `WidgetProfileHeader` containing banner + overlaid avatar + name + bio + chips + stats
- One `WidgetNavigation` with tabs (Wall default, Posts) rendering content inside
- Classic profile structure as default: friends sidebar left, following sidebar right, header center, navigation below header
- Empty outer expansion zones on far left and far right
- All widgets draggable + resizable with min dimensions
- Reuse individual widget components from Sprint 18b where possible

---

## Architecture

### Grid System

Use `react-grid-layout` with these settings:
- `cols={20}` — 20-column grid for fine control
- `rowHeight={10}` — 10px per row
- `width={window.innerWidth}` — full screen width
- `isDraggable={editMode}` — only draggable in edit mode
- `isResizable={editMode}` — only resizable in edit mode
- `compactType={null}` — no auto-compaction (items stay where placed, like Wix)
- `preventCollision={true}` — prevent overlap
- `margin={[16, 16]}` — 16px gap between widgets

### 5 Conceptual Zones (default placement, not enforced)

| Zone | Columns | Default Content |
|------|---------|----------------|
| Left outer | 0–2 (3 cols) | Empty (expansion slot) |
| Left sidebar | 3–5 (3 cols) | Friends widget |
| Center | 6–13 (8 cols) | Header widget + Navigation widget |
| Right sidebar | 14–16 (3 cols) | Following widget |
| Right outer | 17–19 (3 cols) | Empty (expansion slot) |

### Default Layout (new users)

```typescript
const DEFAULT_LAYOUT: Layout[] = [
  { i: 'header', x: 3, y: 0, w: 8, h: 25, minW: 4, minH: 20 },
  { i: 'friends', x: 0, y: 0, w: 3, h: 40, minW: 2, minH: 15 },
  { i: 'following', x: 11, y: 0, w: 3, h: 40, minW: 2, minH: 15 },
  { i: 'navigation', x: 3, y: 25, w: 8, h: 50, minW: 4, minH: 30 },
];
```

Height values are in `rowHeight` units (10px each). So header = 250px, navigation = 500px, sidebars = 400px.

**Note:** `react-grid-layout` stores layouts as `Layout[]` with `{i, x, y, w, h, minW, minH, maxW, maxH}`. The `i` matches `widget.id`.

---

## Required Changes

### 1. Install react-grid-layout

```bash
cd bytescape-frontend && npm install react-grid-layout
```

Also install `@types/react-grid-layout` if using TypeScript strict mode.

### 2. Update `api.ts` types

**File:** `src/utils/api.ts`

Update `Widget` interface to use grid coordinates:

```typescript
export interface Widget {
  id: string;
  widget_type: WidgetType;
  x: number;
  y: number;
  w: number;
  h: number;
  data: Record<string, unknown>;
  theme_id: string;
}
```

Remove `col_span` — no longer used.

### 3. Create `WidgetProfileHeader` (MERGED widget)

**File:** `src/components/profile/widgets/WidgetProfileHeader.tsx`

This replaces Sprint 18b's separate `WidgetBanner`, `WidgetAvatarName`, `WidgetAbout`, and `WidgetStats`.

**Structure:**
```
<div className="widget-profile-header">
  {/* Banner image fills the entire widget background */}
  <div className="profile-header-banner" style={{ backgroundImage: ... }}>
    {/* Edit overlay for banner upload (editMode only) */}
  </div>

  {/* Content overlaid on bottom of banner */}
  <div className="profile-header-content">
    <div className="profile-header-main">
      {/* Avatar (click to upload in editMode) */}
      <div className="profile-avatar">
        <img ... />
        {editMode && <div className="profile-avatar-edit-overlay">Edit</div>}
      </div>

      {/* Name, handle, bio */}
      <div className="profile-header-info">
        {editMode ? (
          <input className="profile-edit-input" value={...} ... />
        ) : (
          <h1 className="profile-display-name">{displayName}</h1>
        )}
        <div className="profile-handle">@{username}</div>
        {editMode ? <textarea ... /> : <div className="profile-bio">{bio}</div>}
      </div>
    </div>

    {/* Detail chips row */}
    <div className="profile-details">
      {location && <span className="profile-chip">📍 {location}</span>}
      {birthday && <span className="profile-chip">🎂 {birthday}</span>}
      {age && <span className="profile-chip">{age} years old</span>}
      {occupation && <span className="profile-chip">💼 {occupation}</span>}
      {relationship_status && <span className="profile-chip">❤️ {relationship_status}</span>}
      {pronouns && <span className="profile-chip">🏷️ {pronouns}</span>}
      {website && <a className="profile-chip profile-chip-link" ...>{website}</a>}
      {interests.length > 0 && <span className="profile-chip">⭐ {interests.join(', ')}</span>}
    </div>

    {/* Stats row */}
    <div className="profile-stats">
      <span className="profile-stat"><strong>{posts_count}</strong> posts</span>
      <span className="profile-stat"><strong>{followers_count}</strong> followers</span>
      <span className="profile-stat"><strong>{following_count}</strong> following</span>
    </div>
  </div>
</div>
```

**Key behaviors:**
- Banner is the **background** of the entire widget (position: absolute, inset: 0, z-index: 0)
- Content sits on top with a translucent dark gradient for readability
- Avatar overlaps the bottom edge of the banner (negative margin or padding-top on content)
- All fields optional. If no data, show only: blank banner, blank avatar placeholder, username, handle
- If content is sparse, widget height is determined by content (auto-height inside the grid cell)
- In edit mode: click avatar to upload, click banner to upload, inline inputs for name/bio

**Min dimensions:**
- If profile has NO extra data (bare): `minW: 4` (20% of 20 cols)
- If profile HAS data (chips, bio, etc.): `minW: 6` (30% of 20 cols)
- `minH: 20` (200px)

The frontend must detect if the profile has "extra content" (bio, location, etc.) and set `minW` accordingly on the layout item.

### 4. Create `WidgetNavigation` (tabbed module)

**File:** `src/components/profile/widgets/WidgetNavigation.tsx`

A single widget containing browser-style tabs + tab content below.

**Tabs:**
- **Wall** (default, first tab)
- **Posts**

**Content area:**
- Wall tab: renders `<ProfileWall />` (reuses existing component from Sprint 18b)
- Posts tab: renders `<ProfilePosts />` (reuses existing component from Sprint 18b)

**Props:**
```typescript
interface Props {
  profile: ProfileData;
  isOwnProfile: boolean;
  isFollowing: boolean;
}
```

The widget fetches its own data via API calls (same as Sprint 18b widgets).

**Min dimensions:** `minW: 4`, `minH: 30` (300px)

### 5. Update `ProfileGrid` to use react-grid-layout

**File:** `src/components/profile/ProfileGrid.tsx`

Replace the CSS flow grid with `react-grid-layout`:

```tsx
import { Responsive, WidthProvider } from 'react-grid-layout';
const ResponsiveGridLayout = WidthProvider(Responsive);

// ...

<ResponsiveGridLayout
  className="profile-grid"
  cols={{ lg: 20, md: 20, sm: 1, xs: 1, xxs: 1 }}
  rowHeight={10}
  layouts={{ lg: layouts }}
  isDraggable={editMode}
  isResizable={editMode}
  compactType={null}
  preventCollision={true}
  margin={[16, 16]}
  onLayoutChange={(newLayout) => onLayoutChange(newLayout)}
>
  {widgets.map(widget => (
    <div key={widget.id} className="widget-card" data-grid={{
      x: widget.x, y: widget.y, w: widget.w, h: widget.h,
      minW: getMinW(widget), minH: getMinH(widget),
    }}>
      {renderWidget(widget)}
    </div>
  ))}
</ResponsiveGridLayout>
```

**Helper functions for min dimensions:**
```typescript
function getMinW(widget: Widget): number {
  if (widget.widget_type === 'profile_header') {
    // Check if profile has extra data
    const hasExtra = profile.bio || profile.location || profile.occupation || profile.interests.length > 0;
    return hasExtra ? 6 : 4; // 30% vs 20%
  }
  return 2; // 10% for all other widgets
}

function getMinH(widget: Widget): number {
  switch (widget.widget_type) {
    case 'profile_header': return 20; // 200px
    case 'navigation': return 30; // 300px
    case 'friends': return 15; // 150px
    case 'following': return 15;
    default: return 10; // 100px
  }
}
```

### 6. Update `ProfileScreen.tsx`

**File:** `src/screens/ProfileScreen.tsx`

- Replace old 3-column layout with `ProfileGrid` (react-grid-layout)
- Remove `activeTab` state — tabs are inside `WidgetNavigation`
- Generate default layout with 4 widgets (header, friends, following, navigation) when `widget_layout` is empty
- Convert `Widget[]` from backend to `react-grid-layout` `Layout[]` format
- Pass `editMode` to `ProfileGrid`
- Keep `ProfileToolbar` from Sprint 18b (reuse)
- Keep theme system from Sprint 18b (reuse)

### 7. Keep reusable Sprint 18b widgets

These Sprint 18b widgets are fine — just update their container CSS to work inside `react-grid-layout` grid cells:

- `WidgetFriends.tsx` — keep, reuse
- `WidgetFollowing.tsx` — keep, reuse
- `WidgetMusicPlayer.tsx` — keep, reuse
- `WidgetPhotoGallery.tsx` — keep, reuse
- `WidgetCustomLinks.tsx` — keep, reuse
- `WidgetStatus.tsx` — keep, reuse
- `WidgetThemeEditor.tsx` — keep, reuse
- `ProfileToolbar.tsx` — keep, reuse

### 8. Add react-grid-layout CSS

**File:** `src/styles.css`

Import react-grid-layout styles:

```css
@import 'react-grid-layout/css/styles.css';
@import 'react-resizable/css/styles.css';
```

Or add them via JS import in ProfileGrid.tsx:
```typescript
import 'react-grid-layout/css/styles.css';
import 'react-resizable/css/styles.css';
```

Add custom styles:
```css
.profile-grid {
  position: relative;
  width: 100%;
  min-height: 100vh;
}

/* Widget card base */
.react-grid-item {
  background: var(--widget-bg, var(--bg-secondary));
  border: var(--widget-border, 1px solid var(--border-color));
  border-radius: var(--widget-radius, 4px);
  color: var(--widget-text, var(--text-primary));
  overflow: hidden;
}

/* Editing mode */
.react-grid-item.react-grid-placeholder {
  background: rgba(0, 255, 65, 0.1) !important;
  border: 2px dashed var(--accent) !important;
}

.react-resizable-handle {
  filter: brightness(1.5);
}
```

### 9. Remove Sprint 18b flow grid CSS

**File:** `src/styles.css`

Remove these Sprint 18b styles:
- `.profile-grid` (old CSS flow grid version)
- `.widget-card` (old version)
- `.widget-editing` (old version)
- Any grid-template-columns styles that were for the flow grid

Keep the widget-specific styles (`.widget-banner`, `.widget-avatar-name`, etc.) and theme CSS.

### 10. Mobile responsive

`react-grid-layout` handles this via breakpoints. On `sm` (< 768px), collapse to 1 column:

```typescript
<ResponsiveGridLayout
  breakpoints={{ lg: 1200, md: 900, sm: 768, xs: 480, xxs: 0 }}
  cols={{ lg: 20, md: 20, sm: 1, xs: 1, xxs: 1 }}
  // ...
>
```

On mobile (1 column), all widgets stack vertically full-width. Drag/resize disabled.

---

## Files to Modify

| File | Changes |
|------|---------|
| `package.json` | Add `react-grid-layout` dependency |
| `src/utils/api.ts` | Update `Widget` interface: remove `col_span`, add `x, y, w, h` |
| `src/screens/ProfileScreen.tsx` | Replace flow grid with react-grid-layout; remove `activeTab`; update default layout generation |
| `src/components/profile/ProfileGrid.tsx` | **Rewrite** — use `react-grid-layout` ResponsiveGridLayout |
| `src/components/profile/widgets/WidgetProfileHeader.tsx` | **New** — merged banner + avatar + name + bio + chips + stats |
| `src/components/profile/widgets/WidgetNavigation.tsx` | **New** — tabbed module with Wall/Posts |
| `src/styles.css` | Add react-grid-layout styles; remove old flow grid styles; keep widget-specific styles |
| `src/components/profile/widgets/WidgetBanner.tsx` | **Delete** — merged into WidgetProfileHeader |
| `src/components/profile/widgets/WidgetAvatarName.tsx` | **Delete** — merged into WidgetProfileHeader |
| `src/components/profile/widgets/WidgetAbout.tsx` | **Delete** — merged into WidgetProfileHeader |
| `src/components/profile/widgets/WidgetStats.tsx` | **Delete** — merged into WidgetProfileHeader |

## Files to Keep (from Sprint 18b, no changes needed)

- `src/components/profile/widgets/WidgetFriends.tsx`
- `src/components/profile/widgets/WidgetFollowing.tsx`
- `src/components/profile/widgets/WidgetMusicPlayer.tsx`
- `src/components/profile/widgets/WidgetPhotoGallery.tsx`
- `src/components/profile/widgets/WidgetCustomLinks.tsx`
- `src/components/profile/widgets/WidgetStatus.tsx`
- `src/components/profile/ProfileToolbar.tsx`
- `src/components/profile/WidgetThemeEditor.tsx`

## Verification

- `npm run build` passes with zero errors
- Profile loads with default layout (header center, friends left, following right, navigation below header)
- Banner image is background of header widget, avatar/info overlaid on bottom
- Wall tab shows by default in navigation widget
- Posts tab shows when clicked
- Edit mode shows drag handles and resize handles on all widgets
- Friends and Following sidebars populate from API (Sprint 17a)
- Mobile (< 768px) collapses to single column

## Boundaries

- Do NOT implement custom HTML widget (future)
- Do NOT implement drag-and-drop from a palette — use "Add Widget" dropdown in toolbar
- Do NOT implement outer-zone widgets in default layout — they start empty
- Keep existing widget theme system from Sprint 18b
- Do NOT change backend API beyond Sprint 19a (x/y/w/h coordinates)

## Post-Sprint Handoff

- Update `ROADMAP.md`: mark profile rebuild as DONE
- Update `user-feedback.md`: mark profile items as done
- Next sprint candidate: photo gallery backend upload, or drag-and-drop palette, or custom HTML widget
