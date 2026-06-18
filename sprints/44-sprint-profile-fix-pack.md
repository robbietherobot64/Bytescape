# Sprint 44 Post-Mortem — Profile Fix Pack

## What Was Built

### 44a — Backend: Partial-Update Fix + custom_profile_fields
- **File**: `src/db/users.rs` — Added `custom_profile_fields: serde_json::Value` to `UserRow`, added param to `update_profile`, rewrote UPDATE SQL to use `COALESCE` on **all 16 columns** (was only on 6) so partial updates never wipe fields.
- **File**: `src/api/profile.rs` — Added `CustomProfileField` struct, added to `ProfileResponse` and `UpdateProfileRequest`, wired through `build_profile_response` and `update_profile` handler.
- **Migration**: `025_custom_profile_fields.sql` (already existed, applied).
- Verified: `cargo build` + `cargo test` (14/14 pass).

### 44b — Frontend: WidgetNavigation Error Display + Editable Header Fields
- **File**: `WidgetNavigation.tsx` — Added `feedError` state. Now displays an error banner + Retry button when profile feed fetch fails, instead of silently showing "No posts yet".
- **File**: `WidgetProfileHeader.tsx` — Standard built-in fields (`location`, `website`, `pronouns`, `birthday`, `occupation`, `relationship_status`, `interests`) now render editable inputs (`<input>`, `<input type="date">`, `<select>`, tag input) when `canEdit` is true. Age remains computed/static. View mode still renders themed chips.
- Verified: `npx tsc --noEmit` + `npm run build` pass.

## What Is NOT Working Yet
- App-wide mobile responsive layout — only profiles are mobile-responsive. Feed, accounts, events, etc. still need mobile layouts (added to Known Issues).
- Theme editor on mobile — not wired yet.
- `profile:toggle-config` event still lacks `bytescape:` prefix (pre-existing).

## What Was Learned
- COALESCE in UPDATE queries is a simple but powerful pattern for safe partial updates. The original `update_profile` query used `COALESCE` only for avatar/header (image upload endpoints) but not for text fields. A single SQL pattern change fixed multiple user-reported bugs at once.
- Tag input for interests inside a widget is a bit cramped. Future UX should consider a dedicated "Edit Interests" popover rather than inline tags.

## Questions

1. **What did you think of the result?**
2. **What should we change about the process?**
3. **What should the next sprint focus on?**

Please test the relevant features (profile editing, feed error display, custom fields save) using the checklist at the bottom of `sprints/user-feedback.md` and mark `[x]` in W/B boxes.
