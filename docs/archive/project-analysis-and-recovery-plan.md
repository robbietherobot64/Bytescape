# Bytescape — Project Analysis & Recovery Game Plan

**Consultant assessment, 2026-08-17**
**Target:** Bytescape v0.2.0 (`bytescape-server/` + `bytescape-frontend/`), live at `test.bytescape.social`

---

## Executive Summary

Bytescape has an **exceptional product vision** — a detailed PRD (30 feature requirements across 3 pillars), a coherent AT Protocol architecture (PDS + AppView + custom lexicons + dual hosting model), and a genuinely novel market wedge (archive import + social graph reconstruction on Bluesky). The design documentation is thorough and the aesthetic ambition (modernized MySpace, 1999 web nostalgia) is differentiated.

**The codebase is in crisis.** The frontend and backend are from **different generations** — the frontend (`api.ts`) was written against a v0.1.0 backend with completely different route names, and the v0.2.0 backend was rewritten without reconciling the frontend contract. **34 of the frontend's called endpoints return 404** — nearly the entire API surface is broken. The git repository has **223 branches** (210 of them sandbox/factory artifacts), the widget system has critical UX bugs, and several core features (post creation, comments, profile persistence) are non-functional. The "Software Factory" agent pipeline consumed significant time and compute, produced partially-merged work of questionable quality, and left the repository in a fragmented state.

The good news: the **foundation is salvageable**. The backend is architecturally sound (22K LOC, 66 modules, 21 migrations). The frontend has real component work (14K LOC, 15 widgets, 3 themes). The vision docs are first-rate. What's needed is a **disciplined reconciliation pass** — align the API contract, fix the critical bugs, clean the repo, and then build forward from a stable base.

---

## Part 1: Codebase Inventory

### 1.1 Codebase Metrics

| Metric | Count |
|--------|-------|
| Frontend LOC (`.tsx`/`.ts`) | 14,119 |
| Frontend CSS (`styles.css`) | 6,127 |
| Frontend files | 74 |
| Backend LOC (`.rs`) | 22,048 |
| Backend files | 66 |
| DB migrations | 21 |
| Git commits | 1,130 |
| Git branches | **223** (210 sandbox/factory) |
| `unwrap()`/`panic!()`/`todo!()` in backend | **70** |
| TODO/FIXME in source | 2 |
| Software factory configs | 10 |

### 1.2 Repository Hygiene

| Issue | Severity | Detail |
|-------|----------|--------|
| **223 branches** | Critical | 210 are `sandbox/run-*` factory artifacts. Makes `git branch` unusable, slows git operations, obscures real branches. |
| **7 live worktrees** | Moderate | 6 sandbox worktrees under `/tmp/sf-sandbox/` still registered. |
| **Dead code: `matrix.ts`** | Moderate | `App.tsx:183` imports `disposeMatrixClient` on logout. Matrix was removed per AD-00. The import is dead but still executes. |
| **`_ref/` directory** | Low | Correctly gitignored, reference-only. Contains the v0.1.0 backend the frontend was written against. |
| **`70 unwrap()` calls** | Moderate | Backend has 70 `unwrap()`/`panic!()`/`todo!()` calls — potential runtime crashes in production paths. |

---

## Part 2: Feature Inventory — Vision vs. Reality

### Legend
- ✅ Working end-to-end (live-verified)
- 🔧 Backend exists, frontend contract broken (404)
- ⚠️ Both exist, has critical bugs
- ❌ Missing entirely
- 📭 Deferred per PRD

### Pillar 1: Data Liberation

| FR | Feature | Backend | Frontend | Status | Quality | Notes |
|----|---------|---------|----------|--------|---------|-------|
| FR-1 | Facebook Archive Import | ✅ `/api/import/upload` (SSE progress, blob storage) | 🔧 `importApi.facebook()` calls `/api/import/facebook` → **404** | Broken | Backend solid; frontend calls wrong path. Unified `/api/import/upload` exists but frontend doesn't use it. | The streaming import (`/api/import/stream`) also 404s. Frontend has two import code paths; neither matches backend. |
| FR-2 | Instagram Archive Import | ✅ Same pipeline as FR-1 | 🔧 `importApi.instagram()` calls `/api/import/instagram` → **404** | Broken | Same issue. | Backend handles all formats via unified upload; frontend has per-platform endpoints that don't exist. |
| FR-3 | Threads Archive Import | ✅ Same pipeline | ❌ No Threads-specific UI | Broken | — | PRD flags this as assumption-gated (Q1). Backend likely handles it via the unified parser. |
| FR-4 | Social Graph Reconstruction | ✅ `/api/social-graph/matches` + `follow` + `follow-all` | ❌ No "Find Friends" UI found | Partial | Backend complete; no frontend screen. | The import results step (`ImportResults.tsx`) may partially handle this. |
| FR-5 | Archive Vault | ✅ `/api/vault` + `/api/blobs/{cid}` | ✅ `VaultScreen.tsx` + `vaultApi.list()` calls `/api/vault` | ✅ Working | Vault screen is minimal (110 lines). | Only feature in Pillar 1 that's actually wired correctly. |
| FR-7 | RSS Feed Generation | ❌ No RSS module | ❌ No RSS UI | Missing | — | PRD defers RSS to Phase 2 per screen spec README. |
| FR-8 | RSS Subscriptions | ❌ No RSS module | 🔧 `rssApi` calls `/api/rss/subscriptions` → **404** | Broken | Frontend has a full RSS API client (`list`, `create`, `delete`, `feed`) for a backend that doesn't exist. | Screen spec README says "RSS deferred to Phase 2" — but the frontend still has the client. Dead surface. |

**Pillar 1 verdict:** The archive import backend is real and well-architected (SSE streaming, blob storage, session tracking), but it's **completely disconnected from the frontend**. The frontend calls endpoints that don't exist. Only the Vault works. This is the **flagship wedge feature** and it's broken.

### Pillar 2: Personalized Experience

| FR | Feature | Backend | Frontend | Status | Quality | Notes |
|----|---------|---------|----------|--------|---------|-------|
| FR-9 | Customizable Profiles | ✅ `/api/profile/me` (PUT), `/api/settings/appearance`, widget layout in DB | ⚠️ `ProfileScreen.tsx` (638 lines), `ProfileGrid.tsx`, 15 widget components, 3 theme classes | ⚠️ Buggy | Widget system has critical UX bugs (see §3). Themes exist but are CSS-class-based, not the flexible per-widget system described in PRD. | The widget **types** are defined (`widgetTypes.ts`) and components exist, but the grid resize/placement is broken. |
| FR-10 | Feed with Per-Source Control | ✅ `/api/feed` + `/api/feed/sources` + `/api/feed/search` | ⚠️ `FeedScreen.tsx` + `FeedLayout.tsx` (755 lines) + `FeedColumn.tsx` (468 lines) + `CategorySidebar.tsx` | ⚠️ Partially working | Feed aliases patched today (`/api/feed/combined`, `/api/discover`, `/api/feed/follows`, `/api/friends` → 200). But `FeedColumn.tsx` calls `/api/profile/me/interests` which doesn't exist (excluded from salvage). | The feed layout is complex (1,276-line `PostCard.tsx`) and has had multiple factory passes — quality is degraded. |
| FR-11 | Profile Feed | ✅ `/api/profile/{handle}/feed` | ✅ `profileApi.feed()` calls correct path | ⚠️ Untested | Frontend calls correct endpoint, but profile tabs don't render (checklist 2.4 FAIL). | Profile feed is blocked by the missing tab row. |
| FR-12 | Media Screen | ✅ `/api/media` (merged live + imported) | ❌ No dedicated media screen | Missing | Backend exists, frontend has no screen. | `VaultScreen` is closest but doesn't merge live + imported. |
| FR-13 | Post Composer | ✅ `/api/feed/post` + `/api/media/upload` | ⚠️ `ComposerModal.tsx` (190 lines) | ⚠️ Broken | Checklist 3.1-3.4: no [+] button, post creation doesn't work. ComposerModal may call wrong endpoint. | Mastodon cross-post option was removed per AD-00 but UI remnants may remain. |
| FR-14 | Cross-Posting to Bluesky | ✅ Backend creates `app.bsky.feed.post` via OAuth | ⚠️ Partial in ComposerModal | ⚠️ Partial | Cross-post toggle exists in composer but the post endpoint contract is broken. | |
| FR-15 | Reactions and Engagement | ✅ `/api/feed/like`, `/api/feed/repost`, `/api/feed/react`, `/api/feed/comments` | ⚠️ `feedApi.reply()`, `feedApi.comments()` → correct paths | ⚠️ Broken | Comments don't work (checklist 3.5-3.6 FAIL). Like/repost/react UI exists in PostCard but may not be wired correctly. | The dead reaction feature (`/api/feed/react` + `{uri, cid, emoji}`) is flagged in factory review notes. |
| FR-24 | Wall Posts | ✅ `/api/profile/{handle}/wall` (GET/POST/DELETE) + `/promote` | ✅ `ProfileWall.tsx` + `profileApi.wall()` | ⚠️ Untested | Backend and frontend both exist with matching paths. May work but untested. | |
| FR-25 | Notifications | ✅ `/api/notifications` + `/unread-count` + `/{id}/read` + `/read-all` + `/stream` (SSE) | ✅ `NotificationBell.tsx` (199 lines) | ⚠️ Untested | Paths match. SSE stream exists. May work. | |
| FR-26 | Mute Lists | ✅ `/api/mutes` (GET/POST) + `/api/mutes/{did}` (DELETE) | 🔧 `muteApi.mute()` calls `/api/mute` (singular) → **404**. `muteApi.list()` calls `/api/muted` → **404** | Broken | Classic singular/plural mismatch. Frontend uses `/api/mute` + `/api/muted`; backend uses `/api/mutes`. | |

**Pillar 2 verdict:** The profile customization system is the **product centerpiece** and it's the most broken part. Widget resize is broken, profile tabs are missing, stats are wrong, the theme picker is bad, edits don't persist across logout. The feed partially works (thanks to today's alias patches) but the contract gaps in mutes, reactions, and comments mean the engagement loop is broken.

### Pillar 3: Fun and Useful

| FR | Feature | Backend | Frontend | Status | Quality | Notes |
|----|---------|---------|----------|--------|---------|-------|
| FR-17 | Events | ✅ `/api/events` (list/create) + `/{uri}` (get) + `/{uri}/rsvp` (POST/DELETE) | ✅ `EventsScreen.tsx` + `EventsLayout.tsx` + `EventsColumn.tsx` + sidebars | ⚠️ Partially working | Backend serves 200. Frontend calls some paths that don't exist: `eventsApi.discover()` → `/api/events/discover` → **404**, `eventsApi.myRsvps()` → `/api/events/my-rsvps` → **404**. | Events listing works; discovery and "my RSVPs" are broken. |
| FR-18 | Games Directory | ✅ `/api/games` + `/api/games/categories` | ❌ No games screen | Partial | Backend serves 200. No frontend screen to display them. | PRD says "discovery portal" — there's no portal UI. |
| FR-19 | Chat and DMs | ✅ `/api/chat/convos` (Bluesky XRPC) + spaces/rooms/messages | 🔧 `chatApi.conversations()` calls `/api/chat/conversations` → **404**. Backend uses `/api/chat/convos`. | Broken | Total contract mismatch. Frontend `Conversation[]` model (own-DB, `{id, platform, name, ...}`) vs backend Bluesky-XRPC convo model. Different data shapes, not just different paths. | This is the hardest gap to fix — it's a **model mismatch**, not just a route rename. |
| FR-20 | Groups (Group Chat) | ✅ `/api/chat/spaces` + rooms + messages (Space → Room → Message) | 🔧 `forumsApi` calls `/api/forums/topics` → **404**. Backend has no forums; it has spaces. | Broken | Frontend `ForumsScreen.tsx` (334 lines) calls a forums API that doesn't exist. Backend has a completely different group chat model. | Forums → Spaces is a model rewrite, not a route fix. |
| FR-21 | Marketplace | ✅ `/api/exchange/listings` (full CRUD) + `/api/exchange/categories` | ✅ `ExchangeScreen.tsx` (499 lines) + `exchangeApi` calls matching paths | ⚠️ Contract gaps | `exchangeApi.updateStatus()` uses PUT; backend has PATCH. `exchangeApi.sendMessage()` calls `/messages` which may not exist. | Listings browse works; messaging and status updates may be broken. |
| FR-22 | Polls | 📭 Deferred | 📭 N/A | Deferred | — | |
| FR-23 | Ecosystem App Integrations | 📭 Deferred | 📭 N/A | Deferred | — | |
| FR-29 | Cross-PDS Search | ✅ `/api/search` | ❌ No search UI found | Partial | Backend exists; no frontend search component. | |

**Pillar 3 verdict:** Events is the most functional Pillar 3 feature. Chat and Groups are **completely broken** — not just wrong routes, but wrong data models. The frontend was built for a different backend architecture (forums, own-DB conversations) and the v0.2.0 backend has a fundamentally different model (Bluesky XRPC convos, space/room/message). Marketplace is partially working.

### Infrastructure

| FR | Feature | Backend | Frontend | Status |
|----|---------|---------|----------|--------|
| FR-27 | Authentication | ✅ Bluesky OAuth (DPoP+PKCE), native signup, password reset, account deletion | ✅ Login flow works (checklist 1.1-1.8 all PASS) | ✅ Working |
| FR-28 | AppView | ✅ Firehose consumer, lexicon indexing, record queries | N/A (backend) | ✅ Exists |
| FR-30 | Native PDS-Hosted Signups | ✅ `/api/auth/register`, `/pds/signup`, DID document | ✅ Login flow has native signup path | ⚠️ Untested |

---

## Part 3: Critical Issues (Ranked by Severity)

### CRITICAL — Blocks core user experience

**C1. Total Frontend-Backend API Contract Break**
- **34 endpoints** the frontend calls return 404. The frontend (`api.ts` + `apiChat.ts`) was written against the v0.1.0 backend (`bytescape-server`), which had different route names and data models. The v0.2.0 backend (`bytescape-server/`) was rewritten without updating the frontend.
- **Impact:** Import, subscriptions, RSS, chat, groups, mutes, accounts, and several feed/events/exchange sub-features are all broken. This is the **single largest issue** — it makes ~60% of the product non-functional.
- **Fix:** Two options (see Recovery Plan §6).

**C2. Profile Widget System Broken**
- Widget resize is broken: "huge version" or "glitches to a small height that cannot get any taller" (user feedback 5.6). Add Widget produces wrong-sized widgets that snap incorrectly.
- Profile header overflows and requires scrolling (5.1).
- The [+] button (post/import entry point) is missing from the profile feed (5.5).
- **Impact:** Profile customization is the product centerpiece (FR-9, SM-5). If users can't customize, the product has no differentiator.
- **Fix:** Rewrite `ProfileGrid.tsx` resize logic with proper grid snapping. Fix widget default sizes. Add the [+] floating action button.

**C3. Post Creation and Comments Broken**
- No [+] button available (checklist 3.1-3.4 FAIL). Post creation doesn't work.
- Comments don't work and don't persist (checklist 3.5-3.6 FAIL).
- **Impact:** The core engagement loop (post → comment → react) is broken. Users can't create content.
- **Fix:** Wire `ComposerModal` to `/api/feed/post` (correct path). Fix the [+] button in profile/feed. Wire comments to `/api/feed/comments` (correct path).

**C4. Profile Stats Wrong**
- Shows `0 posts / 1 follower / 214 following` instead of `90 posts / 99 followers / 219 following` (checklist 2.2).
- **Impact:** The profile looks broken to the user. Stats are the first thing people check.
- **Fix:** Backend `get_profile` stats aggregation query is wrong. The query likely counts only local records, not Bluesky firehose data. Fix the SQL to aggregate from both app DB and AppView index.

**C5. Profile Edits Don't Persist Across Logout**
- Bio and display name save on refresh but are lost on logout/login (checklist 2.8).
- Other fields (hometown, pronouns, birthday) persist correctly.
- **Impact:** Users lose their identity on every session. Core trust failure.
- **Fix:** The bio/display_name are likely being saved to client state (localStorage) but not to the `app.bsky.actor.profile` PDS record or the app DB. The `update_my_profile` handler may not be writing these fields to the right store. Trace the save path.

### HIGH — Significant UX degradation

**H1. Profile Tabs Missing**
- Posts/Replies/Likes tab row doesn't render (checklist 2.4 FAIL). The `ProfileTabs.tsx` component exists but isn't rendered or is conditionally hidden.
- **Fix:** Wire `ProfileTabs` into `ProfileScreen` render path. Verify it receives the profile data.

**H2. Onboarding Tour Repeats Every Login**
- The tutorial runs every login instead of once (checklist 2.5). The `OnboardingTour.tsx` + `CoachMark.tsx` system checks `localStorage.getItem('onboarding_complete')` but the flag isn't being set correctly.
- **Fix:** Set `onboarding_complete = 'true'` after tour completion. Check the tour's completion handler.

**H3. Visitor Counter Broken**
- Counter doesn't increment. Logged-out viewers can't see the counter (can't scroll down) (checklist 2.6).
- **Fix:** Backend increment logic in `get_profile` — likely missing the `UPDATE ... SET visitor_count = visitor_count + 1` or it's conditional on auth. The counter should increment on every page load (owner included) per the design spec.

**H4. Chat/Groups Model Mismatch**
- Frontend expects own-DB `Conversation[]` and forum topics. Backend has Bluesky XRPC convos and space/room/message. Different data models, not just route names.
- **Fix:** Rewrite `apiChat.ts` to call `/api/chat/convos` and adapt the response shape. Rewrite `ForumsScreen.tsx` to use `/api/chat/spaces` + rooms. This is a **frontend rewrite**, not a route rename.

**H5. Cloudflare Error 1010 on OAuth Metadata**
- `GET /oauth/client-metadata.json` returns Cloudflare error 1010 ("browser signature banned") when accessed from certain contexts (checklist 4.2-4.3). This is a **Cloudflare-side** issue, not app code.
- **Fix:** Configure Cloudflare WAF rules to allow the OAuth metadata path. This is infrastructure, not code.

### MODERATE — Technical debt / cleanup

**M1. 223 Git Branches (210 sandbox)**
- The factory left 210 `sandbox/run-*` branches. Repository navigation is impaired.
- **Fix:** `git branch -D $(git branch --list 'sandbox/*')` — delete all sandbox branches in one command. Keep only real branches.

**M2. Dead Code: `matrix.ts`**
- `App.tsx:183` imports `disposeMatrixClient` on logout. Matrix was removed (AD-00). The import executes but does nothing (or errors silently).
- **Fix:** Remove the import and the `disposeMatrixClient()` call. Delete `utils/matrix.ts` if no other references exist.

**M3. 70 `unwrap()` Calls in Backend**
- 70 instances of `unwrap()`/`panic!()`/`todo!()` in production code paths. These will crash the server on unexpected input.
- **Fix:** Audit and replace with proper error handling (`?` operator, `map_err`, `unwrap_or_default`). Prioritize request handler paths.

**M4. Incomplete Theme System**
- 3 themes exist as CSS classes (`theme-terminal`, `theme-1999`, `theme-xp`). They're hardcoded and not the flexible per-widget customization the PRD describes (background color, text color, font, padding, shadow, border radius per widget).
- The theme picker is a generic popup on every widget's gear icon (user feedback 5.4) — should be a single "Edit Theme" button.
- **Fix:** Build the `WidgetThemeEditor` into a real per-widget customization panel. Remove per-widget gear icons. Add a global "Edit Theme" button.

---

## Part 4: Design & Aesthetics Assessment

### 4.1 Current State

**Themes (3 of 4 planned):**
- **Terminal** — Green-on-black (#0a0a0a bg, #00ff41 text), monospace font, thin borders. Decent retro-terminal feel. Borders are 1px (too thin for the 1999 aesthetic).
- **1999 GeoCities** — Comic Sans, neon magenta/cyan/yellow, `ridge` borders, box-shadow glow, `blink` animation on wall title. This is **genuinely good** — it captures the GeoCities energy. But it's applied as a flat theme class, not per-widget.
- **XP Aero** — Luna blue gradients, Segoe UI, rounded corners, `outset`/`inset` beveled buttons. Accurate XP recreation.
- **Modern/Clean** — Missing. PRD lists 4 themes; only 3 implemented.

**Missing aesthetic qualities (per user feedback 5.7):**
- "Free form and chaotic, like a geocities site" — current layout is rigid grid
- "Sharp corners on all windows" — Terminal theme uses 1px borders, not the thick borders/shadows the user wants
- "Space between sections" — widgets are flush, no gaps
- "Images or patterns for backgrounds" — no background pattern support
- "Thick borders and shadows" — missing
- "Top of the line web design, straight out of 1999" — the ambition is there in the 1999 theme, but it needs to be the default aesthetic, not one option

### 4.2 Aesthetic Recommendations

**A1. Make 1999 the default aesthetic, not one option.**
The user said "top of the line web design, straight out of 1999." This should be the house style. The 1999 theme is the strongest — lean into it:
- Default to thick (`3px+`) `ridge`/`outset`/`inset` borders on all widgets
- Add visible gaps between widgets (margin, not flush grid)
- Background patterns: tiled GIFs or CSS patterns (checkerboard, starfield, grid paper)
- Box shadows: thick, colored, glow effects
- Fonts: Comic Sans for 1999, but also offer Times New Roman, Courier, and Impact as options

**A2. Widget as a "window" — not a flat panel.**
Each widget should look like a Windows 95/98 window:
- Title bar with gradient background and widget name
- Thick beveled border (outset frame)
- Content area with distinct background
- Resize handle in the corner (visible, not hidden)
- The gear icon moves to the title bar, or is removed entirely (per user feedback 5.4)

**A3. Profile header as a flexible mini-grid.**
User feedback 5.1: the profile header overflows. The suggestion is to make the header itself a mini-grid where avatar, name, bio, and stats can be rearranged. This is ambitious — for now, the simpler fix is:
- Dynamic height based on content
- Use CSS `flex-wrap` and `min-height` instead of fixed heights
- Optimize the default layout to use horizontal space better

**A4. The "portal" feeling.**
The PRD vision is "a portal to the Bluesky ecosystem." Currently it's a tab bar. To achieve the portal feel:
- The landing page should be a visual gateway, not just "Sign in with Bluesky"
- The main interface should feel like a desktop OS (windows, taskbar) not a tabbed app
- The 1999 aesthetic supports this — make it feel like a Windows 95 desktop with widgets as windows

**A5. Visitor counter as a retro hit counter.**
The design spec calls for an "old-school hit counter." This is a great aesthetic touch:
- LED-style odometer digits (like the old web counters)
- "You are visitor number 00042" text
- Visible to logged-out viewers (this is blocked by the scrolling bug — fix the layout so logged-out users can scroll the full profile)

---

## Part 5: Root Cause Analysis — How Did This Happen?

### The Factory Problem

The "Software Factory" (best-of-3 agent pipeline) was intended to parallelize development. Instead it:
1. **Fragmented the codebase** — 210 sandbox branches, multiple worktrees, overlapping edits
2. **Broke the contract** — the backend was rewritten as v0.2.0 without the frontend being updated to match. The factory ran backend and frontend work in separate worktrees without a shared contract.
3. **Introduced quality debt** — merged work was reviewed by AI reviewers with inconsistent standards. The PostCard sprint merged after 3 iterations still had dead code paths and unverified runtime assumptions.
4. **Consumed time and compute** — multiple full runs (generate + 3-round review) for work that could have been done directly with better quality.
5. **Left orphaned state** — crashed runs, orphaned worktrees, stale DB rows, sandbox branches that no one cleaned up.

### The Architectural Pivot

The project pivoted from v0.1.0 (`_ref/`) to v0.2.0 (`bytescape-server/`) — a rewrite of the backend. The frontend was not updated during this pivot. This is the root cause of the contract break. The v0.1.0 backend had:
- `/api/import/facebook`, `/api/import/instagram` (per-platform)
- `/api/chat/conversations` (own-DB model)
- `/api/forums/topics` (forum model)
- `/api/mute`, `/api/muted` (singular)
- `/api/accounts` (list), `/api/accounts/link`, `/api/accounts/stats`

The v0.2.0 backend has:
- `/api/import/upload` (unified)
- `/api/chat/convos` (Bluesky XRPC model)
- `/api/chat/spaces` (space/room/message model)
- `/api/mutes` (plural)
- `/api/accounts/me` (single, no list)

The pivot was the right call (the v0.2.0 architecture is better — unified import, Bluesky-native chat), but **the frontend was left behind**.

---

## Part 6: Recovery Game Plan

### Phase 0: Stabilize (1-2 days)

**Goal:** Stop the bleeding. Make the existing code build clean, clean the repo, document the contract.

**0.1 — Clean the git repository**
```
Delete all sandbox branches: git branch -D $(git branch --list 'sandbox/*')
Remove orphaned worktrees: git worktree prune
Verify: git branch | wc -l → should be ~13
```

**0.2 — Remove dead code**
- Delete `utils/matrix.ts` and the `disposeMatrixClient` import in `App.tsx`
- Remove `rssApi` from `api.ts` (RSS is deferred — don't ship a client for a non-existent backend)
- Remove `forumsApi` from `api.ts` (forums → spaces rewrite needed, don't keep the dead client)
- Remove Mastodon search calls in `feedApi.searchPeople()` and `feedApi.searchHashtags()` (lines 438, 459 — calls to `mastodon.social/api/v2/search`)

**0.3 — Build verification**
- `cargo build` in `bytescape-server/` — must compile clean
- `npm run build` in `bytescape-frontend/` — must compile clean (it may warn on removed imports)
- Fix any breakage from dead code removal

**0.4 — Document the API contract**
- Create `docs/api-contract.md` — a single source of truth listing every endpoint the frontend calls, the backend route that serves it, and the expected request/response shape.
- This document becomes the spec for the reconciliation work in Phase 1.

### Phase 1: API Contract Reconciliation (2-3 days)

**Goal:** Make every frontend call hit a real backend route with the correct shape.

**Strategy: Fix the frontend to match the backend, not the reverse.** The v0.2.0 backend architecture is correct; the v0.1.0 frontend clients are stale. Rewrite the API clients.

**1.1 — Route renames (mechanical, low-risk)**
| Frontend calls | Backend route | Fix |
|---|---|---|
| `/api/mute` (POST) | `/api/mutes` (POST) | Rename in `muteApi` |
| `/api/unmute` (POST) | `/api/mutes/{did}` (DELETE) | Change method + path |
| `/api/muted` (GET) | `/api/mutes` (GET) | Rename |
| `/api/import/facebook` | `/api/import/upload` | Change path + use unified upload |
| `/api/import/instagram` | `/api/import/upload` | Same |
| `/api/import/google` | `/api/import/upload` | Same |
| `/api/import` | `/api/import/upload` | Same |
| `/api/import/stream` | `/api/import/upload` | Use SSE progress endpoint instead |
| `/api/account/delete` | `/api/auth/account` (DELETE) | Change method + path |
| `/api/account/restore` | (check backend — may not exist) | Add or remove |
| `/api/account/export` | `/api/accounts/export` (GET) | Rename |
| `/api/profile/me/avatar` | (check — may not exist as separate route) | Use `PUT /api/profile/me` with multipart, or add route |
| `/api/profile/me/header` | (same) | Same |
| `/api/profile/relationships` | (check — may not exist) | Add or remove |
| `/api/events/discover` | (check — may not exist) | Add or remove |
| `/api/events/my-rsvps` | (check — may not exist) | Add or remove |
| `/api/exchange/listings/{id}` (PUT) | `/api/exchange/listings/{uri}` (PATCH) | Change method |
| `/api/feed/bluesky` | `/api/feed` (already returns Bluesky) | Remove or alias |
| `/api/feed/mastodon` | (Mastodon removed) | Remove |
| `/api/feed/hashtag` | `/api/feed?hashtag=` (check params) | Fix path |
| `/api/feed/interests` | (check — may not exist) | Add or remove |
| `/api/oauth/bluesky/check` | (check — may not exist) | Add or remove |

**1.2 — Model rewrites (higher-risk, need design work)**
| Feature | Frontend model | Backend model | Fix |
|---|---|---|---|
| Chat (FR-19) | `Conversation[]` own-DB (`{id, platform, name, ...}`) | Bluesky XRPC convos (`/api/chat/convos`) | Rewrite `apiChat.ts` to call `/api/chat/convos`, adapt response to frontend shape (or rewrite `ChatScreen.tsx` to use the Bluesky model directly) |
| Groups (FR-20) | Forum topics (`/api/forums/topics`) | Space/Room/Message (`/api/chat/spaces`) | Rewrite `ForumsScreen.tsx` → `SpacesScreen.tsx` calling `/api/chat/spaces` |
| Accounts (FR-27) | `LinkedAccount[]` list + link + stats | `/api/accounts/me` (single) + no link/stats | Add `/api/accounts` (list) + `/api/accounts/stats` to backend, OR simplify frontend to use `/api/accounts/me` |
| Subscriptions | `Subscription[]` (standalone) | Feed sources (inside `/api/feed/sources`) | Add `/api/subscriptions` wrapper on backend, OR rewrite frontend to use feed sources API |

**1.3 — Missing backend routes (add if needed)**
- `/api/accounts` (list linked accounts) — add if the accounts screen needs it
- `/api/subscriptions` (standalone subscription CRUD) — add or use feed sources
- `/api/events/discover` + `/api/events/my-rsvps` — add if events screen needs them
- `/api/profile/relationships` — add if profile screen needs bulk follow status

**1.4 — Verify each fix**
After each rename/rewrite: `curl -sk https://test.bytescape.social{endpoint}` → must return 200 or 401 (not 404).

### Phase 2: Critical Bug Fixes (2-3 days)

**Goal:** Fix the blocking bugs from the user testing checklist.

**2.1 — Profile stats (C4)**
- Trace `get_profile` in `bytescape-server/src/api/profile.rs`
- The stats query likely counts only local DB records, not Bluesky firehose data
- Fix: aggregate from both the app DB (archive posts) and the AppView index (Bluesky posts/followers/following)
- Verify: profile for `lovingisliving.bsky.social` shows `90 posts / 99 followers / 219 following`

**2.2 — Profile tabs (H1)**
- `ProfileTabs.tsx` exists but isn't rendered in `ProfileScreen.tsx`
- Add `<ProfileTabs />` to the profile render path, below the header, above the feed
- Verify: tab row renders, switching tabs doesn't blank the page

**2.3 — Onboarding tour (H2)**
- `OnboardingTour.tsx` completion handler must set `localStorage.setItem('onboarding_complete', 'true')`
- Check: is it setting the flag? Is the flag check in `App.tsx:84` reading the right key?
- Verify: tour runs once on first login, never again

**2.4 — Visitor counter (H3)**
- Backend `get_profile` must increment `visitor_count` on every page load (owner included)
- Check: is the increment conditional on auth? It shouldn't be.
- Verify: counter increments on reload, visible to logged-out viewers (fix layout so logged-out can scroll)

**2.5 — Post creation (C3)**
- `ComposerModal.tsx` must POST to `/api/feed/post` (correct path)
- The [+] floating action button must be present on the profile feed and the main feed
- Verify: create a post → appears in feed → persists on refresh

**2.6 — Comments (C3)**
- `feedApi.reply()` calls `/api/feed/comments` (POST) — correct path
- Check: is the request body shape correct? Backend expects `{uri, text, parent_id}`
- Verify: comment on a post → renders under it → persists on reload

**2.7 — Profile edits persistence (C5)**
- Trace `update_my_profile` in `bytescape-server/src/api/profile.rs`
- Check: are `bio` and `display_name` being written to the `app.bsky.actor.profile` PDS record? Or only to app DB?
- For Bluesky-hosted users, identity edits must go via XRPC to bsky.social (AD-01b write table)
- Verify: edit bio → logout → login → bio persists

**2.8 — Widget resize (C2)**
- `ProfileGrid.tsx` resize logic is broken — widgets snap to wrong sizes
- Rewrite: use `react-grid-layout` or implement proper grid snapping with min/max constraints
- Default widget sizes: each widget type should have a sensible default (not "huge")
- Verify: add a widget → appears at reasonable size → resize works smoothly → snaps to grid

### Phase 3: Design Polish (1-2 days)

**Goal:** Make the product look like the vision — "top of the line web design, straight out of 1999."

**3.1 — Default aesthetic**
- Make the 1999 GeoCities theme the default
- Add thick borders (3px+ `ridge`/`outset`), visible gaps between widgets, background patterns
- Make each widget look like a Windows 95 window (title bar, beveled border, content area)

**3.2 — Remove per-widget gear icons**
- Remove the gear icon from every widget (user feedback 5.4)
- Add a single "Edit Theme" button next to "Add Widget" at the top

**3.3 — Fix the [+] button position**
- Ensure the [+] button doesn't overlap the gear icon (user feedback 5.5)
- Place it as a floating action button or in the profile toolbar

**3.4 — Remove interests from profile header**
- User feedback 5.2: remove interests from the profile header (keep as feed feature)
- Remove `InterestWidget` from the default profile layout
- Keep interests as an optional widget users can add

**3.5 — Profile header layout**
- Fix overflow (user feedback 5.1) — dynamic height, flex-wrap, better space utilization
- Long-term: make the header a mini-grid (user's suggestion)

### Phase 4: Feature Completion (ongoing)

**Goal:** Build out the remaining features to match the PRD.

**4.1 — Games screen (FR-18)**
- Backend `/api/games` exists and serves 200
- Add a `GamesScreen.tsx` that lists games from the API with links out

**4.2 — Media screen (FR-12)**
- Backend `/api/media` exists and serves 200
- Add a `MediaScreen.tsx` with a grid gallery + lightbox

**4.3 — Find Friends UI (FR-4)**
- Backend `/api/social-graph/matches` exists (401 — auth required)
- Add a "Find Friends" screen or modal that calls the matches endpoint after import

**4.4 — Search UI (FR-29)**
- Backend `/api/search` exists
- Add a global search bar that calls the endpoint

**4.5 — Chat rewrite (FR-19)**
- Rewrite `apiChat.ts` to use `/api/chat/convos` (Bluesky XRPC)
- Adapt the response shape or rewrite `ChatScreen.tsx` to use the Bluesky convo model directly

**4.6 — Groups rewrite (FR-20)**
- Rewrite `ForumsScreen.tsx` → `GroupsScreen.tsx` using `/api/chat/spaces` + rooms

**4.7 — Missing 4th theme (FR-9)**
- Add "Modern/Clean" theme — the clean, minimal aesthetic for users who don't want retro

### Phase 5: Hardening (ongoing)

**5.1 — Remove `unwrap()` calls**
- Audit 70 instances in backend. Replace with `?` operator or `.unwrap_or_default()`.
- Prioritize request handler paths (anything in `src/api/`).

**5.2 — Accessibility (§8)**
- aria-labels on all icon-only buttons
- Focus trap in modals (composer, identity, theme editor, comment popup)
- `prefers-reduced-motion` respected (the blink animation should be disabled)

**5.3 — Cloudflare WAF (H5)**
- Configure Cloudflare to allow `/oauth/client-metadata.json` and `/api/health`
- This is infrastructure, not code

**5.4 — Data export + GDPR compliance**
- `/api/accounts/export` exists but frontend export function calls wrong path
- Fix the path and verify the export produces a downloadable file

---

## Part 7: Recommended Approach

### Stop using the Software Factory for implementation.

The factory's value was supposed to be parallel implementation. In practice:
- It produced work that needed significant manual review and rework
- It broke the API contract by working on backend and frontend in separate worktrees without a shared contract
- It left 210 orphaned branches and fragmented git history
- The convergence model (3-round review + takeover) sounds good in theory but added overhead without improving quality over direct development

**The factory has value as a model benchmarking tool** — testing how different models approach the same problem. But for implementation, direct development (you + the assistant in terminal, verifying each change against the live site) produced better results. The login fix, schema compat, feed aliases, and live deploy were all done directly and they work.

### Work directly, verify against the live site.

The pattern that worked:
1. Identify the bug (from the checklist or live testing)
2. Fix it in the source (`bytescape-server/` or `bytescape-frontend/`)
3. Build (`cargo build` / `npm run build`)
4. Deploy to the live site
5. Verify with `curl` or browser

This is slower per-feature than the factory's theoretical parallelism, but it produces **working** features with **verified** results. The factory produced unverified, partially-merged, contract-broken work.

### Priority order

1. **Phase 0 (Stabilize)** — today. Clean repo, remove dead code, build clean.
2. **Phase 1 (Contract reconciliation)** — this week. This is the biggest lift but the highest leverage. Once the contract is aligned, ~60% of the product unblocks.
3. **Phase 2 (Critical bugs)** — this week. The widget system, post creation, comments, stats, and persistence fixes.
4. **Phase 3 (Design polish)** — next week. The 1999 aesthetic, widget window styling, header fix.
5. **Phase 4 (Feature completion)** — ongoing. Games, media, search, chat rewrite, groups rewrite.
6. **Phase 5 (Hardening)** — ongoing. Unwrap removal, accessibility, Cloudflare, GDPR.

---

## Part 8: Summary Scorecard

| Area | Vision | Current State | Gap |
|------|--------|---------------|-----|
| **Data Liberation** | Archive import (FB/IG/Threads), social graph, vault, RSS | Vault works; import pipeline exists but frontend calls wrong paths; no Find Friends UI; no RSS | **Large** — flagship feature broken |
| **Personalized Experience** | Widget grid, themes, feed, profile feed, composer, reactions, wall, notifications, mutes | Widget system exists but broken; feed partially works; composer broken; mutes wrong path; wall/notifications exist but untested | **Large** — centerpiece broken |
| **Fun and Useful** | Events, games, chat, groups, marketplace, search | Events partially work; games backend only; chat/groups model mismatch; marketplace partially works; no search UI | **Large** — mostly broken |
| **Infrastructure** | OAuth, PDS, AppView, search | OAuth works; PDS/AppView exist; search backend exists | **Small** — infrastructure is the strongest area |
| **Design** | 1999 retro, widget windows, portal feel, hit counter | 3 themes exist (1999 is good), but widget system broken, no portal feel, counter broken | **Medium** — aesthetic exists but not applied |
| **Codebase health** | Clean, maintainable, single source of truth | 223 branches, dead code, 70 unwrap calls, contract break | **Poor** — needs cleanup |

**Bottom line:** The vision is excellent, the architecture is sound, and the infrastructure works. But the frontend-backend contract break makes most of the product non-functional, the widget system (the key differentiator) is broken, and the codebase needs cleanup. The recovery is straightforward: align the contract, fix the critical bugs, clean the repo, then build forward. The factory should be retired for implementation — it caused more damage than it prevented.