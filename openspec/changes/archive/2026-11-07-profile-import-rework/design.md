# Design — profile-import-rework

## Profile layout (current → new)

### Current state (verified in code)

- `ProfileScreen.tsx` `DEFAULT_LAYOUT`: 4 widgets — `nav` (x:0,w:5), `header`
  (x:5,w:10), `feed` (x:5,w:10), `interests` (x:15,w:5) — in a 20-column
  `react-grid-layout`.
- `ProfileGrid.tsx`: `cols={{ lg: 20, md: 20 }}`, `compactType={null}`,
  `preventCollision={true}`, `margin={[16,16]}`.
- `.profile-layout` CSS: `grid-template-columns: 260px minmax(0,600px) 260px;
  justify-content: center`. The 600px center column is the crush point — the
  widget grid is designed for ~1200px but capped at 600px.
- `ProfileSidebarLeft.tsx` (friends list) and `ProfileSidebarRight.tsx` render in
  the 260px columns.
- `ChatDock.tsx` launcher is anchored at the bottom of the right sources panel
  (per `SidebarNav.tsx` doc comment).

### New state

- `DEFAULT_LAYOUT`: 2 widgets — `header` (full width or near-full) and `feed`
  (posts). Other widget types remain in the widget picker (add-widget in edit
  mode) but are not in the default.
- `.profile-layout` CSS: `grid-template-columns: 260px minmax(0,1fr)` — left nav
  sidebar (unchanged) + profile content fills the rest. `ProfileSidebarRight` is
  removed from the layout (or rendered as a floating/overlay if needed — decision
  D1: absorbed, not a separate column).
- `ProfileSidebarLeft` stays in the left 260px column (friends list, unchanged).
- The widget grid (`ProfileGrid`) now has real width to breathe; header and posts
  render at proper scale.

### Chat launcher move

- `ChatDock` launcher moves from the right sources panel to `SidebarNav`, rendered
  just above the Logout button. Behavior unchanged (opens the chat dock/panel).

## Import screen (new)

### Current state

- `ImportStep.tsx` (519 lines): platform guides (Facebook/Instagram/Threads),
  drag-drop upload, streaming progress (`importApi.uploadStream`), results.
  Rendered as a modal inside `OnboardingTour`, which renders inside `ProfileScreen`
  gated on `isOwn && !username`.
- `OnboardingTour.tsx`: 3-step tour (`interests` → `import` → `customize`). The
  `import` step targets `[data-tour="import-button"]` (the `posts` widget) and
  opens the `ImportStep` modal.
- `App.tsx`: on mount, if `onboarding_complete === 'false'` and
  `onboarding_route_done` not set, route to Profile tab. The tour is supposed to
  fire but the flag/race logic is fragile.

### New state

- **`ImportScreen`** (new, or `ImportStep` refactored to render full-screen):
  platform guides + upload + progress + results as a tab content. Adds a
  **Mastodon** entry to `platformGuides` (backend parser exists;
  `import_mastodon.rs`).
- **`TabName` gains `'Import'`**; `NAV_ITEMS` in `SidebarNav` includes
  `{ tab: 'Import', label: 'Import' }` (icon: 📦 or similar). Not gated on
  `onboarding_complete` — always visible.
- **`App.tsx` routing**: `activeTab === 'Import'` renders `ImportScreen`. On
  OAuth signup complete, set `activeTab = 'Import'` (instead of `'Profile'`).
- **`OnboardingTour`**: the `import` step is removed (the screen replaces it).
  The `interests` and `customize` steps become optional first-visit hints
  (decision D2) or are dropped.

## Signup flow (new)

```
OAuth callback (oauth_complete=true)
  → setTokens, onboarding_complete='false'
  → setPhase('app')
  → App mounts, detects onboarding_complete='false'
  → setActiveTab('Import')   // was: setActiveTab('Profile') + hope tour fires
  → user sees Import screen, can complete or skip
  → on skip/complete: setActiveTab('Feed'), onboarding_complete='true'
```

The `onboarding_route_done` sessionStorage guard stays (route to Import at most
once per browser session).

## Error handling

- Import upload / streaming errors surface in `ImportResults` (existing behavior).
- If the Import screen is reached with no file, show the platform guide picker
  (existing `ImportStep` `entry` phase).
- Mastodon guide steps: "Go to Settings → Import and export → Export →
  Request archive" (the standard Mastodon GDPR export path).
