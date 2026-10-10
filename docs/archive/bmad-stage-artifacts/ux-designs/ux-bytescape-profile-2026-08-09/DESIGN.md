---
name: Bytescape
description: >-
  Customizable home on the open web — terminal-inspired retro aesthetic with
  modern usability, full user expression through theme and widget systems.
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
colors:
  # Platform chrome — dark theme base
  surface-base: '#1a1a2e'
  surface-raised: '#161b22'
  surface-overlay: '#21262d'
  ink-primary: '#c9d1d9'
  ink-secondary: '#8b949e'
  ink-disabled: '#484f58'
  border-default: '#30363d'
  border-subtle: '#21262d'
  # Terminal accent — the default theme's signature
  accent-terminal: '#00ff41'
  accent-terminal-muted: '#00cc34'
  accent-terminal-bg: 'rgba(0, 255, 65, 0.1)'
  # Theme colors — GeoCities 1999
  theme-1999-primary: '#ff00ff'
  theme-1999-secondary: '#ffff00'
  theme-1999-bg: '#000080'
  # Theme colors — Windows XP Aero
  theme-xp-primary: '#0078d4'
  theme-xp-secondary: '#00b7ff'
  theme-xp-bg: '#f0f0f0'
  # Theme colors — Modern/Clean
  theme-modern-primary: '#4c9ed9'
  theme-modern-bg: '#ffffff'
  theme-modern-ink: '#1f2937'
  # Source badge colors — inherited from feed DESIGN.md
  badge-bluesky: '#0085ff'
  badge-rss: '#ff8800'
  badge-bytescape: '#3fb950'
  # Action and state colors
  success: '#3fb950'
  danger: '#da3633'
  danger-hover: '#f85149'
  info: '#4c9ed9'
  filter-chip-active-bg: 'rgba(76, 158, 217, 0.2)'
  filter-chip-active-border: '#4c9ed9'
  filter-chip-inactive-border: '#484f58'
  delete-btn-bg: '#da3633'
  delete-btn-text: '#ffffff'
typography:
  display-retro:
    fontFamily: VT323
    fontSize: 32px
    fontWeight: '400'
    lineHeight: '1.2'
  display-retro-lg:
    fontFamily: VT323
    fontSize: 48px
    fontWeight: '400'
    lineHeight: '1.1'
  body-mono:
    fontFamily: Share Tech Mono
    fontSize: 14px
    fontWeight: '400'
    lineHeight: '1.6'
  body-mono-sm:
    fontFamily: Share Tech Mono
    fontSize: 12px
    fontWeight: '400'
    lineHeight: '1.5'
  label-mono:
    fontFamily: Share Tech Mono
    fontSize: 11px
    fontWeight: '400'
    lineHeight: '1.4'
    letterSpacing: 0.05em
  accent-pixel:
    fontFamily: Press Start 2P
    fontSize: 10px
    fontWeight: '400'
    lineHeight: '1.6'
  input-body:
    fontFamily: Share Tech Mono
    fontSize: 13px
    fontWeight: '400'
    lineHeight: '1.5'
  counter-digit:
    fontFamily: VT323
    fontSize: 28px
    fontWeight: '400'
    lineHeight: '1'
    letterSpacing: 0.15em
rounded:
  sm: 4px
  md: 6px
  lg: 8px
  xl: 12px
  full: 9999px
  DEFAULT: 4px
spacing:
  '1': 4px
  '2': 8px
  '3': 12px
  '4': 16px
  '5': 24px
  '6': 32px
  '7': 48px
  gutter: 16px
  widget-gap: 16px
  mobile-margin: 16px
  mobile-stack-gap: 12px
components:
  profile-grid:
    background: transparent
    gap: '{spacing.widget-gap}'
    margin: '{spacing.gutter}'
    breakpoint-lg: 1200px
    breakpoint-md: 900px
    columns: 20
    rowHeight: 10
  profile-header-bar:
    background: '{colors.surface-raised}'
    border: '1px solid {colors.border-default}'
    radius: '{rounded.lg}'
    bannerHeight: 120px
    avatarSize: 80px
    avatarRing: '3px solid {colors.accent-terminal}'
    fontFamily: '{typography.body-mono.fontFamily}'
    textColor: '{colors.ink-primary}'
    headerFont: '{typography.display-retro.fontFamily}'
  profile-nav:
    background: '{colors.surface-raised}'
    border: '1px solid {colors.border-default}'
    radius: '{rounded.md}'
    itemFont: '{typography.body-mono.fontFamily}'
    itemSize: '{typography.body-mono.fontSize}'
    itemActiveColor: '{colors.info}'
    itemHoverBg: '{colors.surface-overlay}'
  profile-feed:
    background: '{colors.surface-raised}'
    border: '1px solid {colors.border-default}'
    radius: '{rounded.lg}'
    fontFamily: '{typography.body-mono.fontFamily}'
    postCardGap: '{spacing.3}'
  visitor-counter:
    background: '{colors.surface-raised}'
    border: '1px solid {colors.border-default}'
    radius: '{rounded.md}'
    digitFont: '{typography.counter-digit.fontFamily}'
    digitSize: '{typography.counter-digit.fontSize}'
    digitColor: '{colors.accent-terminal}'
    digitBg: '{colors.surface-base}'
    labelFont: '{typography.label-mono.fontFamily}'
    labelColor: '{colors.ink-secondary}'
  wall:
    background: '{colors.surface-raised}'
    border: '1px solid {colors.border-default}'
    radius: '{rounded.lg}'
    entryBg: '{colors.surface-base}'
    entryAltBg: '{colors.surface-overlay}'
    fontFamily: '{typography.body-mono.fontFamily}'
    headerFont: '{typography.display-retro.fontFamily}'
  interest-widget:
    background: '{colors.surface-raised}'
    border: '1px solid {colors.border-default}'
    radius: '{rounded.md}'
    chipBg: '{colors.accent-terminal-bg}'
    chipColor: '{colors.accent-terminal}'
    chipFont: '{typography.label-mono.fontFamily}'
    chipRadius: '{rounded.full}'
  follow-button:
    background: '{colors.accent-terminal}'
    color: '{colors.surface-base}'
    fontFamily: '{typography.body-mono.fontFamily}'
    fontSize: '{typography.body-mono.fontSize}'
    radius: '{rounded.md}'
    padding: '6px 16px'
    followingBg: '{colors.surface-overlay}'
    followingColor: '{colors.ink-primary}'
  source-badge:
    fontFamily: '{typography.label-mono.fontFamily}'
    fontSize: '{typography.label-mono.fontSize}'
    radius: '{rounded.full}'
    padding: '2px 8px'
  filter-chip:
    fontFamily: '{typography.label-mono.fontFamily}'
    fontSize: '{typography.label-mono.fontSize}'
    radius: '{rounded.full}'
    activeBg: '{colors.filter-chip-active-bg}'
    activeBorder: '{colors.filter-chip-active-border}'
    inactiveBorder: '{colors.filter-chip-inactive-border}'
  modal-dialog:
    background: '{colors.surface-raised}'
    border: '1px solid {colors.border-default}'
    radius: '{rounded.lg}'
    shadow: '0 8px 32px rgba(0, 0, 0, 0.5)'
    fullScreenBreakpoint: 900px
  comment-popup:
    background: '{colors.surface-raised}'
    border: '1px solid {colors.border-default}'
    radius: '{rounded.lg}'
    shadow: '{components.modal-dialog.shadow}'
    fontFamily: '{typography.input-body.fontFamily}'
  identity-edit-modal:
    background: '{components.modal-dialog.background}'
    border: '{components.modal-dialog.border}'
    radius: '{components.modal-dialog.radius}'
    shadow: '{components.modal-dialog.shadow}'
  widget-theme-editor:
    background: '{components.modal-dialog.background}'
    border: '{components.modal-dialog.border}'
    radius: '{components.modal-dialog.radius}'
    shadow: '{components.modal-dialog.shadow}'
  onboarding-tour:
    highlightColor: '{colors.accent-terminal}'
    highlightGlow: '0 0 0 3px rgba(0, 255, 65, 0.3)'
    dialogBg: '{colors.surface-raised}'
    dialogBorder: '1px solid {colors.border-default}'
    dialogRadius: '{rounded.lg}'
  delete-confirmation:
    background: '{components.modal-dialog.background}'
    border: '{components.modal-dialog.border}'
    radius: '{components.modal-dialog.radius}'
    shadow: '{components.modal-dialog.shadow}'
    maxWidth: 320px
    deleteBtnBg: '{colors.delete-btn-bg}'
    deleteBtnColor: '{colors.delete-btn-text}'
    deleteBtnFont: '{typography.body-mono.fontFamily}'
    deleteBtnRadius: '{rounded.md}'
    deleteBtnWeight: bold
    deleteBtnTransform: uppercase
---

## Brand & Style

Bytescape is a customizable home on the open web — a social platform where identity is the product and the user is the designer. The visual language is terminal-inspired retro computing with modern usability: a dark canvas, monospace type, bright accents, and bordered-box aesthetics. But this is not a costume — it is one expression of a platform built around user choice.

The two-layer model governs every surface:

- **Platform chrome** (navigation, toolbars, modals, status) is warm but restrained — friendly and approachable, never effusive — and consistent: the user never has to figure out where they are or how to act. Chrome stays legible even on the densest custom profiles.
- **User content** (widgets, posts, wall entries) is full-flexibility variable — users choose themes, colors, fonts, and layout. The default Terminal theme demonstrates this flexibility; it is the demo, not the identity.

Retro is a flavor, not the brand. The theme catalog includes Terminal (green-on-dark monospace), GeoCities 1999 (magenta neons on blue), Windows XP Aero (clean blue gradients), and a modern/clean option. A generic Bluesky-like theme exists because the platform must prove it is more than nostalgia. The default theme's job is to make customization potential legible at first glance.

**Chrome contrast guarantee:** platform chrome text meets WCAG AA — ≥4.5:1 for body text, ≥3:1 for UI components and large text, against their background surface. User-authored themes get best-effort contrast only (see EXPERIENCE.md Accessibility Floor).

## Colors

### Platform chrome

The dark canvas is the constant across all themes.

- **Surface Base (`#1a1a2e`)** — the app background. Deep navy that reads as terminal-dark without the harshness of pure black.
- **Surface Raised (`#161b22`)** — widget backgrounds, card surfaces, elevated containers. Slightly lighter than base to create tonal separation without shadow.
- **Surface Overlay (`#21262d`)** — hover states, accordion panels, dropdown menus. The "active surface" tier.
- **Ink Primary (`#c9d1d9`)** — body text across chrome. High-contrast readable against the dark base.
- **Ink Secondary (`#8b949e`)** — meta text, timestamps, placeholder copy, muted labels.
- **Ink Disabled (`#484f58`)** — disabled controls, inactive states.
- **Border Default (`#30363d`)** — widget borders, dividers, input outlines. Visible but not loud.
- **Border Subtle (`#21262d`)** — hairline separations within surfaces.

### Terminal accent

The default theme's signature. Green phosphor on dark — the platform's original aesthetic.

- **Accent Terminal (`#00ff41`)** — primary interactive color in the Terminal theme: link text, active nav, focus rings, interest chips, visitor counter digits.
- **Accent Terminal Muted (`#00cc34`)** — hover and pressed states for terminal accent elements.
- **Accent Terminal BG (`rgba(0, 255, 65, 0.1)`)** — tinted backgrounds: interest chip fills, selection highlights.

### Theme-specific colors

Each theme defines its own palette applied via CSS custom properties. Declared values live in the frontmatter tokens (`theme-1999-*`, `theme-xp-*`, `theme-modern-*`); other themes may be added.

- **GeoCities 1999:** magenta/yellow on navy — the loudest theme, maximalist by design.
- **Windows XP Aero:** blue/cyan on light — clean, glossy, early-2000s desktop.
- **Modern/Clean:** neutral blue on white with dark ink — the "generic Bluesky-like" option that proves the platform is more than nostalgia.

### Source badges

Each connected platform gets a distinct, recognizable color. Inherited from the feed design language; consistent on the profile. Values in the frontmatter `badge-*` tokens. Mastodon and Lemmy are NOT badged — the PRD's Non-Goals exclude Mastodon integration, and Lemmy was never a product target.

- **Bluesky** — sky blue.
- **RSS** — orange.
- **Bytescape local** — green.

### Action and state

- **Success (`#3fb950`)** — confirmation states, successful operations.
- **Danger (`#da3633`)** — destructive actions (delete button, remove). Hover: `#f85149`.
- **Info (`#4c9ed9`)** — informational highlights, active filter chips, follow button states.
- **Filter chip active:** `rgba(76, 158, 217, 0.2)` background, `#4c9ed9` border.
- **Filter chip inactive:** transparent background, `#484f58` border.

## Typography

### Inherited font stack

The type system carries forward from the existing Bytescape design language:

- **VT323** — display / retro headlines. Used for widget headers ("📖 Sign My Guestbook!"), the visitor counter label, modal titles in the Terminal theme, and empty-state headlines. A pixel-era font that evokes nostalgia without mandating it — each theme can swap display fonts.
- **Share Tech Mono** — body / UI text. The workhorse: post content, widget body text, nav items, form labels, filter chips, badge text. Monospace at 14px default, scaling down to 12px for meta and 11px for labels.
- **Press Start 2P** — accent / decorative. Used sparingly: pixel-art decorative moments, the Bytescape logo treatment, a few accent labels. Never for body text.
- **Comic Sans** — available in the per-widget font picker. It is not a joke; it is a legitimate expression of 1990s web culture. Users who pick it mean it.

### Type roles

Font, size, and weight values live in the frontmatter `typography` tokens; this table states usage only.

| Role | Use |
|---|---|
| Display Retro | Widget headers, modal titles, empty-state headlines |
| Body Mono | Post text, widget body, nav items |
| Body Mono SM | Meta text, timestamps, source labels |
| Label Mono | Filter chips, badges, category headers |
| Counter Digit | Visitor counter odometer digits |
| Accent Pixel | Decorative accents only |
| Input Body | Form inputs, comment text, search |

### Typography rules

- Uppercase for category headers and section labels (inherited from feed spec).
- The `>` prompt prefix on buttons and labels is a brand convention from the Terminal theme, not a universal rule — other themes may or may not use it.
- Dynamic type / browser zoom must not break layout. The counter digits are decorative; the count has a text alternative.

## Layout & Spacing

### Spacing scale

4 / 8 / 12 / 16 / 24 / 32 / 48 px. The smallest values sit between tightly related elements (chip padding, icon gaps); the largest between major surface sections. The widget gap is fixed at 16px — widgets on the grid always have this clearance.

### Grid system

The profile uses a 20-column grid with `rowHeight=10`, `margin=[16,16]`, `compactType=null`, `preventCollision=true`. Widgets stay where placed — no auto-compaction. This is the MySpace promise realized as a layout engine.

Default composition (desktop, no customization):

- Navigation widget: 5 columns (25%)
- Header + Feed widgets: 10 columns (50%)
- Interests widget: 5 columns (25%)

### Breakpoints

| Breakpoint | Layout | Behavior |
|---|---|---|
| Desktop >1200px | 3 columns: 25/50/25 | Full grid, 20 columns, free placement |
| Tablet 900–1200px | 2 columns: ~60/40 | Nav collapses to horizontal pill bar; grid reflows |
| Mobile ≤900px | 1 column stack | Hamburger nav; widgets stack in mobile order (independent of grid position) |

Mobile order is a separate arrangement from the desktop grid — moving a widget up/down on mobile never affects its grid position. This is an intentional architectural decision: the mobile stack is an independent information surface.

### Mobile margins

16px side margins on mobile. Widgets stack with 12px gaps. Modals render full-screen sheets below 900px. The toolbar collapses to icon buttons below 550px.

## Elevation & Depth

Bytescape uses tonal layering, not shadow, for most hierarchy:

- **Flat chrome:** the left panel, nav widget, and toolbar sit at the same tonal level as the canvas. No shadow.
- **Raised surfaces:** widget backgrounds use `surface-raised` — a lighter tone against the base, not an elevated shadow.
- **Shadow for modals only:** confirmation popups, the comment composer, identity editor, and theme editor use `box-shadow: 0 8px 32px rgba(0,0,0,0.5)` — heavy and dark, appropriate for the terminal aesthetic where overlays block the phosphor glow.
- **Drawer shadow (mobile):** `box-shadow: 4px 0 16px rgba(0,0,0,0.3)` on the hamburger nav drawer.
- **Filter chips:** flat, border-only. No shadow.
- **Visitor counter odometer:** inset shadow on the digit housing to simulate the recessed display of a physical counter. `inset 0 2px 4px rgba(0,0,0,0.5)`.

## Shapes

The shape language is tight and angular — terminal screens don't have rounded corners, and the default aesthetic reflects that.

- **`rounded/sm` (4px):** inputs, search bars, source items, small interactive elements.
- **`rounded/md` (6px):** nav items, delete buttons, confirmation popups.
- **`rounded/lg` (8px):** widgets, modals, feed post cards.
- **`rounded/full` (9999px):** filter chips, source badges, interest tags — pill shapes for removable/label elements.
- **`rounded/xl` (12px):** reserved; no component currently uses it.
- No fully rounded surfaces at the widget level. No perfect circles for containers. The aesthetic is bordered boxes with tight corners, not iOS-style pills.

User-authored per-widget themes may override corner radius via the WidgetThemeEditor (0–24px slider). Custom CSS can push further. The platform chrome stays within the scale.

## Components

### ProfileGrid

The 20-column drag-and-drop layout engine. Edit mode enables dragging and resizing; view mode is static. Widget collision prevention keeps elements from overlapping. The grid is the visual contract for FR-9 — widgets stay where placed.

- Columns: 20, row height: 10px, margin: 16px.
- Edit mode: drag handles appear on hover; resize handles at corners.
- Theme resolution per widget via CSS variables: `--widget-bg`, `--widget-border`, `--widget-radius`, `--widget-text`, `--widget-font`, `--widget-padding`, `--widget-shadow`.
- Theme CSS mounts on the grid root (Terminal: dark base, green accents; 1999: navy/magenta; XP: light blue).
- When `users.theme_app_wide` is true, theme CSS custom properties mount on the app root, not just the grid — chrome inherits the theme.

### ProfileHeaderBar

Banner image (120px height desktop, 88px mobile), overlapping avatar (80px, 3px accent ring), display name, handle, bio, detail chips, stats row, and primary action (Edit own / Follow visitor).

- Banner: full-width within the widget, `{colors.surface-overlay}` fallback color.
- Avatar: initials fallback in accent color when no image.
- Detail chips: 📍 location, 🎂 birthday/age, 💼 occupation, ❤️ relationship, 🏷️ pronouns, 🔗 website — driven by visible `custom_profile_fields`.
- Stats row: top border separator, counts for posts/followers/following.
- Edit mode swaps to inline inputs (name, bio) and click-to-upload avatar/header.

### ProfileNav

Old-school site nav. Placed left by default, movable/deletable like any widget. Items: Profile (default), Followers, Following (not removable). Custom pages: Blog, Gallery, Custom Link (removable, add via inline form).

- Horizontal pill bar on tablet; hamburger dropdown on mobile.
- Active item: info-colored text, subtle bg tint.
- Clicking an item switches the page: Profile grid → full-size Followers widget → full-size Following widget → custom page shell.

### ProfileFeed

Unified timeline mixing `app.bsky.feed.post` and `com.bytescape.archive.post` (FR-11). Chronological by default. Source and type filter bar with clearable chips. `[+]` dropdown (own profile only) for Post and Import actions.

- Post cards show source badges (Bluesky/RSS/Bytescape) using the badge palette tokens (`{colors.badge-bluesky}`, `{colors.badge-rss}`, `{colors.badge-bytescape}`). Imported posts (Facebook/Instagram/Threads) get the `📦 imported · {platform}` tag instead — they are archive content, not connected platforms.
- Imported posts get a `📦 imported · {platform}` tag; live posts unmarked.
- Filter bar: source dropdown + type dropdown + "All" default.

### VisitorCounter

Old-school hit counter. Retro odometer styling — fixed-width VT323 digits with leading zeros, inset shadow housing. Every profile page load increments the count server-side; owner included; no dedup, no manual trigger, no tracking.

- Digits: `{colors.accent-terminal}` on `{colors.surface-base}` background, inset shadow.
- Label: "👁 You are visitor №" in `{typography.label-mono}`.
- Below digits: "📝 Leave a comment" button (login required; routes to comment popup).
- Recent comments list: `@handle — "message"` format, owner sees ✕ per entry.
- Count persists whether or not the widget is placed — it is server-side state.

### Wall

Guestbook skin. "📖 Sign My Guestbook!" header in retro display font, zebra-striped entries (alternating `surface-base` / `surface-overlay`), "Submit Entry" affordance. Launch scope.

- Posting opens the CommentPopup component (same shell as the post composer) — text + media only, login required.
- Owner sees ✕ per entry to delete. Deletion never affects the visitor counter.
- Promote-to-feed action on each entry.
- Default placement: center column below the feed.

### InterestWidget

Tag list of selected interests. Chips: accent-tinted background (`{colors.accent-terminal-bg}`), accent text (`{colors.accent-terminal}`), mono 11px label, pill radius. Gear ⚙ top-right (own profile only) opens the picker modal.

- Chips: `{components.interest-widget.chipBg}` background, `{components.interest-widget.chipColor}` text, `{components.interest-widget.chipFont}` font, `{components.interest-widget.chipRadius}` radius.
- Max 20 interests; scroll past 8.
- Empty state (own): "No interests yet. Click ⚙ to add some." (visitor): "No interests selected."
- Picker: static category grid + manual entry input. No suggestion engine.

### CommentPopup

Same shell as the post composer (`ComposerModal`). Simplified to text and media only — no mood/status prefix, no tagging, no location check-in, no visibility select, no cross-post toggles, no char-counter emphasis. The backend difference (comment record vs. post record) is invisible to the user.

- Modal: dark surface, 8px radius, full-screen sheet on mobile.
- Text area + media upload + submit.
- Login required. Anonymous visitors see the button; clicking routes to login.

### IdentityEditModal

Non-destructive editing of profile identity fields. Fields: display name, bio, avatar upload, header upload, location, website, pronouns, relationship, birthday, occupation, interests (opens the interest picker).

- Theme selector with swatches for Terminal, GeoCities 1999, Windows XP Aero, and Modern/Clean.
- **"Apply theme across the app"** checkbox (default checked) — when checked, the selected theme drives the whole app's chrome; when unchecked, the theme stays profile-only.
- Save writes to the profile update API; Bluesky-hosted users' identity fields forward to bsky.social via XRPC.

### WidgetThemeEditor

Per-widget customization modal. Background color (picker + raw input), border color, border-radius slider (0–24px), text color, font family (System / Monospace / Retro / Comic Sans / Segoe UI), padding slider (0–40px), shadow.

- Live preview of the target widget while editing.
- Optional "apply to all widgets" action.
- Preset swatches per active profile theme.

### FollowButton

Primary action for visitors. Accent background, dark text, mono font, 6px radius. States: Follow (accent), Following (muted overlay), hover reveals "Unfollow".

- Follow: `{components.follow-button.background}` background, `{components.follow-button.color}` text.
- Following: `{components.follow-button.followingBg}` background, `{components.follow-button.followingColor}` text.
- Hidden for own profile and in edit mode.

### SourceBadge

Small pill-shaped label showing the content source. Background or border from the badge palette — `{colors.badge-bluesky}`, `{colors.badge-rss}`, `{colors.badge-bytescape}` — with white or dark text depending on contrast. Font: `{typography.label-mono}`, 11px, `{rounded/full}` radius.

### FilterChip

Removable pill above the feed. Active: `{colors.filter-chip-active-bg}` background, `{colors.filter-chip-active-border}` border. Inactive: transparent, `{colors.filter-chip-inactive-border}` border. "Clear all" link when multiple chips active.

### DeleteConfirmation

Centered modal, 320px max width. Title, source/entry name, warning text. Button row: Cancel (default focus, secondary style) + DELETE (large, `{colors.delete-btn-bg}` background, white text, bold). Escape = Cancel. Not dismissable by clicking outside.

**Triggering rule:** the confirmation modal appears for destructive actions on content-bearing widgets (gallery, links, wall entries) and for widget deletion. Comment deletion on the visitor counter and wall is immediate (optimistic) with no confirmation — the ✕ is the affordance. See EXPERIENCE.md Component Patterns.

### OnboardingTour

Contextual coach-mark overlay. Anchors on real UI elements via `data-tour` attributes. Steps: interests → post → import → customize. Static highlight — no motion (only drag uses animation; all other transitions are instant). Drives the UI through the existing custom DOM event bus.

## Do's and Don'ts

*Convenience summary of constraints specified in the sections above; the body sections are authoritative.*

| Do | Don't |
|---|---|
| Use the two-layer model: consistent chrome, flexible content | Let user themes bleed into platform chrome (modals, toolbars, navigation) |
| Keep the default Terminal theme as the demo of customization potential | Treat any single theme as "the Bytescape look" |
| Apply themes app-wide by default (`users.theme_app_wide = true`) | Force users into profile-only themes without a clear opt-out |
| Show source badges on every post card | Mix imported and live posts without visual distinction |
| Use retro as flavor, not identity — the platform must work without nostalgia | Ship a product that only makes sense with a Terminal aesthetic |
| Animate only for drag feedback (raise/lower, anchor points) | Add decorative transitions, fade-ins, hero animations, or motion for motion's sake |
| Respect `prefers-reduced-motion` — skip all non-essential motion | Animate modals, counters, or theme swaps |
| Provide a text alternative for the visitor counter digits | Hide the count behind decorative rendering with no accessible fallback |
| Use color alongside another signal (icon, text, shape) for badges and status | Use color as the sole indicator for any platform state |
| Trap focus in modals and return it on close | Let focus escape into the background when a modal is open |
| Keep the guestbook zebra-stripe pattern on the wall | Redesign the wall to be a modern feed — it is a guestbook |
| Make the default layout composition legible at first glance | Ship a default that looks generic and hides the customization engine |
| Count every page load for the visitor counter — owner included | Deduplicate, track sessions, or gate counting behind registration |
| Store nav items in the app DB (`users.widget_layout`), not localStorage | Rely on device-local storage for anything the user expects to persist |
