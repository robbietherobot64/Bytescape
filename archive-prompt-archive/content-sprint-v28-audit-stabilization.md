# Sprint v28: Post-Audit Code Stabilization — Content Track

## Objective

Execute the HIGH and MEDIUM content-track stabilization tasks identified in the 2026-05-17 comprehensive code audit. This sprint splits the monolithic DataProvider interface, fixes return types, consolidates overlapping type definitions, and adds a testing mock. All four agents work in parallel — you own the IPC layer and data type unification.

## Pre-Conditions
- ✅ TypeScript compiles cleanly (`npx tsc --noEmit` — zero errors)
- ✅ All 281+ frontend tests pass (`pnpm test -- --run`)
- ✅ Backend agent is fixing SEC-8 through SEC-12 and adding redb indexes — your tasks are independent
- ✅ Frontend agent is decomposing components and CSS — coordinate where needed but tasks are independent
- ✅ Systems agent is fixing `Screen` type duplication and `AuthInfo`/`AuthStatus` divergence — coordinate if those affect your files

## Context: Current State

| Stat | Value |
|------|-------|
| `DataProvider.ts` methods | **119** in a single interface |
| Parameter interfaces | **36** (one per method, mostly identical shapes) |
| Methods returning `Promise<unknown>` | **6** |
| Planned implementations | 3 (only `TauriDataProvider` exists; `RestDataProvider` and `WasmProvider` are TODO) |
| `TauriDataProvider.ts` lines | 701 (1:1 `invoke()` wrappers) |
| `types/index.ts` interfaces | 63 |
| `types/index.ts` type aliases | 13 |

## Key Files Map

| File | Purpose | Lines | Issue |
|------|---------|-------|-------|
| `src/providers/DataProvider.ts` | **Monolith** — IPC interface with 119 methods | 657 | Needs splitting into sub-interfaces |
| `src/providers/TauriDataProvider.ts` | **Monolith** — 1:1 invoke() delegation for all 119 methods | 701 | Will need to implement sub-interfaces |
| `src/providers/DataProviderContext.tsx` | React context provider for DataProvider | — | May need updating for sub-interfaces |
| `src/providers/index.ts` | Barrel export | — | May need updating |
| `src/types/index.ts` | All TypeScript types | 790 | `VaultStats`/`VaultFileStats` overlap, `DocTicketInfo` vestigial, `ImportProgress` unused in store |
| `src/store/app.ts` | App state store | 25 | Uses `string | null` for import progress instead of structured `ImportProgress` type |
| `src/store/index.ts` | Barrel re-exports | 15 | May need updating for new store types |

## Tasks — HIGH Priority

### C28-1: Split `DataProvider` into Sub-Interfaces 🔴
**Files:** `src/providers/DataProvider.ts`, new sub-interface files

**Problem:** The `DataProvider` interface has 119 methods designed for 3 implementations but only 1 exists. Any mock provider would need 119 method stubs. Six methods return `Promise<unknown>`.

**Required:** Split into these sub-interfaces, each in its own file:

```
src/providers/
├── DataProvider.ts            → becomes barrel combining sub-interfaces
├── interfaces/
│   ├── FeedProvider.ts        — getTimeline, getAuthorFeed, getUnifiedFeed, getTimelineUnified,
│   │                            listSavedFeeds, listFollowedHashtags, addFollowedHashtag,
│   │                            removeFollowedHashtag, mastodonGetFollowedTags, getPostThread,
│   │                            verifySyndications, getGroupsFeed, getForumsFeed (13 methods)
│   ├── AuthProvider.ts        — checkAuthStatus, login, logout, startBlueskyOauth,
│   │                            cancelBlueskyOauth, logoutBluesky, mastodonRegisterApp,
│   │                            mastodonCompleteAuth, mastodonGetSession, mastodonDisconnect,
│   │                            listLinkedAccounts, unlinkAccount, linkThreadiverseAccount,
│   │                            deleteAccount (14 methods)
│   ├── ProfileProvider.ts     — resolveProfile, fetchRemoteActor, listFollows, listFollowers,
│   │                            mastodonGetFollowing, mastodonGetTimeline,
│   │                            mastodonGetHashtagTimeline (7 methods)
│   ├── VaultProvider.ts       — listVaultPostsPaged, listVaultSources, vaultListFiles,
│   │                            vaultGetStats, getVaultStats, vaultGetFileData, vaultGetThumbnail,
│   │                            vaultUploadFilesFromPaths, vaultUploadFile, vaultDeleteFile,
│   │                            vaultDeduplicateFiles, countArchivePosts, exportVaultData (13 methods)
│   ├── PostingProvider.ts     — publishPostV2, syndicateVaultItem, searchMentions,
│   │                            searchHashtagsAutocomplete, unfurlLink, getFileSize,
│   │                            replyToPost, mastodonReply (8 methods)
│   ├── InteractionsProvider.ts — likePost, unlikePost, repostPost, unrepostPost,
│   │                              mastodonFavourite, mastodonUnfavourite, mastodonReblog,
│   │                              mastodonUnreblog, mastodonFollowHashtag,
│   │                              mastodonUnfollowHashtag (10 methods)
│   ├── MediaProvider.ts       — getMediaBlob, getMediaServerPort, resolveHlsVideo,
│   │                            cancelVideoResolve, resolveBlobUrlsBatch (5 methods)
│   ├── ChatProvider.ts        — listVaultMessages, importVaultMessages, listP2pConversations,
│   │                            sendP2pChatMessage, getOrCreateBskyConvo, sendMessage,
│   │                            sendBskyDm (7 methods)
│   ├── BrowserProvider.ts     — browserCreate, browserNavigate, browserEval, browserShowAt,
│   │                            browserHide, browserClose, browserSetBounds (7 methods)
│   ├── PeerProvider.ts        — setupIrohNode, listPeers, getMyPeerInfo, addPeer, removePeer,
│   │                            checkPeerConnectivity, requestPeerFeed, downloadPeerBlob (8 methods)
│   ├── IdentityProvider.ts    — setLocalUsername, createLocalIdentity, identityInitFullRecovery,
│   │                            identityStartRecovery, identityVerifyRecovery,
│   │                            identityFinalizeRecovery (6 methods)
│   ├── ImportProvider.ts      — importBlueskyPosts, importArchiveAuto, commitMemories,
│   │                            importArchiveMessages, debugZipContents (5 methods)
│   ├── SyncProvider.ts        — createSyncDoc, joinSyncDoc, migrateWillowPaths (3 methods)
│   ├── CollabProvider.ts      — getCollabState, createCollabDoc, applyCollabUpdate,
│   │                            snapshotCollabToItem (4 methods)
│   ├── WidgetProvider.ts      — getProfileLayout, saveProfileLayout, deleteProfileLayout,
│   │                            getWidgetData, saveWidgetData, listGuestbookEntries,
│   │                            addGuestbookEntry, deleteGuestbookEntry (8 methods)
│   └── RelayProvider.ts       — relaySyncStatus (1 method)
```

**`DataProvider` barrel interface:**
```typescript
export interface DataProvider extends
  FeedProvider,
  AuthProvider,
  ProfileProvider,
  VaultProvider,
  PostingProvider,
  InteractionsProvider,
  MediaProvider,
  ChatProvider,
  BrowserProvider,
  PeerProvider,
  IdentityProvider,
  ImportProvider,
  SyncProvider,
  CollabProvider,
  WidgetProvider,
  RelayProvider {}
```

**Steps:**
1. Create `src/providers/interfaces/` directory.
2. For each sub-interface file:
   - Copy the method signatures from `DataProvider.ts` (not their implementations — those are in `TauriDataProvider.ts`)
   - Include the parameter interface types (e.g., `GetTimelineParams`) — either import them or move them into the sub-interface file
   - Export the interface as default or named export
3. Rewrite `DataProvider.ts` as a barrel combining all sub-interfaces.
4. Update `TauriDataProvider.ts` to `implements DataProvider` (it already does — the combined interface should be compatible).
5. Run `npx tsc --noEmit` after creating each sub-interface — fix any type errors before moving to the next.
6. Do NOT change method names or signatures. This is a pure structural refactor.

### C28-2: Fix 6 `Promise<unknown>` Return Types 🔴
**Files:** `src/providers/DataProvider.ts` (or new sub-interface files)

**Problem:** These methods return `Promise<unknown>`:
- `fetchRemoteActor(params)` — should return `Promise<PeerProfile>`
- `importVaultMessages(params)` — should return `Promise<VaultMessage[]>`
- `sendP2pChatMessage(params)` — should return `Promise<void>` (fire-and-forget)
- `sendBskyDm(params)` — should return `Promise<{ convoId: string; messageId: string }>`
- `importArchiveMessages(params)` — should return `Promise<number>` (message count)
- `migrateWillowPaths()` — should return `Promise<{ migrated: number; skipped: number }>`

**Required:**
1. Check the Rust backend (`src-tauri/src/`) for each command's actual return type. Look at the `#[tauri::command]` function signatures.
2. Define the correct TypeScript return type in `types/index.ts` if it doesn't already exist.
3. Update the method signature.
4. Update `TauriDataProvider.ts` to add a type assertion matching the new return type.
5. Run `npx tsc --noEmit` after each fix.

### C28-3: Consolidate `VaultStats` / `VaultFileStats` 🟡
**Files:** `src/types/index.ts`

**Problem:** Two interfaces with confusingly similar names:
- `VaultStats` — `{ total, by_source, by_type, media_count }` (item counts)
- `VaultFileStats` — `{ total_files, total_size, by_kind, by_source }` (file counts)

Both have `by_source` but likely different shapes.

**Required:**
1. Check usage: `grep -r "VaultStats\|VaultFileStats" src/`.
2. Rename `VaultStats` → `VaultItemStats` (describes item-level counts).
3. Keep `VaultFileStats` (describes file-level file-manager stats).
4. Update all imports and usages.
5. If any component or DataProvider method uses the old name, update to the new one.
6. Run `npx tsc --noEmit`.

### C28-4: Fix `ImportProgress` Usage in Store 🔴
**Files:** `src/store/app.ts`, `src/types/index.ts`

**Problem:** `types/index.ts:318` defines a structured `ImportProgress` interface:
```typescript
interface ImportProgress {
  step: string;
  current: number;
  total: number;
  label: string;
}
```
But `store/app.ts:5` uses `importProgress: string | null` — a free-form string. The structured type is never used.

**Required:**
1. Change `store/app.ts` to use `ImportProgress | null` instead of `string | null`.
2. Update `setImportProgress` action to accept `ImportProgress | null`.
3. Find all callers of `setImportProgress` (likely in `App.tsx` and import-related screens) — `grep -r "setImportProgress" src/`.
4. Update callers to pass the structured object instead of a string.
5. If callers don't have the structured data available, create an adapter: `setImportProgress({ step: 'importing', current: 0, total: 0, label: oldString })`.
6. Run `npx tsc --noEmit`.

### C28-5: Remove Vestigial `DocTicketInfo` 🟡
**Files:** `src/types/index.ts`

**Problem:** `DocTicketInfo` at approximately line 461 appears unused. `DataProvider` uses `SyncDocResult` instead.

**Required:**
1. Run `grep -r "DocTicketInfo\b" src/` to verify zero usages.
2. If zero usages: remove the interface from `types/index.ts`.
3. Run `npx tsc --noEmit`.

## Tasks — MEDIUM Priority (only if C28-1 through C28-5 are complete)

### C28-6: Create Mock DataProvider for Testing 🟡
**Files:** New file — `src/providers/MockDataProvider.ts`

**Problem:** There is no mock DataProvider for unit testing. Every component test must mock `invoke()` from `@tauri-apps/api/core`, which couples tests to the IPC layer.

**Required:**
1. Create `src/providers/MockDataProvider.ts`:
   ```typescript
   import { type DataProvider } from './DataProvider';

   export class MockDataProvider implements DataProvider {
     // Each method returns configurable mock data
     // Use jest.fn() or vi.fn() so tests can assert calls

     async getTimeline(params) { return this._getTimeline(params); }
     _getTimeline = vi.fn<(params: GetTimelineParams) => Promise<FeedEntry[]>>()
       .mockResolvedValue([]);

     // ... one mock per method, minimum the 20 most-used methods
   }
   ```
2. Implement at minimum the most-used 20 methods (Feed + Auth + Profile + Vault + Chat).
3. Remaining methods can throw `new Error('Not implemented in mock')` or return empty defaults.
4. Export the mock instance so tests can do:
   ```typescript
   import { MockDataProvider } from '../providers/MockDataProvider';
   const mock = new MockDataProvider();
   mock._getTimeline.mockResolvedValue([mockPost]);
   render(<FeedScreen dataProvider={mock} />);
   ```
5. Add to `src/providers/index.ts` exports.
6. Run `npx tsc --noEmit`.

### C28-7: Reduce Parameter Interface Proliferation 🟡
**Files:** `src/providers/DataProvider.ts` (or new sub-interface files)

**Problem:** 36 parameter interfaces, many nearly identical:
- `GetTimelineParams: { limit: number; cursor?: string | null }`
- `GetAuthorFeedParams: { actor: string; limit: number; cursor?: string | null }`
- `GetUnifiedFeedParams: { limit: number; cursor?: string | null }`
- Etc.

**Required:**
1. Create shared parameter types:
   ```typescript
   export interface PaginationParams { limit: number; cursor?: string | null }
   export interface ActorPaginationParams extends PaginationParams { actor: string }
   export interface VaultPaginationParams extends PaginationParams { source?: string; kind?: VaultFileKind }
   ```
2. Refactor existing parameter interfaces to extend these bases where possible.
3. Remove duplicate standalone interfaces that become redundant.
4. This is optional — only do it if C28-1 through C28-5 are complete.

## Guardrails
- Do NOT modify Rust files (`src-tauri/src/`). That is Backend agent scope.
- Do NOT modify component files (`src/components/`, `src/screens/`) unless they import types you're changing. Frontend agent owns those.
- Do NOT change method names or signatures in DataProvider. This is a structural refactor, not a behavioral change.
- If a sub-interface requires a parameter type that lives in `DataProvider.ts`, move the type into the sub-interface file or into `types/index.ts`.
- `TauriDataProvider` must continue to implement `DataProvider` after the split. It currently does `implements DataProvider` — ensure this still compiles.
- Run `npx tsc --noEmit` after every structural change. Run `pnpm test -- --run` before each commit.
- Commit with semantic messages: `refactor(ipc): split DataProvider into sub-interfaces`, `fix(types): remove vestigial DocTicketInfo`, etc.

## Verification
1. `npx tsc --noEmit` — zero errors
2. `pnpm test -- --run` — all 281+ tests pass
3. `TauriDataProvider` compiles with `implements DataProvider`
4. All 6 `Promise<unknown>` methods now have concrete return types
5. `DocTicketInfo` is removed if unused
6. `VaultStats` renamed to `VaultItemStats` (or equivalent disambiguation)
7. `MockDataProvider` exists and can be instantiated
