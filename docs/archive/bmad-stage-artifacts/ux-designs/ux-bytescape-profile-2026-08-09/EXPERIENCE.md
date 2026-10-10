---
name: Bytescape
status: final
updated: 2026-08-09
project: Bytescape
designer: BMad UX
sources:
  - _bmad-output/ux-designs/ux-bytescape-profile-2026-08-09/.memlog.md
  - wiki/design/screens/profile.md
  - wiki/product/prd.md
  - _ref/artifacts/_bmad-output/ux-designs/ux-bytescape-feed-2026-07-15/DESIGN.md
  - _ref/artifacts/_bmad-output/ux-designs/ux-bytescape-feed-2026-07-15/EXPERIENCE.md
---

# Bytescape Profile — Experience Spine

## Foundation

**Form factor:** Responsive web app (see Responsive & Platform for breakpoints and the PWA interim path).
**UI system:** Custom React SPA. React 19 + Vite + TypeScript. Existing patterns: useState/useEffect, localStorage caching, custom DOM event bus (`bytescape:profileUpdated`, `bytescape:refreshFeed`, `bytescape:interestsUpdated`, `bytescape:tourAction`).
**Visual identity:** See DESIGN.md. The two-layer model governs all surfaces — platform chrome is warm but restrained (friendly and approachable, never effusive) and consistent; user content is full-flexibility variable.

## Information Architecture

### Desktop (>1200px)

```
┌────────────────────────────────────────────────────────────────────────────┐
│ TOOLBAR (own profile only)                    [✏️ Edit Profile]            │
├──────────────────┬─────────────────────────────────────┬───────────────────┤
│ NAVIGATION  25%  │  HEADER (profile_header widget) 50% │ INTERESTS    25%  │
│ ┌──────────────┐ │  ┌─────────────────────────────────┐│ ┌───────────────┐ │
│ │ Navigation   │ │  │ [banner image]                  ││ │ ⭐ Interests ⚙│ │
│ │  (widget —   │ │  │   ┌────┐  Display Name          ││ │               │ │
│ │   movable)   │ │  │   │ av │  @handle               ││ │ 🎮 Gaming     │ │
│ │ ▸ 👤 Profile │ │  │   └────┘  bio text...           ││ │ 🎵 Music      │ │
│ │ ▸ 👥 Followers│ │  │   📍 loc · 🎂 bday · ⭐ ints    ││ │ 📚 Books      │ │
│ │ ▸ 👤 Following│ │  │   12 posts · 45 followers · 30  ││ │               │ │
│ │              │ │  └─────────────────────────────────┘│ └───────────────┘ │
│ │ ──────────── │ │  ┌─ FEED (posts widget) ────────[+]┐│ │ ┌───────────────┐ │
│ │ + Add page   │ │  │ [All ▾] [Source ▾] [Type ▾]     ││ │ 👁 001,043     │ │
│ │  (own only)  │ │  │ ┌─ post card ──────────────────┐││ │               │ │
│ └──────────────┘ │  │ │ author · date · 📦 imported  │││ │ [📝 Leave a   │ │
│                  │  │ └──────────────────────────────┘││ │  comment]     │ │
│                  │  │        [ Load more ]            ││ │               │ │
│                  │  └─────────────────────────────────┘│ │ @mika — "love │ │
│                  │                                     │ │  the theme!"  │ │
│                  │                                     │ └───────────────┘ │
├──────────────────┴─────────────────────────────────────┴───────────────────┤
│  grid: 20 cols · rowHeight 10 · no compaction · margin 16px               │
└────────────────────────────────────────────────────────────────────────────┘
```

Everything is a widget — including the nav. Columns are the default placement, not hard structure. Users can drag any widget anywhere, delete any widget, add new widgets from the catalog. The default composition demonstrates customization potential.

### Tablet (900–1200px)

Nav collapses to horizontal pill bar above content. Grid drops to two effective columns. Widgets reflow.

### Mobile (≤900px)

Single column. Hamburger dropdown for nav. Widgets stack in **mobile order — a separate arrangement from the desktop grid.** Moving a widget up/down on mobile changes the mobile stack only and never affects grid position. This is an intentional architectural decision.

### Nav pages

| Page | What renders |
|---|---|
| Profile (default) | The widget grid described above |
| Followers | The `friends` widget expanded to full size (nav stays visible) |
| Following | The `following` widget expanded to full size (nav stays visible) |
| Custom pages (Blog / Gallery / Custom Link) | Their respective page shell — launch scope |

### Viewer-role matrix

| Affordance | Owner | Auth visitor | Anon visitor |
|---|---|---|---|
| View profile/feed/interests | Yes | Yes | Yes (FR-9 public viewing) |
| Follow button | Hidden | Yes | Yes → login redirect |
| Wall comment / visit comment | Hidden (self-visits count toward the number) | Yes (login required) | View count; comment → login redirect |
| Edit Profile / toolbar | Yes | Hidden | Hidden |
| [+] Post/Import | Yes | Hidden | Hidden |
| Interests gear | Yes | Hidden | Hidden |
| Add/remove nav pages | Yes | Hidden | Hidden |

**Spine wins on conflict.** Where this spine or DESIGN.md disagrees with the profile screen spec or any mock, the spines are authoritative.

## Voice and Tone

Brand voice: **"The helpful and fun assistant that lets you express yourself and build your home on the open web."** Assistive/companion platform voice — frames user expression, never competes with it.

### Voice system

| Dimension | Rule |
|---|---|
| Personality | Warm but restrained. The platform is a helpful companion, not a cheerleader. |
| Retro relationship | Flavor, not identity. Retro language (">" prompts, "visitor №") appears in Terminal theme; other themes may use it or not. |
| User expression | Full flexibility. Users choose their own voice through themes, widgets, and content. Platform voice never overrides or echoes user voice. |
| Inconsistency | Inconsistency reads as broken. Platform behavior must be coherent across themes and surfaces. |
| Privacy | Felt more than said. Behavior is the primary signal: no tracking, no cookies, counter learns nothing. At least one explicit mention that Bytescape doesn't track user activity or use data for marketing. Matter-of-fact, not marketing. |

### Microcopy rules

| Do | Don't |
|---|---|
| "No posts yet. Click [+] to make your first post." | "Looks like you haven't started posting yet! Get started by..." |
| "No interests yet. Click ⚙ to add some." | "You haven't selected any interests. Why not browse our curated categories?" |
| "Saved." | "✓ Your profile has been updated successfully!" |
| "This profile is limited" (private, future) | "This account has restricted their profile to approved followers only." |
| "Following" → hover → "Unfollow" | "Unfollow this person?" confirmation popup |
| Short, complete sentences. | Exclamation marks, emoji in platform copy, motivational language. |

## Component Patterns

Behavioral. Visual specs live in `DESIGN.md.Components`.

| Component | Use | Behavioral rules |
|---|---|---|
| ProfileGrid | Profile (owner + edit) | Drag/drop/resize only in edit mode. Collision prevention on. `compactType=null` — widgets stay where placed. Theme resolution per widget via CSS variables. |
| ProfileHeaderBar | Profile (all viewers) | Banner + avatar + identity + stats. Follow button for visitors (all viewports — desktop included). Edit mode swaps to inline inputs. Account badge (Bytescape vs Bluesky). |
| ProfileNav | Profile (all viewers) | Widget: page switcher. Default items non-removable. Custom items removable. Add-page form (own only). On tablet: pill bar. On mobile: hamburger dropdown. Delete the nav widget → page switching disappears; Profile grid is default. |
| ProfileFeed | Profile (all viewers) | Unified timeline, chronological. Source + type filter bar. [+] dropdown (own only): Post → ComposerModal, Import → ImportStep. Cursor-based pagination (fixed from v1). Source badges on imported posts. |
| VisitorCounter | Profile (all viewers) | Automatic count on every page load — owner included. Retro odometer digits. "📝 Leave a comment" button (login required). Recent comments list with owner-delete. Count persists server-side whether or not widget is placed. |
| Wall | Profile (all visitors) | Guestbook skin. Login-required posting. Owner-delete. Owner notification (`profile_comment` type via existing bell). Promote-to-feed. Visitor counter comments are seed data. |
| CommentPopup | Wall + visitor counter | Same shell as ComposerModal. Text + media only. No mood/tagging/location/visibility/cross-post/char-counter. Login required. Anonymous routes to login, returns after. |
| IdentityEditModal | Profile (owner) | Edit identity fields + theme selector + "Apply theme across the app" checkbox. Saves to profile API. Avatar/header upload with preview. |
| WidgetThemeEditor | Profile (owner, edit mode) | Per-widget: bg, border, radius, text, font, padding, shadow. Live preview. Apply-to-all option. Preset swatches per active theme. Font picker includes Comic Sans. Custom CSS editor (power user): sanitized/allowlisted subset, never applies to edit-mode chrome. |
| OnboardingTour | Profile (owner, first visit) | Coach-mark overlay. Steps: interests → post → import → customize. Anchors via `data-tour`. Static highlight — no motion. Drives UI via custom event bus. |
| InterestWidget | Profile (all viewers) | Tag chips, max 20. Gear ⚙ (own only) opens picker. Picker: static category list + manual entry. No suggestion engine. Read-only for visitors (no gear). Saving syncs to server (source of truth) + bootstraps subscriptions. |
| FollowButton | Profile (visitors) | Optimistic update: flip to "Following" + count +1. Rollback on error + toast. "Following" hover reveals "Unfollow". Hidden for own profile and in edit mode. |
| SourceBadge | Profile feed post cards | Pill label showing content source. Color is never the sole signal — carries the platform name/icon alongside. Imported posts: "📦 imported · {platform}". Live posts: unmarked or "🦋 live". |
| FilterChip | Profile feed filter bar | Removable pill. Click removes the chip and refetches. "Clear all" resets to "All". Active/inactive states per DESIGN.md. |

## State Patterns

### Loading

| Surface | Treatment |
|---|---|
| Whole screen | Column skeletons: header block shimmer, 3 post-card shimmers, interest tag shimmers. Nav renders immediately (static defaults). |
| Feed page fetch | Spinner row appended; existing cards stay (no full-skeleton re-render). |
| Follow action | Button text `...` (kept from v1). |
| Widget content load | Individual widget skeleton or spinner; grid layout visible immediately. |

### Error

| Case | Treatment |
|---|---|
| Profile fetch fails (network/5xx) | Error panel with retry button. |
| User not found (404) | "Profile not found" + hint: check handle, search link. |
| Save failed (layout/identity) | Inline error near toolbar/modal; edits retained. Not a full-screen error — user's work is preserved. |
| Follow fails | Rollback optimistic state + toast. |
| Bluesky-hosted identity write fails (XRPC) | "Reconnect your Bluesky account to make changes" with re-auth action. Widget/layout saves are unaffected (app-DB). |
| Suspended/deleted user | Tombstone card: "This account is gone" with the handle. No widgets, no feed, no actions. |
| Private/locked profile (future) | Locked variant: avatar + name + handle + "This profile is limited" notice. No feed, no widgets, no interests, no stats. Follow button remains. |
| Wall/comment submission fails | Inline error in the CommentPopup, text retained, retry. Same treatment as save-failed — never drop user work. |

### Empty

| Case | Treatment |
|---|---|
| No posts (own) | "No posts yet. Click [+] to make your first post." |
| No posts (visitor) | "No posts yet." |
| No interests (own) | "No interests yet. Click ⚙ to add some." |
| No interests (visitor) | "No interests selected." |
| Empty widget_layout (new user) | Render DEFAULT_LAYOUT. No "empty grid" state for visitors. |
| Owner deleted all widgets | Dashed "Add a widget" drop hint + toolbar palette. Visitors see the empty area as-is. |
| Followers/Following page empty | "No followers yet" / "Not following anyone yet" in the full-size widget. |
| No avatar/banner/bio | Initials fallback / `{colors.surface-overlay}` block / omit (never "No bio"). |
| Visitor counter, no comments | Count + 📝 button render normally; recent-comments area omitted. |
| Feed filter returns nothing | "Nothing from {source} yet." + clear-filter action. |
| Custom page shells (Blog/Gallery/Custom Link) | Inherit the parent screen's loading/error/empty patterns: skeleton on load, error panel with retry, empty state per page type (Blog: "No posts yet."; Gallery: "No media yet."; Custom Link: renders the redirect target). |

### Offline

| Case | Treatment |
|---|---|
| Feed/counter load | Show cached or gracefully degrade. No banner unless writes are attempted. |
| Save attempted offline | Toast: "You're offline. Changes saved locally." Local state retained; sync on reconnect. |

### Edit mode

| State | Treatment |
|---|---|
| Clean (no changes) | Toolbar: Edit/Preview/Add/Reset/Save/Cancel. Save and Reset disabled. |
| Dirty (unsaved changes) | Save and Cancel enabled. Cancel triggers unsaved-changes confirmation if changes exist. Route leave also guarded. |
| Saving | Toolbar shows spinner. Grid non-interactive until save resolves. |
| Save success | Exit edit mode. Fire `bytescape:profileUpdated`. |
| Save failure | Stay in edit mode. Inline error. Edits retained. |

## Interaction Primitives

### Click (follow button)
Optimistic flip to "Following" with count +1. `POST /profile/{handle}/follow`. Success: state persists. Failure: rollback + toast.

### Click (nav item)
Switch page. Profile → widget grid. Followers → full-size `friends` widget. Following → full-size `following` widget. Custom pages → page shell.

### Click ([+] dropdown)
Own profile only. Dropdown: "✏️ Post" → opens ComposerModal (portaled to body). "📦 Import" → opens ImportStep (portaled to body). **The profile is the primary import surface** (decision 2026-08-09): the [+] dropdown and the onboarding tour are the canonical import entry points — the same shared ImportStep component in both. Import is not hidden in a settings screen.

### Click (interest gear ⚙)
Opens InterestPicker modal. Static category grid + manual entry. Max 20 interests. Save syncs to server. Revert on error.

### Click (visitor counter 📝)
Login required. Anonymous: routes to login, returns to the comment popup after. Authenticated: opens CommentPopup.

### Click (wall "Submit Entry")
Login required. Opens CommentPopup. Comment appears in wall's recent entries. Owner notified.

### Click (wall/visitor-counter ✕)
Owner-only. Removes the entry immediately (optimistic). Deletion never affects the visitor counter.

### Drag (widget in edit mode)
Widget raises on pick-up ("picked up" visual). Grid shows anchor points. Landing position cued. Smooth placement. This is the only real motion in the system — everything else is instant.

### Click (save)
`PUT /api/profile/me` with `widget_layout` + `widget_themes`. Exit edit mode on success.

### Click (theme apply)
Theme CSS custom properties mount on the grid root (or app root if `theme_app_wide`). Instant swap — no transition, no animation.

### Click (filter chip)
Removes the chip from the active filter set. Feed refetches with remaining filters. "Clear all" resets to "All" mode.

### Scroll (feed)
Cursor-based pagination. Next page loads when user reaches 5 posts from bottom.

### Keyboard (modals)
Tab cycles between focusable elements. Escape closes the modal and returns focus to the trigger element. Focus trap prevents escape into background.

### Keyboard (global)
Escape closes the topmost modal or dropdown. No other global keyboard shortcuts at v2.0.

## Accessibility Floor

### v2.0 (launch scope)

The accessibility floor is a **platform chrome guarantee** — it applies to the platform UI, not to user-authored themes (which get best-effort).

| Item | Scope |
|---|---|
| aria-labels on icon-only buttons | ⚙, ✕, 📝, [+], search, filter controls |
| Focus trap + focus return in modals | Composer, identity editor, theme editor, comment popup |
| Escape closes modals and dropdowns | All overlays |
| Form labels on all inputs | Every `<input>`, `<textarea>`, `<select>` |
| aria-live for optimistic updates | Follow flip, count changes, import progress |
| Counter text alternative | Odometer digits are decorative; the count has a readable text alternative |
| Color-not-only-signal | Badges, filter chips, status indicators carry icon, text, or shape alongside color |
| `prefers-reduced-motion` | Skip all non-essential motion — drag is the only motion anyway; theme swaps, modals, counters are instant |

### Post-launch (backlog)

| Item | Notes |
|---|---|
| Full keyboard path for the grid | Arrow-key move, keyboard resize or steppers. Retrofit risk: adding keyboard support after the drag-drop grid ships requires reworking the grid's input handling. |
| WCAG AA contrast audit for chrome | All chrome tokens must meet 4.5:1 text, 3:1 UI components. |
| ≥44px touch targets | Mobile tap targets. |
| 200% zoom without breakage | Layout must remain functional at 200% browser zoom. |
| Color-blind mode | Platform-level setting remapping chrome palette to color-blind-safe variant (protanopia/deuteranopia/tritanopia). User themes get best-effort "render in safe palette." |

### Counter semantics

The visitor counter is a page-load count, not analytics: no dedup, no cookies, no third-party services, no per-visitor state. First-party counting is not tracking. Re-adding the widget restores the true count.

## Key Flows

### Flow 1 — Jane discovers Bytescape (mobile-first, FB/IG refugee)

Jane deleted the Bluesky app and hears about Bytescape from a friend. She installs it on her phone, links her Bluesky account, and lands on her own profile with a first-run tour.

1. Jane opens Bytescape on her phone. The app shows her empty profile with the onboarding tour.
2. Tour step 1 highlights the Interests widget. She taps ⚙ and picks a few interests from the static categories. She saves.
3. Tour step 2 highlights the [+] button on the feed widget. She taps it and sees "Post" and "Import."
4. She taps "Import." The import step opens. She selects her Facebook GDPR export ZIP. The upload begins — chunked and resumable, progress visible.
5. Import completes. Her Facebook posts and photos stream into the profile feed. She scrolls through years of her history — photos from 2012, college status updates, event RSVPs.
6. **Climax:** Jane sees her own Facebook posts on her own customizable profile — her history, her space, on the open web. **Product vision:** liberation made tangible. She taps around the Terminal theme, sees the green-on-dark aesthetic wrapping her content, and understands: this is her home on the open web.

Failure: upload fails mid-stream → progress persists (import_sessions continuity), she can leave and resume later. No "go to desktop" messaging — mobile import is a hard requirement.

### Flow 2 — Francine follows a friend's link (post-gate archetype)

Francine follows a link a friend shared — a customized Bytescape profile. She has no intention of leaving Facebook. Her journey assumes native email/password signup is available, which is invite-gated at launch (AD-13) and opens to the public once PDS hosting stability is confirmed. Her conversion-surface signals carry forward regardless of the gate.

1. Francine opens the link in her browser. She lands on her friend's customized Bytescape profile — widgets, theme, posts, wall, visitor counter.
2. She sees her friend's imported Facebook posts on the profile feed. The social proof is the profile itself — customization visibility as hook.
3. She signs up (email + password). Tutorial walks her through the basics.
4. She customizes her own profile — picks a theme, arranges a few widgets.
5. She imports her Facebook archive. The system matches her imported contacts against existing users. Instantly recommended: Facebook friends already on Bytescape.
6. **Climax:** Her social graph reconstructed in a way she did not know was possible. Her feed populates with content from people she knows, sources she follows, interests she selected.

Failure: signup fails (email taken, invite gate) → inline error, edits retained, retry. Import fails mid-stream → import_sessions continuity, resume later.

### Flow 3 — Jim returns (returning owner, low-effort)

Jim joined via a Facebook post. He set up and customized his profile once, then left it. He visits rarely — pulled back by notifications.

1. Jim gets a notification: someone commented on his profile wall. He taps the bell.
2. The notification routes him to his profile. He sees the new comment in the wall widget: "@jon — back from 1999."
3. He reads the comment. He sees the visitor counter — the number has grown since his last visit.
4. He taps the theme selector in the identity modal and swaps from Terminal to GeoCities 1999. The theme applies instantly across the app.
5. **Climax:** The comment notification was the reason to return. Jim's profile is a destination he is pulled back to, not a daily surface. He makes a small tweak — theme swap — and feels the profile is still his. Low-effort maintenance, just enough to make it feel alive. He leaves again; the page-load counter keeps counting on his next visit.

Failure: the notification's target profile 404s (deleted/suspended) → tombstone card, notification marked read. Theme save fails → inline error, previous theme retained.

### Flow 4 — John curates (creator/curator, power user)

John joined via a Bluesky post showing off his Bytescape profile customization. "More like a geocities website for the social media era than a simple static profile." He is the evangelist — his profile is the conversion machine.

1. John opens his profile in edit mode. He has 14 widgets arranged on the grid: header, nav, feed, wall, visitor counter, photo gallery, music player, custom links, interests, status, friends, following, about, and a custom CSS widget.
2. He drags a new Blog page into the nav. The page shell renders — a post list with a composer entry point.
3. He opens the WidgetThemeEditor on his header widget. He types a custom CSS snippet in the editor's custom CSS surface — the allowed subset that never applies to edit-mode chrome.
4. He previews. The theme applies instantly. He saves.
5. He checks his profile as a visitor would (Preview mode). The density is high — every widget has content, every surface is customized.
6. **Climax:** John's profile is a fully realized personal website on the open web. Custom CSS, custom pages, 14 widgets, a wall with 50+ entries, visitor counter climbing past 10,000. He shares the link on Bluesky. "Future of the bluesky ecosystem." His profile is the ad. Other people see it and want their own.

Failure: custom CSS rejected by the sanitizer → inline error naming the offending rule, edits retained. Save fails → stay in edit mode, inline error, layout retained.

## Responsive & Platform

Breakpoints and per-breakpoint behavior are specified in Information Architecture (Desktop/Tablet/Mobile subsections) and DESIGN.md Layout & Spacing. Platform: responsive web app; no native mobile at launch, PWA add-to-home-screen is the interim path. Modals render full-screen sheets below 900px. Toolbar collapses to icon buttons below 550px.

## Footnotes

### Two-layer model as density floor

The two-layer model resolves John's content-density question (Flow 4): the legibility floor governs chrome only; user content has no density ceiling.

### Phase model

The PRD's v2 launches with full scope: archive import, social graph, customizable profiles, wall, custom pages, CSS editor, RSS, events, games, chat. Only true external gates remain deferred (privacy circles, did:plc, opening PDS hosting, Twitter/X import). The Phase 1/2 split from earlier analysis is collapsed — everything unblockable ships at launch.

### Private profiles

Planned but not launch scope. AT Protocol does not support private profiles yet. The profile is designed so a private mode slots in: the API carries a future `visibility` field, the locked state is spec'd (avatar + name + handle + "This profile is limited"), and the wall's app-DB visibility model is compatible with private profiles.

### Theme application scope

Visitors always see the profile owner's theme; their own theme never overrides someone else's profile.
