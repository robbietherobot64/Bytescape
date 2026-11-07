# Tasks — profile-import-rework

## 1. Decision gates (before apply)

- [x] 1.1 Confirm D1 (default profile = header + posts only), D2 (OnboardingTour
      import step removed; interests/customize steps kept or dropped), D3 (chat
      launcher on left sidebar above Logout), D4 (full-screen ImportStep as the
      Import tab + Mastodon guide) — recommendations in proposal.md are assumed
      until overridden

## 2. Profile layout

- [x] 2.1 `DEFAULT_LAYOUT` in `ProfileScreen.tsx` → header + feed only (remove
      nav and interests widgets)
- [x] 2.2 `.profile-layout` CSS: `grid-template-columns: 260px minmax(0,1fr)` —
      remove the right sidebar column; profile content fills remaining width
- [x] 2.3 Remove `ProfileSidebarRight` from the profile layout render (or convert
      to overlay if it serves a purpose)
- [x] 2.4 Move `ChatDock` launcher to `SidebarNav`, above the Logout button
- [x] 2.5 `tsc` + `vite build` green

## 3. Import screen

- [x] 3.1 Add `'Import'` to `TabName` and `TAB_ICONS` in `tabs.ts`
- [x] 3.2 Add `{ tab: 'Import', label: 'Import' }` to `NAV_ITEMS` in
      `SidebarNav.tsx`
- [x] 3.3 Create `ImportScreen` (or refactor `ImportStep` to render full-screen
      tab content) — equal source picker (FB/IG/Threads/Mastodon, no assumed
      default) + per-source hand-holding guide + dynamic upload feedback (files
      detected, parse phases, posts/contacts saved+linked live)
- [x] 3.4 Add Mastodon entry to `platformGuides` in `ImportStep.tsx` (or
      `ImportScreen`) with GDPR export steps
- [x] 3.5 Wire `activeTab === 'Import'` in `App.tsx` to render `ImportScreen`
- [x] 3.6 `tsc` + `vite build` green

## 4. Signup integration

- [x] 4.1 `App.tsx`: on `onboarding_complete === 'false'`, route to Import tab
      (not Profile) — set `activeTab = 'Import'`
- [x] 4.2 Import screen "Skip" and "Complete" actions set
      `onboarding_complete = 'true'` and navigate to Feed
- [x] 4.3 Remove the `OnboardingTour` import step (modal + `ImportStep` render);
      keep or drop interests/customize steps per D2
- [x] 4.4 `tsc` + `vite build` green

## 5. Verification

- [x] 5.1 Profile renders header + posts only by default; add-widget picker
      still offers other widget types
- [x] 5.2 Profile content fills available width (not crushed to 600px)
- [x] 5.3 Chat launcher visible above Logout in left sidebar
- [x] 5.4 Import screen reachable from left nav (all users, all times)
- [x] 5.5 New-user signup routes to Import screen; skip/complete sets
      `onboarding_complete` correctly
- [x] 5.6 Mastodon guide renders and matches the backend parser's expected
      archive format
