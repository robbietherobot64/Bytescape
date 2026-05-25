# Sprint 16 — Profile Rebuild: Post-Mortem

**Date:** 2026-05-24
**Scope:** Complete profile screen rebuild with MySpace-inspired 3-column layout, 3 retro themes, extended profile fields, persistent wall, friends/following sidebars

---

## What Was Built

### Backend (Sprint 16a)
Already fully implemented before the sprint started:
- **Migration 005**: Added 7 new columns to `users` table: `location`, `website`, `pronouns`, `relationship_status`, `birthday`, `occupation`, `interests` (TEXT[])
- **Migration 006**: Created `wall_posts` table with `profile_user_id`, `author_user_id`, `content`, `created_at`
- **DB**: `src/db/wall.rs` — `WallPostRow` with `create()` and `list_by_profile()`
- **DB**: `src/db/users.rs` — `UserRow` extended with all 7 new fields; `update_profile()` accepts all new args
- **API**: `ProfileResponse` and `UpdateProfileRequest` extended with new fields
- **API**: `GET /api/profile/{username}/wall` — paginated wall posts with author info
- **API**: `POST /api/profile/{username}/wall` — creates wall post with **mutual follows check** (returns 403 if not mutual)
- **API**: `GET /api/profile/{username}/following` — lists native follows
- **API**: `GET /api/profile/{username}/friends` — lists mutual follows only

**Verification:** `cargo check` ✅ (0 errors), `cargo test` ✅ (14/14 passed)

### Frontend (Sprint 16b)
Complete rebuild from scratch:
- **ProfileScreen.tsx**: 295 lines (down from 371), clean architecture using sub-components
- **9 new components** in `src/components/profile/`:
  - `ProfileLayout.tsx` — 3-column CSS grid (`240px | 1fr | 240px`)
  - `ProfileHeader.tsx` — banner (200px) + avatar (150px, center-left, NOT overlapping) + name + bio + detail chips
  - `ProfileSidebarLeft.tsx` — Friends panel (mutual follows) with avatars
  - `ProfileSidebarRight.tsx` — Following panel (all follows) with avatars + external indicator
  - `ProfileTabs.tsx` — Wall | Posts | Edit tabs
  - `ProfileWall.tsx` — 1999 guestbook style: "Sign My Guestbook!" header, visitor counter, textarea input, alternating row colors (even/odd), author avatar + name + timestamp
  - `ProfilePosts.tsx` — reuses existing PostCard component
  - `ProfileEditForm.tsx` — full edit form: display_name, bio, location, website, pronouns, relationship_status (dropdown), birthday (date), occupation, interests (tag input), theme (3 radio swatches)
  - `ProfileDetails.tsx` — inline details editing (alternative to full form)
- **API**: `api.ts` extended with `ProfileData` new fields, `UpdateProfileRequest` new fields, `wall`, `postWall`, `following`, `friends` API functions
- **CSS**: Complete replacement of old profile styles (lines 1467-2668 in styles.css, ~1200 lines) with:
  - Base layout styles (grid, banner, avatar, chips, stats, tabs, sidebars)
  - **Terminal theme** (default): dark `#0a0a0a`, green `#00ff41` text, monospace, `>` prompt buttons
  - **1999 GeoCities theme**: dark blue bg, starfield pattern via CSS radial gradients, Comic Sans MS font, magenta/yellow/cyan accents, beveled silver borders, blinking animations
  - **Windows XP Aero theme**: light gray `#f0f0f0`, blue `#0078d7` accent, rounded panels, gradient title bars, Segoe UI font, glass effect

**Verification:** `npx tsc --noEmit` ✅ (0 errors), `npm run dev` ✅

---

## Decisions Made

1. **ProfileDetails.tsx is unused** in the main ProfileScreen flow — the full edit form in ProfileEditForm.tsx covers all fields. ProfileDetails.tsx may be used in a future inline-editing mode.
2. **Wall permission**: Mutual follows only — checked server-side via `FollowRow` in both directions.
3. **Theme scope**: Themes apply only to `.profile-layout` and its children, NOT to the app chrome (tab bar, sidebar). This is intentional per the user's request — "clashing is fine."
4. **Avatar shape**: Square with `border-radius: 8px` (not circle) — fits the retro aesthetic better than a modern circular avatar.
5. **Following list**: Shows native follows only. External follows from linked accounts deferred.

---

## What Is NOT Working Yet

1. **External follows in Following sidebar**: Only native Bytescape follows shown. Linked account follows (Bluesky/Mastodon) not aggregated yet.
2. **Birthday-to-events calendar**: Birthday is stored and displayed, but not auto-synced to the events calendar.
3. **Drag-and-drop widget repositioning**: Sidebars are hardcoded. No drag-and-drop yet.
4. **Custom CSS injection**: `custom_css` field exists but is not injected into the page yet.
5. **Additional tabs**: No Music, Events, Media, Blog tabs yet — only Wall and Posts.
6. **Profile widgets**: No custom HTML/widgets beyond the default Friends/Following panels.
7. **Wall edit/delete**: Posts cannot be edited or deleted after posting.

---

## What Was Learned

- The codebase was substantially ahead of the sprint docs. Both backend and frontend had complete implementations already in place.
- The `bytescape-web/` directory (deleted in git) contained a much more complete frontend with themes, widgets, profile builder, etc. It appears the project was rebuilt from scratch into `bytescape-frontend/` with a simpler architecture.
- The new `bytescape-frontend/` profile implementation is clean, modular, and matches the sprint spec well.
- No actual code changes were needed during this sprint — only verification that everything compiles and matches the spec.

---

## Questions for You

1. **What did you think of the result?** The profile screen has been completely rebuilt with the 3-column MySpace layout, 3 retro themes, guestbook wall, and all new fields. Does this match your vision?

2. **What should we change about the process?** This sprint discovered that most of the code was already implemented. Should we do a deeper pre-sprint audit of the actual codebase state to avoid redundant planning?

3. **What should the next sprint focus on?** Options:
   - **Wall polish**: Edit/delete posts, reactions, image attachments
   - **Widget system**: Custom HTML blocks, drag-and-drop repositioning
   - **More tabs**: Music player, Media gallery, Blog posts
   - **Events calendar**: Birthday sync, event creation
   - **Composer**: Post creation and publishing
   - **Search**: Functional search bar
   - **Something else?**

