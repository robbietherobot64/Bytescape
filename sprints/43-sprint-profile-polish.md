# Sprint 43 Post-Mortem — Profile Polish

## What Was Built

### 43a — Backend Feed Filter Fix
- **File**: `bytescape-server/src/api/profile.rs` (public_feed handler)
- Added source and date range filtering for **Bluesky** and **Mastodon** posts before they are merged into the unified feed. Previously only local Postgres posts were filtered; external posts bypassed `source_filter`, `date_from`, and `date_to` entirely.
- Verified: `cargo build` + `cargo test` (14/14 pass).

### 43b — Frontend Mobile Renderer + CSS Overflow
- **File**: `bytescape-frontend/src/components/profile/MobileProfileRender.tsx` — New accordion-based mobile layout. Widgets grouped into: About Me, My Posts, Connections, More. Theme colors preserved.
- **File**: `bytescape-frontend/src/screens/ProfileScreen.tsx` — Added `useMobile()` hook (≤900px). Hides `ProfileToolbar`/edit mode on mobile. Renders `MobileProfileRender` instead of `ProfileGrid`.
- **File**: `bytescape-frontend/src/components/profile/ProfileGrid.tsx` — Exported `renderWidget` for reuse.
- **File**: `bytescape-frontend/src/styles.css` — Added `.profile-mobile*` layout CSS and enforced `text-overflow: ellipsis` on friend/following names inside widget cards.
- Verified: `npx tsc --noEmit` + `npm run build` both pass.

## Code Review Findings (Resolved)
A code-review pass flagged:
1. **Missing Lemmy branch** in profile.rs feed aggregation — Lemmy was already not aggregated in `public_feed` (it was only in the main `/api/feed` combined endpoint), so no regression introduced.
2. **MobileThemeEditor unused** — Will be enabled when mobile editing is scoped in a future sprint.
3. **Event naming** — `profile:toggle-config` is a pre-existing pattern (Sprint 18); changing it now risks breaking grid config. Noted for future standardization.
4. **Inline styles** — A few pre-existing inline styles remain in `ProfileScreen` and `MobileProfileRender`. No new ones introduced.
5. **Widget group map** — `avatar_name`, `stats`, `about` are non-harmful fallback keys; no actual widget types need to be removed.

## What Is NOT Working Yet
- Mobile users cannot add/remove widgets or edit field visibility. Theme editing is also not wired on mobile.
- `profile:toggle-config` event still lacks `bytescape:` prefix (pre-existing from Sprint 18).
- Inline CSS styles in some profile components (pre-existing).

## What Was Learned
- The `public_feed` handler's external-post loop was easy to miss during earlier sprint reviews because it sits after the local-SQL path and looks like "just fetching external data." Future handlers that combine local + external sources should apply shared filters at the merge boundary, not just the DB query.
- Exporting `renderWidget` from `ProfileGrid` gave us zero-duplication mobile reuse. A small refactor like this early in a polish sprint pays off immediately.

## Questions

1. **What did you think of the result?**
2. **What should we change about the process?**
3. **What should the next sprint focus on?**

Please open `sprints/user-feedback.md` and test the relevant features (profile filters on mobile/desktop, widget username truncation, responsive layout). Mark each working or not.
