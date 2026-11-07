# Proposal — profile-import-rework

## Why

Two problems surfaced during the import-pipeline-verification work:

1. **Profile layout is crushed.** The current profile uses a 3-column CSS grid
   (`260px minmax(0,600px) 260px`) with a 20-column `react-grid-layout` widget grid
   squeezed into the 600px center column. The default layout has 4 widgets (nav,
   header, feed, interests) but the CSS caps the content at 600px, so everything
   scales down and looks crushed to center. The widget system is powerful but the
   default is over-busy.

2. **Import flow is orphaned.** The import step (`ImportStep.tsx`) exists and works
   but is only reachable through the `OnboardingTour`, which renders inside
   `ProfileScreen` gated on `onboarding_complete`. The current signup path is
   Bluesky OAuth (`LoginFlow.tsx` → `oauth_complete` → `onboarding_complete='false'`
   → route to Profile tab → tour *should* fire). In practice the flag / route timing
   gets out of sync and the tour never surfaces — so new users never see import at all.

## What Changes

### Profile (visual redesign)

- **Default layout becomes a Bluesky-style basic profile**: profile header + posts
  feed only. The `nav`, `interests`, and other widgets are removed from
  `DEFAULT_LAYOUT`; header and posts remain, still resizable / movable via the
  existing widget grid editing.
- **Left sidebar is unchanged** (already correct: static, highlights active tab).
- **Right sidebar is absorbed into the profile** — the profile content fills the
  full right-side area instead of being squeezed into 600px between two 260px
  sidebars. The CSS `grid-template-columns: 260px minmax(0,600px) 260px` becomes
  `260px minmax(0,1fr)` (left nav + profile content).
- **Chat/Messages launcher moves to the left sidebar**, positioned just above the
  Logout button (currently anchored at the bottom of the right sources panel). This
  keeps Messages accessible while on the Profile screen.

### Import (new screen + signup integration)

- **New `Import` tab/screen** on the left navigation bar (not a modal). Renders the
  existing `ImportStep` content (platform guides, upload, progress, results) as a
  full screen. Adds a **Mastodon** entry to `platformGuides` (backend parser is done;
  the UI guide is missing).
- **Signup routes to the Import screen directly** after OAuth completes (replacing
  the current "route to Profile tab + hope the tour fires" logic). The user lands on
  Import first, can complete it or skip to the app.
- **`OnboardingTour` is simplified or removed** — the import step becomes a real
  screen, so the tour's import modal is redundant. The tour's `interests` and
  `customize` steps can remain as a lightweight first-visit hint if desired, or be
  dropped in favor of the direct Import route (decision point D2).
- **Import entry point is always visible** in the left nav (not gated on
  `onboarding_complete`), so returning users can re-import or import additional
  archives at any time.

## Out of scope

- Live ActivityPub / AP actor assignment (separate future change).
- Import pipeline correctness (done in `import-pipeline-verification`).
- Events / Classifieds / Groups module expansion (separate tracks).
- Accounts/settings relocation of the Import screen (decision deferred — nav bar is
  the home for now).

## Capabilities

### New Capabilities

- `profile/default-layout`: the simplified default profile (header + posts only),
  with the CSS grid fix so content isn't crushed.
- `import/screen`: the dedicated Import screen on the left nav, with Mastodon guide
  and always-visible entry point.

### Modified Capabilities

- `import/signup-integration`: signup routes to the Import screen; the orphaned
  `OnboardingTour` import step is replaced by the real screen.

## Decisions (confirmed)

| # | Decision | Resolution |
|---|---|---|
| D1 | Default profile widgets | Header + posts only; other widgets removed from `DEFAULT_LAYOUT` but still available in the widget picker |
| D2 | `OnboardingTour` fate | Remove the tour's import step (now a real screen); drop the interests/customize steps — the direct Import route makes the tour redundant |
| D3 | Chat launcher position | Left sidebar, just above Logout (per user request) |
| D4 | Import screen scope | Full-screen `ImportStep` content as a tab; all sources equal with explicit source picker + per-source guide + dynamic upload feedback (files detected, parse phases, records saved/linked live) |
| D5 | Source scope + test order | Sources = Meta (Facebook, Instagram, Threads) + Mastodon initially; import parsing tested in order Instagram → Facebook → Threads → Mastodon |
