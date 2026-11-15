# Proposal — settings-account-ia

## Why

Bytescape now has account powers with no home: data export (backend `export.rs`,
zero UI), account deletion (shipped in the identity-realignment sprint, buried in
AccountsScreen), connection management, and a growing pile of preferences
(theme, NSFW, interests, feed defaults) living in ad-hoc places (profile edit
modal, onboarding step, localStorage). The unimplemented v2 draft
(`wiki/design/screens/settings.md`) proposed one settings mega-screen; the owner
has since made the direction call that supersedes it:

> **"Account is the source, Settings is the fine tuner."**

Account owns identity and data (connections, import/export, deletion). Settings
owns tunable preferences (appearance, moderation, interests, feed behavior). RSS
is dropped from the product for now and its panel leaves AccountsScreen.

## Guiding principle (owner's words — the organizing rule for every decision here)

**"Account is the source, Settings is the fine tuner."**

## What Changes

- **ACCOUNT** (existing "Accounts" tab renamed to **"Account"**, singular):
  - **Connections** — linked Bluesky/Mastodon account management, the existing
    surface, with a hard **one-per-network rule**: exactly one Bluesky link and
    one Mastodon link per Bytescape account (anti-spam-farm constraint — spec
    requirement, not a suggestion).
  - **Data import/export** — the archive import entry point plus an export UI
    surfacing the existing `GET /api/account/export` (implemented backend, no UI
    today).
  - **Account deletion** — the identity-realignment deletion surface
    (`POST /api/account/delete` immediate + 30-day soft-delete) surfaced here.
  - The **RSS panel moves out** of AccountsScreen (RSS dropped from product for
    now; see coordination note below).
- **SETTINGS** (NEW left-nav entry + `TabName` variant + MobileNav More-sheet
  item — `apps/web/src/components/tabs.ts`, `SidebarNav.tsx` `NAV_ITEMS`,
  `App.tsx` More sheet). v1 sections in priority order:
  1. **Appearance** — NEW APP-WIDE THEME SYSTEM, independent from profile
     themes (profile themes stay scoped to profile pages, owner decision).
     Theme roster: keep Default, Terminal, XP; redo **1999** as a polished Y2K
     desktop aesthetic; add **Retrofuturistic** (Y2K-futurism: glassy/chrome/
     aqua); add **Light** (clean modern) and **Dark** (proper ergonomic dark
     mode, not an inverted terminal). Storage: `users.theme` column exists
     (`default|terminal|1999|xp`) — extend the roster; current themes apply
     only via the `.profile-theme` wrapper (`styles.css` ~2803–2935) — spec the
     app-chrome layer and how legacy profile-theme values map.
  2. **Moderation & content** — three-state NSFW preference
     (exclude / blur / show) replacing the boolean `users.show_nsfw`
     (migration: `false→exclude`, `true→show`, new users default `exclude`),
     plus muted/blocked accounts management (existing `POST /api/mute`,
     `POST /api/unmute`, `GET /api/muted`, `muted_accounts` table with
     `muted_type` mute|block).
  3. **Interests** — the interest picker (`InterestStep.tsx` +
     `users.interests` + localStorage mirror `bytescape_interests`) becomes a
     living Settings section, not just an onboarding step.
  4. **Feed & sources** — default sort preference (currently
     localStorage `bytescape_feed_sort`) and source-mix persistence (the
     All/Bluesky/Mastodon source filter as a saved preference, feeding the
     existing `api/feed` `source_categories`/`cat_allowed` plumbing).
  - Deferred (out of scope for this change): notification prefs, accessibility,
    language, RSS.
- **API shape**: a `PATCH /api/settings/{section}` pattern (from the old draft,
  corrected to the real schema — the draft referenced unmigrated columns). Reuse
  existing endpoints: `PUT /api/profile/me` (theme/interests/show_nsfw today),
  `GET/POST /api/settings/posting-identity`, `/api/mute*`, `export.rs`.
- **NSFW three-state dependency**: the three-state preference interacts with the
  in-flight quote-label folding + serve-path policy enforcement (being
  implemented separately). This change notes the dependency and defines the
  preference surface; it does NOT implement or duplicate the enforcement work.

## Coordination: RSS

`openspec/changes/feed-refocus/proposal.md` (not archived) already proposes
removing the RSS sidebar column from the Feed screen. This change does **not**
implement RSS removal — that is a separate cleanup change later. This change
only moves the RSS panel out of AccountsScreen as part of the Account/Settings
split.

## Capabilities

### New Capabilities

- `app-settings`: the Settings section shell — the left-nav entry, the
  `TabName` variant, mobile More-sheet entry, section layout (sidebar/tabs/
  accordion), and the `PATCH /api/settings/{section}` save pattern.
- `app-themes`: the app-wide theme system — theme roster, app-chrome theming
  layer, profile-theme scoping, and legacy `users.theme` value mapping.
- `account/connections`: Account → Connections — linked Bluesky/Mastodon
  management with the one-per-network rule.
- `account/data-controls`: Account → Data import/export + Account deletion
  surfaces (export UI over `GET /api/account/export`; deletion entry point).
- `content-moderation`: three-state NSFW preference (exclude/blur/show) and
  muted/blocked accounts management in Settings → Moderation & content.
- `user-interests`: Interests as a living Settings section (picker +
  persistence).
- `feed-preferences`: default sort + source-mix persistence as saved
  preferences.

### Modified Capabilities

- None — no existing spec owns settings IA, app themes, or preferences. RSS
  panel removal from AccountsScreen is an implementation relocation, not a
  spec requirement change (RSS has no spec; its Feed-side removal belongs to
  `feed-refocus`).

## Impact

- **Frontend (apps/web/src):** new `SettingsScreen` (v1: Appearance,
  Moderation, Interests, Feed & sources); `AccountsScreen` reduced/reworked to
  Account (Connections + Data + Deletion), RSS panel removed; `tabs.ts`
  `TabName` + `SidebarNav` `NAV_ITEMS` + `App.tsx` More sheet gain "Settings",
  "Accounts" label → "Account"; theme selector moves to Settings → Appearance
  (ProfileToolbar keeps profile-theme picker for profile pages); new
  app-chrome theme layer in `styles.css` (today themes apply only via
  `.profile-theme` wrapper).
- **Backend (bytescape-server):** migration extending `users.theme` roster and
  converting `users.show_nsfw` BOOLEAN → three-state (`nsfw_preference`
  TEXT: `exclude|blur|show`, migrate `false→exclude`, `true→show`, default
  `exclude`); `PATCH /api/settings/{section}` endpoints (appearance,
  moderation, interests, feed); one-per-network enforcement on
  `/api/accounts/link`; `GET /api/account/export` already exists (no backend
  change).
- **Dependencies:** quote-label folding + serve-path NSFW policy (in-flight,
  separate change) — the three-state preference surfaces here; enforcement
  logic stays where it is being built.
- **Data:** `users.theme` and `users.show_nsfw` migrations (backward-compatible
  reads); no PDS writes (settings are app-DB only, per AD-01b).
- **Docs:** this proposal supersedes the direction in
  `wiki/design/screens/settings.md` (v2 draft) — that draft remains a design
  reference but its IA (one mega-screen) is replaced by the Account/Settings
  split.
