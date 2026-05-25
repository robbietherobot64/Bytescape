# Sprint 18 — Modular Profile Widget Grid Post-Mortem

## What was built

### Sprint 18a (Backend)
- Migration `014_widget_layout.sql` — added `widget_layout` and `widget_themes` JSONB columns to `users`
- Updated `UserRow::update_profile()` to accept optional `widget_layout`/`widget_themes` params with COALESCE
- Added `WidgetConfig` and `WidgetTheme` serde structs to `api/profile.rs`
- Updated `ProfileResponse` to include `widget_layout` and `widget_themes`
- Updated `UpdateProfileRequest` to accept them on PUT
- Migration registered in `db/mod.rs`

### Sprint 18b (Frontend)
- **13 new widget components** in `components/profile/widgets/`: Banner, AvatarName, About, Stats, Posts, Friends, Following, Wall, MusicPlayer, PhotoGallery, CustomLinks, Status (+ widgetTypes.ts)
- **ProfileGrid** — CSS Grid `repeat(12, 1fr)`, maps widgets to typed components, resolves theme CSS vars, editing mode (dashed borders, move up/down, delete, config)
- **ProfileToolbar** — Edit/Preview/Save/Cancel/Add Widget buttons (own profile only)
- **WidgetThemeEditor** modal — color pickers, border radius, font family, padding, shadow, save as named reusable theme
- **ProfileScreen rewrite** — replaced old 3-column layout + tabs with ProfileGrid + ProfileToolbar. Removed `activeTab`, `editing` form. Manages `editMode`, `previewMode`, `layout`, `themes` state. Auto-generates DEFAULT_LAYOUT when empty. Saves via PUT /api/profile/me
- **CSS** — `.profile-grid`, `.widget-card`, `.widget-editing`, mobile responsive single-column collapse, removed old `.profile-layout` grid styles
- **Types** — `Widget`, `WidgetTheme`, `WidgetData` added to `api.ts`; `ProfileData` updated

### Bugfix (my fix)
- Fixed axum 0.7 routing syntax in `bluesky_chat.rs` — changed `:id` to `{id}` (was causing server crash on startup)

### Sidebar width fix
- Changed `.profile-layout` from `200px | content | 200px` to `260px | content | 260px`

## Decisions made

- **12-column grid** — easiest to implement, prevents overlap, mobile collapses cleanly to single column
- **Move up/down instead of drag-and-drop** — deferred complex reordering to next sprint. Simple array swap.
- **col_span dropdown instead of resize handle** — simplest possible approach for MVP
- **Widgets get theme CSS vars** — each widget reads its theme from the `themes` array and applies `--widget-bg`, `--widget-border`, etc. inline on the wrapper div. Clean overrides without custom CSS.
- **Default layout** — auto-generated when `widget_layout` is `[]` so existing users see a reasonable profile without manual setup
- **Edit mode saves everything at once** — clicking Save PUTs both the profile fields AND the widget layout/themes together
- **Preview mode** — toggle to see how profile looks to others without saving

## What is NOT working yet

- Drag-and-drop widget reordering (Sprint 19)
- Direct col_span resize handles (Sprint 19)
- Backend photo gallery upload (frontend stores URLs in `widget.data` for now)
- Custom CSS override per widget (Sprint 19+)
- Widget-specific data editing persistence for some widgets (e.g. CustomLinks data is in `widget.data` but needs Save to persist)
- Some widget content API may still need runtime verification (posts, friends, following were fixed in Sprint 17a but music player embed domain allowlists may need checking)

## Known issues from user-feedback

Items addressed:
- **#62** Wider columns — fixed by changing to 260px each side
- **#66** Avatar editing — now part of `WidgetAvatarName` widget with upload in edit mode
- **#68** Add/remove chips — REMOVED entirely; About widget shows all chips inline without add/remove
- **#69** Custom sections — now possible via CustomLinks, Status, PhotoGallery, MusicPlayer widgets
- **#70** Birthday shown — part of `WidgetAbout` now
- **#72** Following avatars — `WidgetFollowing` shows avatars
- **#74** Wall persistence — `WidgetWall` uses API (was fixed in earlier sprint)
- **#79** Interests — editable in About widget
- **#81** Header upload — Banner widget supports upload

Still outstanding from feedback:
- **Post actions** (#39) — not addressed
- **SoundCloud/YouTube Music embeds** (#44) — music player widget exists but may need domain allowlist
- **Lemmy username** (#25) — backend issue
- **Lemmy post formatting** (#28) — UI issue

## Files changed

Backend:
- `migrations/014_widget_layout.sql` (new)
- `src/db/users.rs`
- `src/api/profile.rs`
- `src/db/mod.rs`

Frontend:
- `src/utils/api.ts`
- `src/screens/ProfileScreen.tsx`
- `src/styles.css`
- `src/components/profile/widgetTypes.ts` (new)
- `src/components/profile/ProfileGrid.tsx` (new)
- `src/components/profile/ProfileToolbar.tsx` (new)
- `src/components/profile/WidgetThemeEditor.tsx` (new)
- `src/components/profile/widgets/WidgetBanner.tsx` (new)
- `src/components/profile/widgets/WidgetAvatarName.tsx` (new)
- `src/components/profile/widgets/WidgetAbout.tsx` (new)
- `src/components/profile/widgets/WidgetStats.tsx` (new)
- `src/components/profile/widgets/WidgetPosts.tsx` (new)
- `src/components/profile/widgets/WidgetFriends.tsx` (new)
- `src/components/profile/widgets/WidgetFollowing.tsx` (new)
- `src/components/profile/widgets/WidgetWall.tsx` (new)
- `src/components/profile/widgets/WidgetMusicPlayer.tsx` (new)
- `src/components/profile/widgets/WidgetPhotoGallery.tsx` (new)
- `src/components/profile/widgets/WidgetCustomLinks.tsx` (new)
- `src/components/profile/widgets/WidgetStatus.tsx` (new)

Bugfix:
- `src/api/bluesky_chat.rs`

## Verification

- `cargo build`: PASS (63 warnings, 0 errors)
- `cargo test`: 14/14 pass
- `npm run build` (frontend): PASS (build completes, warnings only about chunk size and dynamic imports)
- Server starts cleanly after fix

## Post-Sprint Q&A

1. **What did you think of the result?** — Does the widget grid feel right? Are the widgets well-sized? Is editing intuitive?

2. **What should we change about the process?** — Sprint 18b was large (13 widget components + grid + toolbar + theme editor). Should we split widget-heavy sprints into smaller chunks?

3. **What should the next sprint focus on?** — Options:
   - Sprint 19: Drag-and-drop reordering with @dnd-kit + resize handles
   - Sprint 19b: Backend photo gallery upload + widget data persistence
   - Sprint 20: Fix remaining user-feedback issues (post actions, Lemmy username, embeds)
   - Or something else entirely (Matrix chat, Event improvements, etc.)
