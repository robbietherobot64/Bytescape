# App.css CSS Module Migration Plan

## Problem Statement

`App.css` is **5,346 lines** in a single file containing:
- CSS reset and base styles
- Custom scrollbar definitions
- Win98 box primitives
- Full app shell layout (top bar, tab bar, sidebar, context panel)
- Screen headers, feed entry cards, media grids, engagement bars
- Thread replies, reaction pickers, quote repost modals
- Fullscreen gallery, general cards, buttons, form elements
- Vault screen (Win98 Explorer style), login screen, import screen
- Settings screen, empty states, modal overlay, source badges
- Animated decorations (marquee, sparkle, cursor blink, hit counter)
- Mobile responsive overrides (769px, 1024px breakpoints)
- Identity setup modal, recovery modals, lens toggles, gallery lens, masonry grid

Every agent commit that touches UI risks a merge conflict on this file. It is the single largest coordination bottleneck in the codebase.

## Current File Structure Analysis

Based on section comments in `App.css`, the file breaks down as follows:

| Section | Lines | Approx Size | Maps To |
|---------|-------|-------------|---------|
| Reset & Base | 1–74 | 74 | Global styles |
| Win98 Box Primitives | 75–159 | 85 | Shared utility classes |
| App Shell Layout | 160–242 | 83 | `App.tsx` layout |
| Custom Background Overlay | 204–222 | 19 | Theme system |
| Top Bar / Tab Bar | 243–519 | 277 | `App.tsx` top bar |
| Context Panel (left sidebar) | 704–827 | 124 | `ContextPanel.tsx` |
| Friends Panel (right sidebar) | 828–1109 | 282 | `FriendsScreen.tsx` |
| Legacy Sidebar | 1110–1114 | 5 | Deprecated |
| Screen Headers | 1115–1146 | 32 | Multiple screens |
| Feed Entry Card | 1147–1304 | 158 | `FeedEntryCard.tsx` |
| Link Preview | 1305–1397 | 93 | `FeedEntryCard.tsx` |
| Engagement Bar | 1398–1588 | 191 | `FeedEntryCard.tsx` |
| Reply Compose | 1495–1588 | 94 | `FeedEntryCard.tsx` |
| Thread Replies | 1589–1681 | 93 | `FeedEntryCard.tsx` |
| Owner Reply | 1682–1706 | 25 | `FeedEntryCard.tsx` |
| Reaction Picker | 1707–1755 | 49 | `FeedEntryCard.tsx` |
| Quote Repost Modal | 1756–1889 | 134 | `FeedEntryCard.tsx` |
| Cards (General) | 1912–1924 | 13 | Shared |
| Buttons | 1925–1996 | 72 | Shared |
| Form Elements | 1997–2023 | 27 | Shared |
| Vault Screen | 2024–2647 | 624 | `VaultScreen.tsx` |
| Chat Screen | 2648–2650 | 3 | Moved to `screens/ChatScreen.css` |
| Login Screen | 2651–2841 | 191 | `LoginScreen.tsx` |
| Import Screen | 2842–3000 | 159 | `ImportScreen.tsx` |
| Audit Screen | 3001–3002 | 2 | Moved to `screens/AuditScreen.css` |
| Settings Screen | 3003–3022 | 20 | `SettingsScreen.tsx` |
| Empty States | 3023–3034 | 12 | Shared |
| Modal Overlay | 3035–3045 | 11 | Shared |
| Source Badge | 3046–3059 | 14 | `FeedEntryCard.tsx` |
| Utility | 3060–3066 | 7 | Shared |
| Animated Decorations | 3067–3184 | 118 | Various |
| Mobile Bottom Nav | 3185–3190 | 6 | `App.tsx` responsive |
| Tablet Layout | 3191–3218 | 28 | Responsive |
| Mobile Responsive | 3219–3625 | 407 | Multiple screens |
| Desktop Overrides | 3629–3646 | 18 | Responsive |
| Identity Setup Modal | 3647–3728 | 82 | `IdentitySetupModal.tsx` |
| Recovery Setup Modal | 3729–3807 | 79 | `RecoveryModal.tsx` |
| Bundle Display | 3808–3852 | 45 | `RecoveryModal.tsx` |
| Login Recovery Flow | 3853–3932 | 80 | `LoginScreen.tsx` |
| Lens Toggle Buttons | 3947–3980 | 34 | `FeedScreen.tsx` |
| Gallery Lens | 3981–4024 | 44 | `FeedScreen.tsx` |
| Masonry Grid | 4025–4071 | 47 | `FeedScreen.tsx` |
| Remaining (truncated sections) | 4072–5346 | ~1275 | Various components |

## Existing CSS Files (Already Extracted)

Some components have already been extracted from `App.css`:

| File | Lines | Component |
|------|-------|-----------|
| `screens/ChatScreen.css` | — | Chat screen (App.css section 16 is a stub pointing here) |
| `screens/AuditScreen.css` | — | Audit screen (App.css section 21 is a stub pointing here) |
| `screens/FeedScreen.css` | — | Feed screen layout |
| `screens/ProfileScreen.css` | — | Profile screen |
| `screens/FriendsScreen.css` | — | Friends screen |
| `screens/GroupScreen.css` | — | Group screen |
| `screens/ForumScreen.css` | — | Forum screen |
| `components/ProfileBioSections.css` | — | Profile bio sections |
| `components/feed/FeedMedia.css` | — | Media grid / gallery |
| `components/CreateGroupModal.css` | — | Create group modal |
| `components/chat/ChatComposer.module.css` | — | Chat composer (CSS module) |
| `themes/geocities.css` | — | Cozy mode theme |
| `themes/win98.css` | — | Desktop mode theme |
| `themes/midnight.css` | — | Midnight mode theme |
| `themes/hacker.css` | — | Hacker mode theme |

## Proposed Structure

### Phase 1 (v28): Theme + Variable Extraction

**Already done:** Themes exist in `src/themes/` as separate files.

**Remaining Phase 1 work:**
1. Extract CSS custom properties (variables) into `src/styles/variables.css`:
   - All `--bg-*`, `--text-*`, `--border-*`, `--bevel-*`, `--font-*`, `--link-*` definitions
   - These are currently defined inline within each theme file
   - `variables.css` provides a single reference for all custom property names

2. Create `src/styles/global.css`:
   - Reset & base styles (lines 1–74)
   - Scrollbar definitions (lines 28–74)
   - `::selection`, `a` base styles
   - This file is imported once in `main.tsx` or `App.tsx`

3. Create `src/styles/layout.css`:
   - App shell layout (lines 160–242)
   - Top bar / tab bar (lines 243–519)
   - Background overlay / tiled background (lines 204–222)

### Phase 2 (v29): Component CSS Modules

Migrate component-specific styles from `App.css` into per-component `.module.css` files:

| Priority | Component | App.css Lines | Target File |
|----------|-----------|--------------|-------------|
| 1 | FeedEntryCard | 1147–1889, 3046–3059 | `components/FeedEntryCard.module.css` |
| 2 | VaultScreen | 2024–2647 | `screens/VaultScreen.module.css` |
| 3 | LoginScreen | 2651–2841, 3853–3932 | `screens/LoginScreen.module.css` |
| 4 | ImportScreen | 2842–3000 | `screens/ImportScreen.module.css` |
| 5 | SettingsScreen | 3003–3022 | `screens/SettingsScreen.module.css` |
| 6 | IdentitySetupModal | 3647–3728 | `components/IdentitySetupModal.module.css` |
| 7 | RecoveryModal | 3729–3852 | `components/RecoveryModal.module.css` |
| 8 | ContextPanel | 704–827 | `components/ContextPanel.module.css` |
| 9 | FeedScreen (lens/masonry) | 3947–4071 | `screens/FeedScreen.module.css` (merge with existing `.css`) |
| 10 | Shared (buttons, forms, cards, modals, empty states, utility) | Various | `styles/shared.module.css` |

### Final Structure

```
src/
├── styles/
│   ├── global.css               — Resets, scrollbars, base element styles
│   ├── layout.css               — App shell, top bar, tab bar, background overlay
│   ├── variables.css            — All CSS custom property definitions (reference)
│   └── shared.module.css        — Shared primitives (buttons, forms, cards, modals, badges)
├── themes/
│   ├── geocities.css            — Cozy mode (earth tones)
│   ├── win98.css                — Desktop mode (Win98)
│   ├── midnight.css             — Midnight mode
│   └── hacker.css               — Hacker theme
├── screens/
│   ├── FeedScreen.css           — Already extracted
│   ├── FeedScreen.module.css    — Lens toggles, gallery lens, masonry (from App.css)
│   ├── ProfileScreen.css        — Already extracted
│   ├── VaultScreen.module.css   — From App.css section 15
│   ├── LoginScreen.module.css   — From App.css section 19 + recovery
│   ├── ImportScreen.module.css  — From App.css section 20
│   ├── SettingsScreen.module.css — From App.css section 22
│   ├── FriendsScreen.css        — Already extracted
│   ├── ForumScreen.css          — Already extracted
│   ├── GroupScreen.css          — Already extracted
│   ├── ChatScreen.css           — Already extracted
│   └── AuditScreen.css          — Already extracted
├── components/
│   ├── FeedEntryCard.module.css — From App.css sections 7–10c
│   ├── ContextPanel.module.css  — From App.css section 4b
│   ├── IdentitySetupModal.module.css — From App.css section 30
│   ├── RecoveryModal.module.css — From App.css recovery sections
│   ├── chat/
│   │   └── ChatComposer.module.css — Already extracted
│   └── feed/
│       └── FeedMedia.css        — Already extracted
└── App.css                      — Reduced to imports only (or deleted)
```

## Migration Order

### Phase 1 (v28) — Low Risk, High Impact
1. **Extract `global.css`** — Reset, scrollbar, base styles. Import in `main.tsx`. No class name changes needed.
2. **Extract `variables.css`** — Document all CSS custom properties. No functional change.
3. **Extract `layout.css`** — App shell and top bar. Import in `App.tsx`. No class name changes.

**Verification after Phase 1:** `App.css` reduced by ~500 lines. Visual parity confirmed. No component changes required.

### Phase 2 (v29) — Component-by-Component
Each component migration follows this pattern:
1. Copy relevant CSS section from `App.css` to `ComponentName.module.css`
2. Update component to `import styles from './ComponentName.module.css'`
3. Replace className strings with `styles.className`
4. Remove the section from `App.css`
5. Verify with `pnpm tauri dev` — visual parity check
6. Commit

**Recommended order (highest-impact first):**
1. FeedEntryCard (most frequently rendered component, highest conflict risk)
2. VaultScreen (624 lines, large standalone section)
3. LoginScreen (191 lines + 80 lines recovery)
4. ImportScreen (159 lines)
5. SettingsScreen (small but frequently modified)
6. IdentitySetupModal / RecoveryModal (modal flows)
7. ContextPanel (sidebar)
8. FeedScreen lens/masonry (merge with existing `.css`)
9. Shared primitives (buttons, forms, cards, modals)

## CSS Module Naming Convention

Use kebab-case class names in CSS files, camelCase in JS:

```css
/* FeedEntryCard.module.css */
.feed-entry-card { ... }
.card-header { ... }
.author-avatar { ... }
.post-text { ... }
.media-grid { ... }
.engagement-bar { ... }
.repost-banner { ... }
.reply-context { ... }
```

```tsx
// FeedEntryCard.tsx
import styles from './FeedEntryCard.module.css';

<div className={styles.feedEntryCard}>
  <div className={styles.cardHeader}>
    <img className={styles.authorAvatar} ... />
```

## Shared Primitives

Some styles are used across multiple components and should live in `styles/shared.module.css`:

| Primitive | Used By |
|-----------|---------|
| `.win98-raised`, `.win98-sunken`, `.win98-pressed`, `.win98-flat` | All screens |
| `.btn-primary`, `.btn-secondary`, `.btn-ghost` | All screens |
| `.input-text`, `.input-select`, `.input-textarea` | All forms |
| `.card`, `.card-header`, `.card-body` | Vault, settings, profile |
| `.modal-overlay`, `.modal-content` | All modals |
| `.empty-state` | Vault, feed, friends |
| `.source-badge` | FeedEntryCard, profile |
| `.badge-new`, `.badge-status` | FeedEntryCard, friends |

These should be exported from `shared.module.css` and imported by each component that needs them. Alternatively, keep them as global classes in `global.css` if they are used via `className="win98-raised"` directly in JSX without module imports.

## Animated Decorations

The animated decoration styles (marquee, sparkle, cursor blink, hit counter, webring) are scattered across lines 3067–3184. These should be:
- Moved to `styles/animations.css` (global, since they are used by multiple components)
- Or converted to CSS-in-JS if they are component-specific

## Responsive Breakpoints

Mobile responsive styles (lines 3185–3646) are interleaved with component styles. During Phase 2 migration:
- Each component's responsive rules move with that component's `.module.css` file
- Global responsive rules (mobile bottom nav, tablet layout) go in `layout.css`
- Use consistent breakpoints: `768px` (mobile), `1024px` (tablet)

## Handoff

**Implementing agent:** Frontend (Track B)

**Frontend agent should:**
1. Execute Phase 1 in v28 — extract `global.css`, `variables.css`, `layout.css`
2. Execute Phase 2 in v29 — migrate components one by one in the recommended order
3. After all migrations, `App.css` should contain only `@import` statements or be deleted
4. Verify visual parity after each component migration with `pnpm tauri dev`
5. Run `npx tsc --noEmit` after each migration to catch any className type errors
