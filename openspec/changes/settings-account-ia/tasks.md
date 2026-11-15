# Tasks — settings-account-ia

## 1. Data migration

- [ ] 1.1 Migration: add `users.nsfw_preference TEXT NOT NULL DEFAULT 'exclude'`
      with CHECK (`exclude|blur|show`); backfill `false → 'exclude'`,
      `true → 'show'` from `users.show_nsfw`; extend the `users.theme` roster
      (new values `retrofuturistic`, `light`, `dark`; `1999` id reused for the
      redone palette); add `users.feed_prefs` (JSONB) for sort + source mix.
      Verify: `cargo build` passes; psql shows the new columns; backfill counts
      match the pre-migration `show_nsfw` true/false counts.
- [ ] 1.2 Migration: one-per-network guard data pass — report any existing
      multi-link users (per provider) in the migration header comment (no
      forced deletion; UI handles unlink-first). Verify: report present iff
      multi-link rows exist.
- [ ] 1.3 Drop `users.show_nsfw` after in-repo consumers migrate (task 2.2) —
      clean cutover, no shim reads. Verify: repo-wide search shows zero
      `show_nsfw` references; `cargo build` + tests green.

## 2. Backend — settings API + guards

- [ ] 2.1 `PATCH /api/settings/{section}` (sections `appearance`,
      `moderation`, `interests`, `feed`) returning the updated settings blob;
      values map to the real schema (`users.theme`, `users.nsfw_preference`,
      `users.interests`, `users.feed_prefs`). Verify: curl each section's PATCH;
      responses reflect saved values; invalid section → 404/400.
- [ ] 2.2 Migrate NSFW consumers (`profile.rs`, `feed/mod.rs`
      `fetch_show_nsfw`, `feed/snapshots.rs` seed_key) from `show_nsfw: bool`
      to `nsfw_preference` three-state; the serve-path/quote-label enforcement
      change consumes this value (no duplication here). Verify: `cargo test`
      green; feed respects exclude/blur/show per the preference.
- [ ] 2.3 One-per-network enforcement on `/api/accounts/link`: reject a second
      link for a provider that already has one (clear error). Verify: second
      Bluesky link is rejected; Mastodon link alongside one Bluesky succeeds;
      re-link after unlink succeeds.
- [ ] 2.4 `GET /api/account/export` unchanged (already implemented) — confirm
      it returns the ZIP for the authenticated user. Verify: curl returns
      `application/zip` with per-table JSON.
- [ ] 2.5 `cargo build` + `cargo test` green; endpoint smoke: PATCH each
      section, mute/unmute, export, account delete (test account).

## 3. Frontend shell — Account + Settings IA

- [ ] 3.1 Rename `Accounts` tab → `Account` (singular): `TabName` variant,
      `TAB_ICONS`, `SidebarNav` `NAV_ITEMS` label, More-sheet label. Verify:
      nav shows "Account" everywhere; the tab opens the Account screen.
- [ ] 3.2 Add `Settings` `TabName` variant + `SidebarNav` NAV_ITEMS entry +
      MobileNav More-sheet item + `App.tsx` tab→screen mount. Verify: Settings
      opens from desktop nav and mobile More sheet; it joins the open-tab set.
- [ ] 3.3 Rework `AccountsScreen` → Account: sections Connections (linked
      accounts + one-per-network Add), Data (import entry point + export UI
      over `GET /api/account/export`), Deletion (existing delete modal,
      immediate + 30-day). Remove the RSS panel (moved out per proposal —
      RSS removal from the Feed sidebar is `feed-refocus`'s, not this change).
      Verify: browser — Account shows three sections, no RSS panel; export
      downloads a ZIP; delete modal works with username confirmation.
- [ ] 3.4 New `SettingsScreen` shell: sidebar (desktop) / tabs (tablet) /
      accordion (mobile) + the four v1 sections in order (Appearance,
      Moderation & content, Interests, Feed & sources); unauthenticated →
      login redirect. Verify: `tsc` + `vite build` green; shell renders with
      placeholder section bodies.
- [ ] 3.5 `tsc --noEmit` + `vite build` green for the shell work.

## 4. Themes — app-wide theme system

- [ ] 4.1 App-chrome theme layer: a root-level class (e.g. `app-theme-<id>`)
      driving the existing CSS-variable palette pattern (`--bg-primary`,
      `--text-primary`, `--accent`, …) across the app chrome (nav, feed, cards,
      controls). Verify: switching the class restyles the whole chrome live.
- [ ] 4.2 Palettes: keep Default, Terminal, XP; redo `1999` as polished Y2K
      desktop aesthetic (same id, new palette); add `retrofuturistic`
      (glassy/chrome/aqua), `light` (clean modern), `dark` (ergonomic dark
      mode, not inverted terminal). Verify: each theme renders distinctly;
      Dark meets readability on chrome surfaces.
- [ ] 4.3 Profile themes stay scoped: `.profile-theme.theme-*` wrapper on
      profile pages unchanged; app chrome never reads it. Verify: viewing an
      XP-profile page under a Dark app theme keeps chrome Dark.
- [ ] 4.4 Settings → Appearance: theme selector (full roster, current
      indicated) saving via `PATCH /api/settings/appearance`; applies live.
      Verify: browser — pick Retrofuturistic → chrome restyles → reload keeps
      it (account-stored).
- [ ] 4.5 Legacy value mapping: `default|terminal|1999|xp` load with no
      prompt; unknown value falls back to Default. Verify: seeded user with
      `xp` loads XP; corrupt value loads Default and selector shows Default.

## 5. NSFW three-state + moderation UI

- [ ] 5.1 Settings → Moderation & content: three-state NSFW control
      (exclude/blur/show) saving via `PATCH /api/settings/moderation`;
      new users default exclude. Verify: browser — change state → feed
      behavior changes per state (exclude hides, blur blurs, show shows).
- [ ] 5.2 Migration UI seam: existing `false→exclude` / `true→show` users see
      their migrated state selected on first load. Verify: migrated test
      accounts show the expected state.
- [ ] 5.3 Muted/blocked management: list muted + blocked accounts
      (`GET /api/muted`) with per-row unmute/unblock (`POST /api/unmute` /
      block removal); consistent with post-card quick actions. Verify: mute
      from a post card → appears in the list; unmute removes it.
- [ ] 5.4 Note (no code here): the in-flight quote-label folding + serve-path
      enforcement change consumes `nsfw_preference`; confirm the seam against
      that change's spec before merge. Verify: cross-change review note
      recorded.

## 6. Interests + feed & sources preferences

- [ ] 6.1 Settings → Interests: the interest picker (`InterestStep` catalog)
      pre-populated from `users.interests`, saving via
      `PATCH /api/settings/interests` + the existing
      `POST /api/subscriptions/bootstrap` write path; keep the
      `bytescape_interests` localStorage mirror in sync. Verify: add/remove an
      interest → feed content changes; new device shows account-stored
      interests.
- [ ] 6.2 Settings → Feed & sources: default sort (from localStorage
      `bytescape_feed_sort`) + source mix (the All/Bluesky/Mastodon source
      filter) saved via `PATCH /api/settings/feed` into `users.feed_prefs`.
      Verify: saved sort + mix persist across sessions; feed requests default
      to them when unspecified.
- [ ] 6.3 Feed integration: `api/feed` requests default `source_categories`
      and sort from the saved preferences when the request omits them (existing
      `cat_allowed` plumbing reused). Verify: feed opens scoped/sorted per
      saved prefs; explicit session overrides still work.

## 7. End-to-end verification and docs

- [ ] 7.1 Full browser walkthrough with evidence for each spec scenario:
      nav entries (desktop + mobile), Account sections (connections one-per-
      network, data import/export, deletion gate, no RSS), Settings sections
      in order, theme roster + scoping + legacy mapping, NSFW three-state +
      migration, muted/blocked lists, interests living setting, feed prefs.
- [ ] 7.2 `cargo build` + `cargo test`, `tsc --noEmit`, `vite build` all green.
- [ ] 7.3 Screenshots: Account screen, Settings screen (each section), theme
      picker with each roster theme applied.
- [ ] 7.4 Update `STATUS.md` + `DECISIONS.md` (the "Account is the source,
      Settings is the fine tuner" principle + theme roster + NSFW three-state +
      one-per-network decisions); mark `wiki/design/screens/settings.md` as
      superseded-in-direction by this change. Verify: docs match shipped
      behavior.

## Workflow follow-up (untracked)

- `/openspec-sync-specs` after apply, then `/openspec-archive-change
  settings-account-ia`.
- RSS removal from the Feed sidebar: `feed-refocus` (in flight) + a later
  cleanup change — out of scope here.
- Deferred Settings sections (notification prefs, accessibility, language,
  RSS) get their own change(s) later.
