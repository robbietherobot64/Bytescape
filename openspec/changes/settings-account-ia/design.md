# Design — settings-account-ia

## Context

See proposal.md — Why. Current state that shapes the approach: preferences are
scattered (theme picker in `ProfileToolbar.tsx` saving via `PUT /api/profile/me`;
interests in `InterestStep.tsx`/`FeedColumn.tsx` with a localStorage mirror and
one `POST /api/subscriptions/bootstrap` write; feed sort in localStorage
`bytescape_feed_sort`; NSFW as boolean `users.show_nsfw` via `PUT /api/profile/me`).
`AccountsScreen.tsx` (641 lines) mixes connections, import, export, RSS, mutes,
and deletion. Backend already has: `GET /api/account/export` (ZIP, no UI),
`POST /api/account/delete` + `/restore` (immediate + 30-day soft-delete),
`/api/mute` `/api/unmute` `/api/muted` (`muted_accounts.muted_type` mute|block),
`GET/POST /api/settings/posting-identity`, and `api/feed`'s
`source_categories`/`cat_allowed` plumbing (`CombinedQuery.source_categories`,
`feed/mod.rs:482,828`). Theme values today: `users.theme` free TEXT defaulting
`'default'` (migrations/001 line 20), applied only via `.profile-theme.theme-*`
wrapper on profile pages (`styles.css` 2802–2890; `ProfileScreen.tsx:371`); app
chrome uses one `:root` terminal palette (`styles.css` 6–43) — no app-wide
theming exists. `users.show_nsfw` BOOLEAN (migration 056).

## Goals / Non-Goals

**Goals:**
- Account = identity/data surface; Settings = preference surface; one nav entry
  each, wired through the existing tab-state machine (no router).
- App-wide theme system layered over the existing CSS-variable palette pattern,
  keeping profile themes scoped to profile pages.
- Three-state NSFW preference with a backward-compatible migration, defined as
  a preference surface only (enforcement is the in-flight change's).
- One-per-network connection rule enforced server-side.
- All preference writes through one `PATCH /api/settings/{section}` shape,
  reusing existing endpoints where they already fit.

**Non-Goals:**
- RSS removal from the Feed sidebar (`feed-refocus` + later cleanup change).
- Notification prefs, accessibility, language, custom CSS editor (deferred).
- The in-flight quote-label folding + serve-path NSFW enforcement implementation.
- A client-side router or state library — the tab-state machine and
  window-event patterns stay.

## Decisions

1. **Two nav entries, not one mega-screen.** "Account" (rename of the existing
   `Accounts` tab) and new "Settings". The v2 draft's single `/settings`
   mega-screen is superseded by the owner's principle. *Alternative rejected:*
   one screen with two sections — conflates identity actions with preferences
   and makes the one-per-network rule invisible.

2. **`PATCH /api/settings/{section}` for preference writes** (sections:
   `appearance`, `moderation`, `interests`, `feed`), each returning the updated
   settings blob. `PUT /api/profile/me` keeps its current fields for profile
   editing (theme/interests/show_nsfw remain writable there for the profile
   modal's quick actions); Settings writes are the authoritative path and the
   profile endpoint delegates to the same row update. *Alternative rejected:*
   separate endpoint per field — the draft's section pattern is already the
   agreed API shape and keeps saves atomic per section.

3. **NSFW three-state column: `users.nsfw_preference TEXT NOT NULL DEFAULT
   'exclude'`** with CHECK (`exclude|blur|show`), migration mapping
   `show_nsfw=false → 'exclude'`, `true → 'show'`; the boolean column is dropped
   after backfill (clean cutover — no shim reads). New users default `exclude`.
   *Alternative rejected:* keep boolean + second column — two sources of truth
   for one preference.

4. **App-chrome theme layer = a root-level class** (e.g. `app-theme-<id>` on the
   app shell root) driving the same CSS custom properties the profile themes
   already define (`--bg-primary`, `--text-primary`, `--accent`, …), so one
   palette definition serves both scopes. Profile pages keep the
   `.profile-theme.theme-*` wrapper; app chrome never reads it. Legacy mapping:
   `users.theme` values `default|terminal|1999|xp` stay valid and gain the new
   roster entries (`retrofuturistic`, `light`, `dark`); the redone `1999`
   palette replaces the old one in place (same id, new aesthetic — migration is
   palette-only, no data change).

5. **One-per-network enforced at the API layer** on `/api/accounts/link`:
   reject a second link for a provider that already has one (exact one Bluesky
   + one Mastodon per Bytescape account). UI mirrors it (hide/disable Add for a
   filled network) but the API is the enforcement point (anti-spam-farm).

6. **Source-mix preference stored server-side** (Settings → Feed & sources:
   default sort + source mix) in a new `users.feed_prefs` JSONB column (or
   equivalent flat columns — schema detail for implementation), seeded from
   today's localStorage values on first Settings load. The feed request keeps
   its `source_categories` param; the saved preference becomes the default when
   the request omits it.

7. **Interests reuse the existing bootstrap write** (`POST
   /api/subscriptions/bootstrap` + `users.interests`); the Settings section is a
   second entry point to the same picker, keeping the localStorage mirror
   (`bytescape_interests`) in sync.

## Risks / Trade-offs

- **Theme migration re-skins the app** for users on old `1999` — the palette
  swap is intentional (owner: "REDO '1999'"); call it out in release notes.
  → Mitigation: keep the id; the change is visual only.
- **Dropping `users.show_nsfw`** breaks any external reader of the boolean.
  → Mitigation: only in-repo consumers exist (verified: `profile.rs`,
  `feed/mod.rs` `fetch_show_nsfw`, `snapshots.rs` seed_key); all migrate in the
  same change (clean cutover).
- **One-per-network may block existing multi-link users** if any exist.
  → Mitigation: migration reports affected rows; unlink-first flow in UI; no
  forced data loss (user chooses which link to keep).
- **NSFW preference vs in-flight enforcement change** — both touch the NSFW
  decision path. → Mitigation: this change owns the *preference value* and its
  API/UI; the enforcement change owns folding/policy; the spec notes the seam
  (preference value consumed by enforcement) and neither duplicates the other.

## Migration Plan

1. Migration N: add `users.nsfw_preference` + backfill from `show_nsfw`, add
   roster CHECK for `users.theme` (or keep TEXT + validate in API — schema
   detail), extend `feed_prefs`. Deploy backend (reads both during rollout
   window only if needed — clean cutover preferred since both sides deploy
   together on the test server).
2. Backend: `PATCH /api/settings/{section}`, one-per-network guard, NSFW
   three-state plumbing to `fetch_show_nsfw`/`snapshots` consumers.
3. Frontend: Settings screen + Account rework + theme layer, behind the normal
   deploy (no flag needed — additive nav entry).
4. Rollback: migrations are additive except the `show_nsfw` drop; rollback =
   redeploy previous build + revert migration (documented in the migration
   header).

## Open Questions

None blocking — the owner made the IA, theme roster, NSFW three-state, and
one-per-network decisions. Deferred sections (notifications, accessibility,
language, RSS) are explicitly out of scope and need no answer now. Schema
detail for `feed_prefs` (JSONB vs columns) is an implementation choice that
does not change the spec.
