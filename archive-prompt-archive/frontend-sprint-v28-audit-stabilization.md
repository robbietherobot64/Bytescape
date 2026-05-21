# Sprint v28: Post-Audit Code Stabilization — Frontend Track

## Objective

Execute the HIGH and MEDIUM frontend stabilization tasks identified in the 2026-05-17 comprehensive code audit. This sprint begins CSS module migration, starts decomposing component monoliths, removes dead dependencies, and fixes type system issues on the frontend side. All four agents work in parallel — you own the React/TypeScript frontend exclusively.

## Pre-Conditions
- ✅ TypeScript compiles cleanly (`npx tsc --noEmit` — zero errors)
- ✅ All 281+ frontend tests pass (`pnpm test -- --run`)
- ✅ Systems agent is producing architecture docs in `docs/tech_spec/` — wait for the CSS module migration plan before starting F28-5
- ✅ Backend agent is fixing `Screen`/`AuthInfo`/`AuthStatus`/`FeedTab` type issues — coordinate if needed, but your tasks are independent

## Context: Current State

| Stat | Value |
|------|-------|
| React components | ~57 files in `src/components/` |
| Screen components | 25 files in `src/screens/` |
| Custom hooks | 13 files in `src/hooks/` |
| Zustand stores | 8 stores in `src/store/` |
| App.css lines | **5,346** (single file with 4 themes) |
| Frontend test files | 18 (`src/` subdirectories) |
| NPM deps | React 19, Zustand, TipTap, GrapesJS, Vite 7, Vitest 4 |

## Key Files Map

| File | Purpose | Lines | Issue |
|------|---------|-------|-------|
| `src/App.css` | **Monolith** — global CSS, 4 themes, all component styles | **5,346** | Needs CSS module extraction |
| `src/App.tsx` | Root shell, auth, P2P init, tab rendering, ErrorBoundary | 952 | All 13 screens render simultaneously (`display: none`) |
| `src/screens/ChatScreen.tsx` | **Monolith** — 3-column chat, tabs, polling, compose | **818** | Needs decomposition |
| `src/screens/SettingsScreen.tsx` | **Monolith** — all settings sections | **759** | Needs decomposition |
| `src/components/FeedEntryCard.tsx` | **Monolith** — media, video, links, quote, engagement, audience, threads | **697** | Needs decomposition |
| `src/components/FeedScreen.tsx` | Main feed with tabs | 580 | Manageable |
| `src/providers/DataProvider.ts` | Monolithic IPC interface | 657 | Content agent is splitting this — do NOT touch |
| `src/providers/TauriDataProvider.ts` | IPC bridge implementation | 701 | Content agent is splitting this — do NOT touch |
| `src/types/index.ts` | All TypeScript types | 790 | Systems agent is fixing type duplications |
| `src/store/index.ts` | Barrel re-exports for 8 stores | 15 | Fine |
| `src/hooks/useUnifiedFeed.ts` | Feed data fetching | — | Already stabilized in v25 |
| `src/hooks/useBlobUrl.ts` | Blob URL resolution (individual IPC per hash) | — | Batching issue acknowledged but out of scope for v28 |
| `package.json` | NPM dependencies | — | Has dead `wouter` dependency |

## Tasks — HIGH Priority

### F28-1: Remove Dead `wouter` Dependency 🟡
**Files:** `bytescape/package.json`, `src/` (audit)

**Problem:** `wouter` is installed in `package.json` but never imported anywhere in the codebase. All navigation is Zustand-driven.

**Required:**
1. Run `grep -r "wouter" src/` to verify zero usages.
2. Run `pnpm remove wouter` from `bytescape/`.
3. Run `npx tsc --noEmit` to verify no breakage.
4. Run `pnpm test -- --run` to verify no breakage.

### F28-2: Audit `hls.js` Usage 🟡
**Files:** `bytescape/package.json`, `src/components/VideoPlayer.tsx`

**Problem:** `hls.js` is installed but HLS video resolution now happens entirely in Rust (`resolve_hls_video` in `commands/media.rs`). The frontend `hls.js` may be dead weight.

**Required:**
1. Run `grep -r "hls\.js\|hls\.\|Hls\b" src/ --include="*.ts" --include="*.tsx"` to find all references.
2. If `hls.js` is NOT imported or used anywhere in the frontend:
   - Run `pnpm remove hls.js`.
   - If `@types/hls.js` or similar type packages exist for it, remove those too.
3. If `hls.js` IS used in VideoPlayer:
   - Document where and how (likely as a fallback player).
   - Leave it in place but add a comment explaining it's a fallback for non-Rust-resolved HLS.
4. Run `npx tsc --noEmit` and `pnpm test -- --run`.

### F28-3: Fix `Screen` Type — Frontend Side 🟡
**Files:** `src/store/nav.ts`

**Problem:** `store/nav.ts:6` defines `Screen` with 17 values, while `types/index.ts:408` defines it (deprecated) with only 13. The Systems agent is consolidating these — you need to update your imports.

**Wait for:** Systems agent to complete S28-1 (consolidate `Screen` type into `types/index.ts`). Then:

1. Remove `Screen` definition from `store/nav.ts`.
2. Import `Screen` from `../types` instead.
3. If any component imports `Screen` from `store/nav` → change to `types`.
4. Run `grep -r "from.*store.*Screen\|from.*nav.*Screen" src/` to find all imports.
5. Run `npx tsc --noEmit`.

### F28-4: Fix `AuthInfo` / `AuthStatus` — Frontend Side 🟡
**Files:** `src/store/auth.ts`, `src/App.tsx`, and any components using `AuthInfo`

**Problem:** `store/auth.ts` defines `AuthInfo` (without `web_did`), while `types/index.ts` defines `AuthStatus` (with `web_did`). The Systems agent is consolidating — you need to update consumers.

**Wait for:** Systems agent to complete S28-2. Then:

1. Remove `AuthInfo` from `store/auth.ts`.
2. Import and use `AuthStatus` from `../types` instead.
3. Update `useAuthStore` interface to use `AuthStatus | null`.
4. Search for all files importing `AuthInfo`: `grep -r "AuthInfo\b" src/ --include="*.ts" --include="*.tsx"`.
5. Update each to use `AuthStatus`. If any component destructures `web_did`, ensure it works.
6. Run `npx tsc --noEmit`.

### F28-5: Begin `App.css` → CSS Modules Migration — Phase 1 🔴
**Files:** `src/App.css`, new `src/styles/` directory

**Wait for:** The Systems agent's `docs/tech_spec/css-module-migration-plan.md`. Then:

Phase 1 (this sprint): Extract themes and CSS custom properties from `App.css`.

1. Create directory structure:
   ```
   src/
   ├── styles/
   │   ├── global.css          — resets, scrollbars, basic layout
   │   ├── variables.css       — all CSS custom properties extracted from themes
   │   └── themes/
   │       └── (existing theme files moved here)
   ```
2. Extract all CSS custom properties (`--bg-primary`, `--accent-purple`, `--text-primary`, etc.) into `styles/variables.css`. All four themes' variable blocks go here.
3. Move `src/themes/geocities.css`, `win98.css`, `midnight.css`, `hacker.css` into `src/styles/themes/`.
4. Create `src/styles/global.css`:
   - CSS reset (box-sizing, margin/padding zero)
   - Scrollbar styles
   - Body/html base styles
   - Import `variables.css` and theme files
5. Update `src/App.tsx` imports — change theme import paths from `./themes/geocities.css` to `./styles/themes/geocities.css` etc. Add `import "./styles/global.css"`.
6. Keep `App.css` in place but add a comment at the top: `/* TODO(v29): Remaining component styles to be extracted into .module.css files */`.
7. Phase 2 (v29): Migrate individual components to `.module.css` files. Do NOT start this in v28.
8. Run `npx tsc --noEmit` and `pnpm test -- --run`.

### F28-6: Begin Component Decomposition — Phase 1 🔴
**Files:** `src/screens/ChatScreen.tsx`, `src/screens/SettingsScreen.tsx`, `src/components/FeedEntryCard.tsx`

Phase 1 (this sprint): Extract at minimum one sub-component from each monolith.

**ChatScreen.tsx (818 lines):**
1. Extract the compose area into `src/components/chat/ChatComposer.tsx`:
   - Message text input, send button, attachment controls
   - Props: `onSend(text: string)`, `isSending: boolean`, `conversationId: string`
2. Update `ChatScreen.tsx` to import and use `ChatComposer`.
3. Create `src/components/chat/ChatComposer.module.css` for its styles (extracted from App.css).

**SettingsScreen.tsx (759 lines):**
1. Extract the "Connected Accounts" section into `src/components/settings/ConnectedAccounts.tsx`:
   - Lists linked accounts with disconnect buttons
   - "Connect New Account" button with platform picker
   - Props: `linkedAccounts: LinkedAccount[]`, `onDisconnect(id: string)`, `onConnectNew()`
2. Update `SettingsScreen.tsx` to import and use `ConnectedAccounts`.
3. Create `src/components/settings/ConnectedAccounts.module.css`.

**FeedEntryCard.tsx (697 lines):**
1. Extract the engagement bar into `src/components/feed/EngagementBar.tsx` (check if it already exists — it's referenced in prior sprints):
   - Like/Reply/Repost/Quote buttons with counts
   - Props: `item: FeedEntry`, `onLike()`, `onReply()`, `onRepost()`, `onQuote()`
2. If `EngagementBar.tsx` already exists, extract the next largest sub-component instead:
   - The media grid (`src/components/feed/MediaGrid.tsx`) — handles 1-4 image layout
   - Or the quote post embed (`src/components/feed/QuotedPost.tsx`)
3. Update `FeedEntryCard.tsx` to import the extracted component.
4. Create corresponding `.module.css` file.

### F28-7: Fix `FeedTab` Import Chain 🟡
**Files:** `src/store/nav.ts`

**Problem:** `store/nav.ts:3` imports `FeedTab` from `../hooks/useUnifiedFeed` instead of from `../types` where it's defined.

**Wait for:** Systems agent to complete S28-3 (verify `FeedTab` is exported from types). Then:

1. Change the import in `store/nav.ts` from `../hooks/useUnifiedFeed` to `../types`.
2. Verify `FeedTab` is exported from `types/index.ts`. If not, ask Systems agent to add the export.
3. Run `npx tsc --noEmit`.

## Tasks — LOWER Priority (only if F28-1 through F28-7 are complete)

### F28-8: Consolidate `VaultStats` / `VaultFileStats` Naming 🟡
**Files:** `src/types/index.ts`

**Problem:** Two interfaces with confusingly similar names:
- `VaultStats` — `{ total, by_source, by_type, media_count }`
- `VaultFileStats` — `{ total_files, total_size, by_kind, by_source }`

Both have `by_source` but with different shapes.

**Required:**
1. Identify which is the "real" one by checking usage: `grep -r "VaultStats\|VaultFileStats" src/ --include="*.ts" --include="*.tsx"`.
2. Rename `VaultStats` to `VaultItemStats` (it describes item-level counts).
3. Keep `VaultFileStats` as-is (it describes file-level file-manager stats).
4. Update all imports referencing the renamed type.
5. Run `npx tsc --noEmit`.

### F28-9: Remove Unused `DocTicketInfo` Type 🟡
**Files:** `src/types/index.ts`

**Problem:** `DocTicketInfo` at line 461 appears vestigial — `DataProvider` uses `SyncDocResult` instead.

**Required:**
1. Run `grep -r "DocTicketInfo\b" src/` to verify zero usages.
2. If zero usages: remove the interface.
3. Run `npx tsc --noEmit`.

## Guardrails
- Do NOT modify Rust files (`src-tauri/src/`). That is Backend agent scope.
- Do NOT modify `src/providers/DataProvider.ts` or `src/providers/TauriDataProvider.ts`. Content agent is restructuring these.
- Do NOT modify `src/types/index.ts` unless Systems agent explicitly delegates a specific type change to you (F28-8, F28-9 are yours).
- All new components follow the existing patterns — use CSS custom properties, maintain theme compatibility.
- Existing components that you extract must preserve their exact behavior. This is a refactor, not a feature change.
- Run `npx tsc --noEmit` after every file change. Run `pnpm test -- --run` before each commit.
- Commit with semantic messages: `refactor(frontend): extract ChatComposer from ChatScreen`, `chore: remove dead wouter dependency`, etc.

## Verification
1. `npx tsc --noEmit` — zero errors
2. `pnpm test -- --run` — all 281+ tests pass
3. All extracted sub-components render identically to their inlined predecessors
4. `wouter` is removed from `package.json` and `pnpm-lock.yaml`
5. `hls.js` is either removed or documented as intentionally kept
6. Theme files compile from their new `src/styles/themes/` location
