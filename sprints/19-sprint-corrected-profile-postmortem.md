# Sprint 19 — Corrected Modular Profile Post-Mortem

## What was built

### Sprint 19a (Backend)
- Updated `WidgetConfig` struct: replaced `col_span: u8` with `x, y, w, h: u8` (grid coordinates for react-grid-layout)
- Added graceful deserialization fallback in `build_profile_response` — old `col_span` format logs a warning and returns empty Vec `[]`, which triggers the frontend to generate the default layout

### Sprint 19b (Frontend)
- **Installed `react-grid-layout`** — drag-and-resize grid system
- **Created `WidgetProfileHeader`** — single widget containing banner (background) + overlaid avatar + name + handle + bio + detail chips + stats row. All optional fields. Banner is `position: absolute` background, content sits on top with translucent gradient. Edit mode supports click-to-upload for avatar and banner, inline inputs for name/bio.
- **Created `WidgetNavigation`** — tabbed module with Wall (default) and Posts tabs. Content renders inside the widget below tabs. Reuses `ProfileWall` and `ProfilePosts` components.
- **Rewrote `ProfileGrid`** — uses `react-grid-layout` ResponsiveGridLayout with 20 columns, `compactType={null}`, `preventCollision={true}`. Drag/resize only in edit mode. Supports 5 conceptual zones.
- **Default layout** (classic profile structure):
  - Header: x=3, y=0, w=8, h=25 (center column)
  - Friends: x=0, y=0, w=3, h=40 (left sidebar)
  - Following: x=11, y=0, w=3, h=40 (right sidebar)
  - Navigation: x=3, y=25, w=8, h=50 (center, below header)
  - Left outer (0–2) and right outer (17–19) are empty expansion slots
- **Updated `ProfileScreen`** — removed old 3-column grid and `activeTab` state. Uses `ProfileGrid` + `ProfileToolbar`. Generates default layout when empty.
- **Updated `api.ts`** — `Widget` interface now has `x, y, w, h` instead of `col_span`
- **Deleted Sprint 18b widgets** — `WidgetBanner`, `WidgetAvatarName`, `WidgetAbout`, `WidgetStats`, `WidgetWall`, `WidgetPosts` (all merged into header or navigation)
- **Kept Sprint 18b widgets** — `WidgetFriends`, `WidgetFollowing`, `WidgetMusicPlayer`, `WidgetPhotoGallery`, `WidgetCustomLinks`, `WidgetStatus`, `ProfileToolbar`, `WidgetThemeEditor`
- **CSS** — removed flow grid styles, added react-grid-layout styles with CSS variable support for widget themes
- **Mobile** — collapses to single column below 768px via react-grid-layout breakpoints

## Decisions made

- **react-grid-layout over custom CSS grid** — gives us drag/resize/collision detection out of the box, closest to Wix experience
- **20 columns** — fine-grained control; header can be 8 cols (40%), sidebars 3 cols (15%), outer zones 3 cols each
- **One header widget** — merged everything the user asked for (banner + avatar + info + chips + stats) into a single overlaid widget, matching the fixed layout from earlier sprints but now draggable/resizable
- **Navigation widget** — replaces the old tab bar; tabs are inside a widget so they can be moved, resized, or deleted like any other widget
- **Graceful fallback** — old `col_span` data from Sprint 18b won't crash; it just returns empty layout and regenerates defaults
- **Min dimensions** — header minW=4 (bare) or 6 (with data), sidebars minW=2, navigation minW=4

## What is NOT working yet

- **Outer expansion slots** — exist in the grid but start empty. Users can drag widgets there in edit mode.
- **Drag-and-drop from palette** — "Add Widget" dropdown in toolbar still inserts at a fixed position; user must drag to reposition
- **Photo gallery upload** — still stores URLs in `widget.data`, no backend upload endpoint
- **Custom HTML widget** — future feature, not MVP
- **Widget data editing persistence** — some widgets (custom links, music player) store content in `widget.data` which requires Save to persist

## Known issues from user-feedback addressed

- **#62** Wider columns — sidebars are now 3 cols (15%) each, part of 20-col grid
- **#66** Avatar editing — part of `WidgetProfileHeader`, supports click-to-upload in edit mode
- **#68** Add/remove chips — REMOVED; About info is static display in header widget, editable inline in edit mode
- **#69** Custom sections — now possible via CustomLinks, Status, PhotoGallery, MusicPlayer widgets placed in outer zones or anywhere
- **#70** Birthday shown — visible as a chip in header widget
- **#72** Following avatars — `WidgetFollowing` shows avatars (reused from Sprint 18b)
- **#74** Wall persistence — `WidgetNavigation` embeds `ProfileWall` which uses API
- **#79** Interests — shown as chip in header widget, editable inline
- **#81** Header upload — `WidgetProfileHeader` supports banner upload in edit mode

## Verification

- `cargo build`: PASS (63 warnings, 0 errors)
- `cargo test`: 14/14 pass
- `npm run build` (frontend): PASS (zero errors, chunk size warnings only)

## Post-Sprint Q&A

1. **What did you think of the result?** — Does the react-grid-layout feel like Wix? Is the header widget correctly overlaid? Can you drag/resize widgets in edit mode?

2. **What should we change about the process?** — Sprint 19b required deleting Sprint 18b work. Should we have done a smaller proof-of-concept first before building the full widget system?

3. **What should the next sprint focus on?**
   - A) Drag-and-drop from palette (drag widgets from a sidebar onto the grid)
   - B) Backend photo gallery upload endpoint
   - C) Fix remaining user-feedback issues (post actions, Lemmy username/formatting)
   - D) Custom HTML widget
   - E) Something else entirely (Matrix chat, Event improvements, etc.)
