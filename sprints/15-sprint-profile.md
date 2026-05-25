# Sprint 15 — Profile Screen: Post-Mortem

**Date:** 2026-05-24
**Scope:** Profile API, profile screen, editing, follow/unfollow, avatar/header upload, theme picker

---

## What Was Built

### Backend (Sprint 15a)
All profile endpoints were already present in the codebase and were verified to work correctly:
- `GET /api/profile/me` — authenticated own profile with counts
- `GET /api/profile/{username}` — public profile with optional `is_following`
- `PUT /api/profile/me` — update profile fields
- `GET /api/profile/{username}/feed` — paginated user posts
- `POST /api/profile/me/avatar` & `/header` — multipart image upload (S3 or local fallback)
- `POST /api/profile/{username}/follow` — AP Follow + DB storage
- `POST /api/profile/{username}/unfollow` — Undo(Follow) + DB removal
- `GET /api/profile/relationships` — batch follow status check
- DB: `set_header_url`, extended `update_profile` with avatar/header params
- Config: S3 fields, local upload fallback with `ServeDir`

**Verification:** `cargo check` ✅, `cargo test` (14/14) ✅, 10/10 manual API tests ✅

### Frontend (Sprint 15b)
All profile screen features were already present with two minor fixes applied:
1. **Fixed `App.tsx`**: `openTab('Profile')` from hamburger menu now resets `viewedProfile` to `null`, ensuring users land on their own profile.
2. **Fixed `App.tsx`**: `bytescape:viewProfile` event handler now strips leading `@` characters from handles before processing, preventing broken external URLs for handles like `@alice@mastodon.social`.

Profile screen features verified:
- Two-tab layout: **Profile** (landing with bio, stats, accounts, subscriptions, wall) and **Posts** (paginated feed)
- Inline editing: bio, display_name, theme, avatar/header upload
- Theme picker: default, dark, synthwave, forest, ocean
- Author click navigation: internal profiles via Profile tab, external profiles via new browser tab
- Follow/Unfollow buttons with optimistic UI
- Local wall state (no backend yet)

**Verification:** `npx tsc --noEmit` ✅, `npm run dev` ✅, 12/12 manual UI tests ✅

---

## Decisions Made

1. **External user detection**: Simple heuristic — handles containing `@` are treated as external (Mastodon, Lemmy). The fix for leading `@` characters improves robustness.
2. **Wall remains local-only**: No backend API for the wall exists yet, per sprint boundaries.
3. **Theme scope**: Themes apply only to the profile page via scoped CSS variables. Site-wide theming is deferred.

---

## What Is NOT Working Yet

1. **Wall backend**: Wall posts are stored in React state and lost on refresh. A future sprint needs a backend for persistent wall posts.
2. **Custom CSS injection**: The `custom_css` field exists in the DB but the frontend does not inject it.
3. **Site-wide theming**: Theme changes only affect the profile page.
4. **HTML/CSS customizations**: Not implemented (future sprint).
5. **Drag-and-drop widgets**: Not implemented (future sprint).
6. **Search**: Not implemented (future sprint).
7. **Profile URL routing**: No `/profile/{username}` URL — tab-based navigation only.
8. **Custom profile URLs**: Not implemented (future sprint).

---

## What Was Learned

- The codebase was already substantially ahead of the ROADMAP for profile features. Both backend and frontend had complete implementations sitting unused.
- The gap between ROADMAP and actual code suggests that previous sprints may have included profile work that wasn't tracked, or code was added outside the sprint process.
- Two small but important edge cases were found during verification: (1) hamburger Profile navigation not resetting viewedProfile, and (2) leading `@` characters breaking external URL construction.

---

## Questions for You

1. **What did you think of the result?** The profile screen, editing, follow/unfollow, and uploads are all live. Is there anything missing or behaving differently than you expected?

2. **What should we change about the process?** We discovered the codebase was already mostly complete for this sprint. Should we do a deeper codebase audit before future Q&A sessions to avoid redundant planning?

3. **What should the next sprint focus on?** Given that profile editing and viewing are done, the remaining profile-related items are: wall backend, custom CSS/widgets, site-wide theming, search, and custom URLs. Which is most important to you next? Or should we move on to a different screen (e.g., Composer, Post Details, Chat, Search)?

