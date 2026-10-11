# Epic 1: Customizable Profile & Identity

**Status:** Approved (2026-08-14)
**Owner:** User (product owner)
**Scope:** Profile page — the anchor screen users land on after signup.

Users own their presence: a drag-and-drop widget grid, themes that can skin the whole
app, deep per-widget control, a unified feed, a guestbook wall, and a retro visitor
counter. Built as **targeted edits to the existing v1 profile** (which already has a
working drag-drop grid) — polish and extend, never rewrite from scratch. Each story is
reviewed by the product owner before merge.

## Goal

A profile that feels like *theirs*, not a generic template — the v2 launch pillar
"Personalized Experience" made concrete, with the "modernized MySpace" level of creative
control the PRD promises.

## Functional Requirements Covered

| FR | Requirement |
|----|-------------|
| FR-9 | Customizable Profiles (grid, 16 widget types, themes, per-widget customization, app-DB storage, custom nav pages, custom CSS, app-wide theme, mobile collapse, public viewing) |
| FR-11 | Profile Feed (unified live + imported, sortable by source/type) |
| FR-24 | Wall Posts (app-DB, login-gated, owner-delete, promote-to-feed, notify owner, v1 guestbook skin) |
| FR-25 | Notifications — the `profile_comment` trigger only (the rest of the notification system is out of this epic) |
| SM-5 | Profile customization — ≥40% of users customize within 14 days |

## Non-Functional Requirements Covered

- Profile pages load within 2 seconds (p95) — NFR Performance.
- v2.0 accessibility floor (platform chrome guarantee) — NFR Accessibility.

## Design Sources (authoritative)

- `wiki/design/screens/profile.md` — Profile screen spec.
- `wiki/product/prd.md` — PRD (FR-9, FR-11, FR-24, FR-25).
- `wiki/architecture/decisions.md` — AD-01b (one PDS per user), AD-01c (lexicons; profile identity is an `app.bsky.actor.profile` record).
- `_bmad-output/ux-designs/ux-bytescape-profile-2026-08-09/DESIGN.md` + `EXPERIENCE.md` — final UX design contract. On conflict, the UX spines are authoritative.
- `wiki/backend/database.md` — app-DB storage of widget layout/theme.

## Decisions Locked (2026-08-14), Product Owner

- **One epic.** All Profile work is one epic with ordered stories. Rationale: every story
  touches the same profile component tree; Profile UX is `final`, so direction-change risk
  is low (BMad: prefer fewer, larger epics when the outcome is certain).
- **Profile-first build order.** Users land on their profile after signup, so the scaffold
  comes first; the feed (story 1.4) follows the base surfaces.
- **Onboarding tour deferred.** The first-visit coach-mark tour caused its own process
  friction. It is NOT part of this epic; it moves to a future `Onboarding` epic.
- **Build on v1, don't rewrite.** The existing v1 drag-drop grid works well and is reused
  directly. Work targets reliability + a deeper customization surface.
- **Customization extension.** The widget-theme model is expanded beyond the original UX
  spec — see the Decision Overrides block in `wiki/design/screens/profile.md`.

## Story List (build order)

| # | Story | Delivers |
|---|-------|----------|
| 1.1 | Profile scaffold + grid | Page shell, 20-col grid, default layout, public viewing |
| 1.2 | Header + identity edit | Banner/avatar/name/bio/stats, identity modal, follow button |
| 1.3 | Nav + custom pages | Nav widget, page switching, custom pages, responsive nav |
| 1.4 | Profile feed | Unified live + imported timeline, filters, pagination, [+] Post/Import |
| 1.5 | Theme system | 4 presets, app-wide toggle, instant swap |
| 1.6 | Per-widget editor + custom CSS | Deep per-widget control incl. expanded corners/borders/bg-images |
| 1.7 | Edit mode + widget catalog | Drag/resize/collision, add/delete widgets, save/cancel/reset |
| 1.8 | Interests | Tag chips, gear picker, server sync |
| 1.9 | Visitor counter | True visit counter (owner-excluded only), odometer styling |
| 1.10 | Wall + comments | Guestbook wall, comment flow, owner-delete, promote-to-feed |
| 1.11 | States + accessibility floor | Loading/error/empty/offline states + launch a11y guarantee |

---

## Story 1.1: Profile Scaffold + Grid

As a user,
I want my profile to render on a stable drag-and-drop grid with a sensible default layout,
so that I have a base to customize and visitors can see me.

**Acceptance Criteria:**

- **Given** a newly created user, **when** they open their profile, **then** the
  `DEFAULT_LAYOUT` renders: Navigation (25%) / Header + Feed (50%) / Interests + Visitor
  Counter (25%), on a 20-column grid with `rowHeight` 10, 16px margins, and no
  auto-compaction.
- **Given** any user's profile, **when** an unauthenticated visitor opens `/@{handle}`,
  **then** they can view the profile, feed, and interests without an account (FR-9 public
  viewing).
- **Given** an empty `widget_layout` (new user), **when** the grid mounts, **then** it
  renders the default layout with no "empty grid" state for visitors.
- **Given** a loaded profile, **when** the viewport is ≤900px, **then** the layout stacks
  to a single column, and modals render full-screen sheets below 900px.

**Sources:** FR-9; UX DESIGN `ProfileGrid`; UX EXPERIENCE `Information Architecture`,
`Empty` states. Build on the existing v1 profile shell.

---

## Story 1.2: Header + Identity Edit

As a user,
I want to set my banner, avatar, name, bio, and detail fields,
so that visitors see who I am at a glance.

**Acceptance Criteria:**

- **Given** a profile, **when** it renders, **then** the header shows banner (120px
  desktop / 88px mobile), overlapping avatar (80px, accent ring), display name, handle,
  bio, and an account badge (Bytescape vs Bluesky).
- **Given** identity detail fields are present, **when** the header renders, **then** the
  visible fields display as chips: 📍 location, 🎂 birthday/age, 💼 occupation, ❤️
  relationship, 🏷️ pronouns, 🔗 website.
- **Given** the owner, **when** they open the IdentityEditModal, **then** they can edit
  display name, bio, avatar, banner, and detail fields with upload preview, and save
  through the profile API.
- **Given** a Bluesky-hosted user, **when** identity fields save, **then** they forward to
  bsky.social via XRPC; a failure shows "Reconnect your Bluesky account to make changes"
  with a re-auth action.
- **Given** no avatar/banner/bio, **then** an initials fallback / neutral block / omitted
  field renders (never "No bio").
- **Given** a visitor viewing another's profile, **when** the header renders, **then** a
  Follow button appears (all viewports).
- **Given** the owner or an edit-mode session, **when** the header renders, **then** the
  Follow button and toolbar are hidden.

**Sources:** FR-9; UX DESIGN `ProfileHeaderBar`, `IdentityEditModal`; UX EXPERIENCE
`Interaction Primitives`, viewer-role matrix.

---

## Story 1.3: Nav + Custom Pages

As a user,
I want to move between my profile sections and add custom pages,
so that my profile is organized and extensible.

**Acceptance Criteria:**

- **Given** a profile, **when** it renders, **then** a Navigation widget is present with
  Profile (default), Followers, and Following items — the last two non-removable.
- **Given** the owner, **when** they use the add-page form, **then** they can add removable
  custom pages (Blog, Gallery, Custom Link); custom pages are removable, and default items
  are not.
- **Given** a nav item is clicked, **when** the page switches, **then** Profile shows the
  widget grid, Followers/Following show their full-size widget (nav stays visible), and
  custom pages render their page shell.
- **Given** the viewport drops to 900–1200px, **then** the nav collapses to a horizontal
  pill bar; **given** ≤900px, **then** it becomes a hamburger dropdown.
- **Given** the owner deletes the Navigation widget, **then** page switching disappears and
  the Profile grid remains the default surface.
- **Given** a custom page, **when** it loads, **then** it inherits the parent loading,
  error, and empty patterns (Blog: "No posts yet."; Gallery: "No media yet."; Custom Link:
  renders the redirect target).

**Sources:** FR-9; UX DESIGN `ProfileNav`; UX EXPERIENCE `Information Architecture` nav
pages, `Empty`/`Error` states. Custom pages are launch scope (kept in this epic).

---

## Story 1.4: Profile Feed

As a user,
I want a unified timeline of my live and imported posts,
so that my history and my updates appear in one place on my profile.

**Acceptance Criteria:**

- **Given** a profile, **when** the feed renders, **then** it mixes `app.bsky.feed.post`
  (delivered) and `com.bytescape.archive.post` (imported, not delivered to followers),
  chronological by default (FR-11).
- **Given** the feed, **when** posts render, **then** imported posts are tagged
  `📦 imported · {platform}` and live posts are unmarked or `🦋 live`; source badges use
  the badge palette (color is never the sole signal — a name/icon accompanies it).
- **Given** the feed, **when** a source or type filter chip is active, **then** the feed
  refetches with that filter; "Clear all" resets to "All".
- **Given** the feed is scrolled to within 5 posts of the bottom, **then** the next page
  loads via cursor-based pagination (appends a spinner row; existing cards stay — no full
  re-render).
- **Given** the owner, **when** they open the `[+]` dropdown, **then** they get "✏️ Post"
  (opens ComposerModal portaled to body) and "📦 Import" (opens ImportStep portaled to
  body). The profile is the primary import surface.
- **Given** a filter returns nothing, **then** "Nothing from {source} yet." renders with a
  clear-filter action.
- **Given** no posts, **when** the owner views, **then** "No posts yet. Click [+] to make
  your first post."; a visitor sees "No posts yet."

**Sources:** FR-11; UX DESIGN `ProfileFeed`, `SourceBadge`, `FilterChip`; UX EXPERIENCE
`Interaction Primitives` (filter chip, scroll), `Empty` states.

---

## Story 1.5: Theme System

As a user,
I want to choose a theme that can apply across the app,
so that my presence feels like mine everywhere, not just on my profile.

**Acceptance Criteria:**

- **Given** the theme selector, **when** the owner opens it, **then** four presets are
  offered: Terminal, GeoCities 1999, Windows XP Aero, and Modern/Clean.
- **Given** a theme is selected, **when** "Apply theme across the app" is checked (default),
  **then** the theme's CSS custom properties mount on the app root and chrome inherits it;
  **given** it is unchecked, **then** the theme is profile-only.
- **Given** a theme is applied, **when** it swaps, **then** it is instant — no transition or
  animation (respects `prefers-reduced-motion`).
- **Given** a user's profile, **when** a visitor views it, **then** they always see the
  owner's theme; the visitor's own theme never overrides another's profile.
- **Given** the default state, **then** the active theme is written to `users.theme` with
  `users.theme_app_wide` per the app-DB convention.

**Sources:** FR-9; UX DESIGN `Typography`/theme tokens, `IdentityEditModal`; UX
EXPERIENCE `Interaction Primitives` (theme apply), `Footnote: Theme application scope`,
`Footnote: Two-layer model`. Theme work touches the app shell (chrome inheritance) — keep
the two-layer model: chrome stays legible; the theme never breaks navigation/modals.

---

## Story 1.6: Per-Widget Editor + Custom CSS

As a user,
I want deep per-widget control,
so that my profile is highly flexible and expressive.

**Acceptance Criteria:**

- **Given** the owner in edit mode, **when** they open the WidgetThemeEditor, **then** they
  can set background color, border color, text color, font family (System / Monospace /
  Retro / Comic Sans / Segoe UI), padding, and shadow, with a live preview of the target
  widget.
- **Given** the editor, **when** the owner adjusts corner radius, **then** the range is
  0–80px (amplified beyond the original 0–24px, which was too subtle to read) plus a
  **beveled** corner style option (diagonal-cut), so corners range crisp → fully round →
  chunky beveled.
- **Given** the editor, **when** the owner adjusts borders, **then** they control border
  thickness (stepped 0–8px) and pattern styles (solid / dashed / dotted / double).
- **Given** the editor, **when** the owner sets a background image, **then** they provide a
  URL and an overlay/opacity control so text stays legible over it (URL-based v1; upload +
  reusable library is future).
- **Given** the editor, **when** "apply to all widgets" is chosen, **then** the settings
  replicate across widgets.
- **Given** the owner, **when** they use the custom CSS editor, **then** it accepts a
  sanitized/allowlisted subset that never applies to edit-mode chrome; a rejected rule
  yields an inline error naming the offending rule, with edits retained.
- **Given** a saved per-widget theme, **when** the profile reloads, **then** it restores
  from the app DB (`users.widget_themes`) — never device-local storage.

**Sources:** FR-9; UX DESIGN `WidgetThemeEditor`; UX EXPERIENCE `Component Patterns`,
`Flow 4` (custom CSS failure handling). **Decision Overrides (2026-08-14):** this story
implements the expanded customization decisions — see the Decision Overrides block in
`wiki/design/screens/profile.md`.

---

## Story 1.7: Edit Mode + Widget Catalog

As a user,
I want to drag, resize, add, and delete widgets,
so that I fully control my profile layout.

**Acceptance Criteria:**

- **Given** the owner in edit mode, **when** they hover a widget, **then** drag handles and
  resize handles appear; dragging shows a raised pick-up visual, anchor points, and a cued
  landing position.
- **Given** the grid in edit mode, **when** widgets are moved/resized, **then** collision
  prevention is on and widgets stay where placed (`compactType=null` — no auto-compaction).
- **Given** the owner, **when** they add a widget, **then** the catalog offers the widget
  types from the grid's widget set; **when** they delete a content-bearing widget, **then**
  a DeleteConfirmation modal appears (not dismissable by clicking outside; Escape =
  Cancel).
- **Given** the toolbar, **when** there are unsaved changes, **then** Save and Cancel are
  enabled; Cancel and route-leave trigger an unsaved-changes confirmation; **when** clean,
  **then** Save/Reset are disabled.
- **Given** the owner deletes all widgets, **then** a dashed "Add a widget" drop hint
  renders with the toolbar palette; visitors see the empty area as-is.
- **Given** the mobile layout, **when** the owner reorders widgets, **then** it changes the
  mobile stack only and never affects desktop grid positions (independent information
  surface).
- **Given** a save, **then** it persists `widget_layout` + `widget_themes` via the profile
  update API; a failure stays in edit mode with an inline error and edits retained.

**Sources:** FR-9; UX DESIGN `ProfileGrid`, `DeleteConfirmation`; UX EXPERIENCE
`Component Patterns`, `Edit mode` states. Reuse the existing v1 drag-drop grid
implementation and fix reliability issues rather than rewriting it.

---

## Story 1.8: Interests

As a user,
I want to select interests displayed as tags,
so that visitors understand me and I bootstrap my feed subscriptions.

**Acceptance Criteria:**

- **Given** a profile, **when** the Interests widget renders, **then** it shows accent-tinted
  chips (max 20; scroll past 8).
- **Given** the owner, **when** they click the gear ⚙, **then** the InterestPicker opens
  with a static category grid plus a manual entry input (no suggestion engine).
- **Given** a saved interest set, **when** it syncs, **then** it persists to the server
  (source of truth) and bootstraps subscriptions; a failure reverts with a toast.
- **Given** no interests, **when** the owner views, **then** "No interests yet. Click ⚙ to
  add some."; a visitor sees "No interests selected."
- **Given** a visitor, **then** the widget is read-only (no gear).

**Sources:** FR-9; UX DESIGN `InterestWidget`; UX EXPERIENCE `Component Patterns`,
`Empty` states.

---

## Story 1.9: Visitor Counter

As a user,
I want a true visit counter on my profile,
so that I can see how many times people have actually visited.

**Acceptance Criteria:**

- **Given** a profile, **when** an authenticated visitor (not the owner) loads the page,
  **then** the server-side `visitor_count` increments by 1 — every logged-in visit counts,
  with no dedup (a person returning 5 times adds 5).
- **Given** an anonymous visitor loads a public profile, **when** the page renders (FR-9
  public viewing), **then** the count increments by 1 — anonymous visits count too.
- **Given** the owner loads their own profile, **when** the page renders, **then** the count
  does NOT increment (the owner's own views are the only excluded ones).
- **Given** the counter, **when** it renders, **then** it shows retro odometer digits (VT323,
  leading zeros, inset shadow housing) with a readable text alternative (digits are
  decorative).
- **Given** the widget is removed, **when** it is re-added, **then** the true count is
  restored (count persists server-side whether or not the widget is placed).
- **Given** the profile, **then** there is NO comment affordance on the counter — comments
  belong to the Wall (story 1.10). The counter is a pure visit count.

**Sources:** FR-9; UX DESIGN `VisitorCounter` (styling only); **Decision Override
D-2026-08-14-D** in `wiki/design/screens/profile.md`. Overrides the original 2026-08-09
"owner included, comments decoupled" decision — comments are removed (wall's job) and only
the owner's own visits are excluded (logged-in and anonymous visitors both count).

---

## Story 1.10: Wall + Comments

As a user,
I want a guestbook wall where visitors sign,
so that my profile invites interaction.

**Acceptance Criteria:**

- **Given** a profile, **when** the Wall widget renders, **then** it shows the guestbook skin
  ("📖 Sign My Guestbook!" header in retro display font) with zebra-striped entries and a
  "Submit Entry" affordance (the v1 guestbook is the initial skin).
- **Given** a visitor, **when** they submit an entry, **then** it requires login (anonymous
  users route to login and return); the CommentPopup accepts text + media only.
- **Given** a posted entry, **when** the owner views, **then** they can delete any entry via
  ✕ (optimistic; deletion never affects the visitor counter) and the owner is notified via
  the `profile_comment` notification type (FR-25).
- **Given** an entry, **when** the owner chooses promote-to-feed, **then** it publishes as an
  `app.bsky.feed.post`.
- **Given** a submission failure, **then** an inline error shows in the CommentPopup, text
  is retained, and retry is available (user work is never dropped).
- **Given** the default layout, **then** the Wall is placed in the center column below the
  feed.

**Sources:** FR-24, FR-25 (`profile_comment`); UX DESIGN `Wall`, `CommentPopup`, `DeleteConfirmation`;
UX EXPERIENCE `Component Patterns`, `Interaction Primitives` (wall/✕).

---

## Story 1.11: States + Accessibility Floor

As a user,
I want reliable loading, error, empty, and offline behavior with accessible chrome,
so that my profile works for everyone on every connection.

**Acceptance Criteria:**

- **Given** a profile load, **then** whole-screen shows column skeletons (header block,
  3 post-card shimmers, interest tag shimmers) while nav renders immediately from static
  defaults; feed fetches append a spinner row without full re-render.
- **Given** a network/5xx fetch failure, **then** an error panel with a retry button shows;
  a 404 shows "Profile not found" plus a search-hint; a suspended/deleted user shows a
  tombstone card ("This account is gone" + handle).
- **Given** a save failure (layout/identity), **then** an inline error appears near the
  toolbar/modal and the user's edits are retained (never a full-screen error, never dropped
  work).
- **Given** the app is offline, **then** feed/counter load from cache or degrade gracefully;
  an attempted save shows "You're offline. Changes saved locally." with sync on reconnect.
- **Given** any surface, **then** the v2.0 accessibility floor applies to platform chrome:
  aria-labels on icon-only buttons (⚙ ✕ 📝 [+] search filter), focus trap + return in
  modals, Escape closes modals/dropdowns, form labels on all inputs, aria-live for
  optimistic updates, counter text alternative, color-not-only-signal on badges/chips/
  status, and `prefers-reduced-motion`.
- **Given** the profile, **when** it loads on a standard connection, **then** it completes
  within 2 seconds (p95).

**Sources:** UX EXPERIENCE `State Patterns`, `Accessibility Floor` (v2.0 scope); NFR
Performance/Accessibility. This is a hardening/QA pass over the surfaces from stories 1.1–1.10.
