# Sprint v29: Identity-First Architecture — Frontend Track

## Objective

Update the TypeScript types, IPC layer, store layer, and frontend UI to support the identity-first architecture. Replace per-platform source filters with content-kind filter chips. Replace the multi-account "Connected Accounts" settings UI with an identity-first model: subscriptions, write accounts, and imported history. The Backend agent is restructuring the Rust side in parallel — coordinate on type contracts.

**Full architecture doc:** `docs/tech_spec/identity-first-architecture.md` — read this first.

## Pre-Conditions
- ✅ Sprint v28 is complete: `App.css` theme extraction to `styles/`, ChatComposer + ConnectedAccounts component extraction, dead `wouter` removal, type consolidation
- ✅ DataProvider split into 15 sub-interfaces (in `src/providers/interfaces/`)
- ✅ `Promise<unknown>` return types fixed, `ImportProgress` store fixed, `MockDataProvider` exists
- ✅ Backend agent is working on Sprint v29 backend tasks in parallel — wait for Source enum consolidation before starting tasks that depend on it

## Key Files Map

| File | Role | Action |
|------|------|--------|
| `src/types/index.ts` | All TypeScript types | **Add** ContentSource, ApContentKind, Subscription, MigrationResult (mirror Rust structs) |
| `src/providers/interfaces/` | New SubscriptionProvider | **Add** subscription management methods |
| `src/providers/interfaces/FeedProvider.ts` | Feed methods | **Update** getUnifiedFeed params for content-kind filtering |
| `src/providers/TauriDataProvider.ts` | IPC implementations | **Add** new invoke() calls for subscription commands |
| `src/store/index.ts` | Store barrel | **Add** subscription store export |
| `src/screens/SettingsScreen.tsx` | Settings UI | **Rewrite** Connected Accounts → Identity + Subscriptions + History |
| `src/screens/FeedScreen.tsx` | Feed with filter toolbar | **Replace** source dropdown → content-kind chips |
| `src/components/FeedEntryCard.tsx` | Feed card | **Add** community badge, ap_kind display |
| `src/components/SourceBadge.tsx` | Source indicator | **Update** for new 5-variant Source enum |
| `src/components/` (new) | Subscription UI | **Create** SubscriptionList, AddSubscription |
| `src/utils/platform.ts` | Platform abbreviations | **Update** for new Source enum |

## Tasks — Priority 1: Types & Data

### F29-1: Add New TypeScript Types 🔴
**File:** `src/types/index.ts`

Add these types (mirroring the Rust structs the Backend agent creates in B29-2):

```typescript
export type ApContentKind =
  | 'Microblog'
  | 'ForumPost'
  | 'ForumComment'
  | 'Photo'
  | 'Video'
  | 'Event';

export interface ContentSource {
  protocol: string;        // 'activitypub' | 'bluesky' | 'rss' | 'bytescape' | 'archive'
  domain: string;          // 'mastodon.social', 'lemmy.ml'
  ap_kind: ApContentKind | null;
  community: string | null; // '!rust@lemmy.ml'
}

export interface Subscription {
  id: string;
  address: string;         // '@user@domain', '!community@domain', URL
  resolved_url: string;    // actor URL (resolved via WebFinger)
  protocol: string;        // 'activitypub' | 'bluesky' | 'rss'
  label: string | null;    // user-chosen display name
  ap_kind: ApContentKind | null;
  subscribed_at: number;
  last_fetched_at: number;
  last_cursor: string | null;
  active: boolean;
}

export interface MigrationResult {
  posts_imported: number;
  follows_migrated: number;
  subscriptions_created: number;
  identity_linked: boolean;
  imported_identities: string[];
}

export interface MigrationRecord {
  platform: string;
  instance: string;
  username: string;
  post_count: number;
  follow_count: number;
  imported_at: number;
  identity_linked: boolean;
}
```

**Update `Source` type** to match the Backend agent's new 5-variant enum:
```typescript
export type Source = 'bytescape' | 'activitypub' | 'bluesky' | 'rss' | 'archive';
```
Wait for Backend to commit their Source enum consolidation first (`connectors/mod.rs`), then update this.

**Add optional field to `BytescapeItem` and `FeedEntry`:**
```typescript
content_source?: ContentSource | null;
```

**Add optional field to `LinkedAccount`:**
```typescript
write_capable?: boolean;
archived?: boolean;
```

Verification: `npx tsc --noEmit` must pass.

### F29-2: Add Subscription Management to DataProvider 🔴
**Files:** New `src/providers/interfaces/SubscriptionProvider.ts`, update `src/providers/DataProvider.ts`, `src/providers/TauriDataProvider.ts`, `src/providers/MockDataProvider.ts`

**Steps:**
1. Create `src/providers/interfaces/SubscriptionProvider.ts`:
   ```typescript
   export interface SubscriptionProvider {
     addSubscription(address: string, label?: string | null): Promise<Subscription>;
     removeSubscription(id: string): Promise<void>;
     listSubscriptions(): Promise<Subscription[]>;
     refreshSubscription(id: string): Promise<Subscription>;
     migrateFromPlatform(platform: string, instance: string, authToken?: string | null): Promise<MigrationResult>;
   }
   ```
2. Add `SubscriptionProvider` to the `DataProvider` barrel in `DataProvider.ts`
3. Add implementations in `TauriDataProvider.ts` — each calls the corresponding Tauri command (`add_subscription`, `remove_subscription`, `list_subscriptions`, `refresh_subscription`, `migrate_from_platform`). If Backend hasn't registered the commands yet, wrap in try/catch with descriptive errors:
   ```typescript
   async addSubscription(address: string, label?: string | null) {
     try {
       return await invoke<Subscription>('add_subscription', { address, label });
     } catch (e) {
       throw new Error(`add_subscription not yet available: ${e}`);
     }
   }
   ```
4. Add mock methods to `MockDataProvider.ts`
5. Run `npx tsc --noEmit`

### F29-3: Update Feed Provider for Content-Kind Filters 🔴
**Files:** `src/providers/interfaces/FeedProvider.ts`

Add `kind_filter` to `GetTimelineUnifiedParams`:
```typescript
export interface GetTimelineUnifiedParams {
  // ... existing fields ...
  kindFilter?: ApContentKind | null;
  sourceFilter?: 'activitypub' | 'bluesky' | 'rss' | 'archive' | null;
}
```

This is additive — keep existing fields. The Backend agent will add the matching Rust parameter. Client-side filtering works immediately if Backend doesn't support it yet: filter `FeedPage.items` by `item.content_source.ap_kind`.

## Tasks — Priority 2: Frontend UI

### F29-4: Replace Source Filter with Content-Kind Chips 🔴
**Files:** `src/screens/FeedScreen.tsx`, `src/screens/FeedScreen.css`

Replace the per-platform source dropdown with content-kind chips.

**New filter toolbar:**
- **Primary row:** Content-kind chips
  ```
  🌐 All · 📝 Posts · 📋 Forums · 📸 Photos · 🎬 Videos · 📰 Articles
  ```
  Combinable — multiple can be active.
- **Secondary row (collapsed by default):** Source chips
  ```
  🌐 All Sources · ActivityPub · Bluesky · Archives · RSS
  ```
- Community indicator: when viewing a specific community, show `!community@domain` as active chip.

**Implementation:**
1. Create `KIND_CHIPS` constant mapping `ApContentKind | null` to label + emoji
2. Replace the old platform source dropdown component
3. Wire `kindFilter` state → `useUnifiedFeed` params
4. Client-side filter `FeedPage.items` by `content_source.ap_kind` if Backend doesn't support server-side
5. Keep existing media lens buttons for backward compat during transition

### F29-5: Rewrite Settings — Identity + Subscriptions + History 🔴
**Files:** `src/screens/SettingsScreen.tsx`, new sub-components

Replace the "Connected Accounts" section with four sections:

```
SECTION 1: YOUR IDENTITY
  ✨ @username (your Bytescape AP actor)
  web_did if set

SECTION 2: SUBSCRIPTIONS
  📝 @friend@mastodon.social        [Posts]   [Unsubscribe]
  📋 !rust@lemmy.ml                 [Forum]   [Unsubscribe]
  📸 @photographer@pixelfed.social  [Photos]  [Unsubscribe]
  [+ Add Subscription] → text input

SECTION 3: LINKED WRITE ACCOUNTS (optional)
  🦋 @alice.bsky.social    [for Bluesky posting] [Disconnect]
  (only show write_capable=true, archived=false)

SECTION 4: IMPORTED HISTORY
  📦 @alice@mastodon.social    [May 2026, 1,247 posts]
  📦 @alice@lemmy.ml           [May 2026, 53 posts]
  [+ Import from Platform] → platform picker → instance → credentials
```

**Components to create:**
1. `src/components/settings/IdentitySection.tsx` — current AP actor, web_did
2. `src/components/settings/SubscriptionList.tsx` — list with unsubscribe buttons
3. `src/components/settings/AddSubscription.tsx` — text input + format validation
4. `src/components/settings/WriteAccounts.tsx` — write-capable linked accounts
5. `src/components/settings/ImportHistory.tsx` — archived accounts + import button
6. `src/components/settings/MigratePlatform.tsx` — migration wizard

**Steps:**
1. Create each component one at a time, verify `npx tsc --noEmit` after each
2. Import `Subscription`, `LinkedAccount`, `MigrationResult` from types
3. Call DataProvider methods: `addSubscription`, `removeSubscription`, `listSubscriptions`, `listLinkedAccounts`, `migrateFromPlatform`
4. Wire into `SettingsScreen.tsx` — replace Connected Accounts section entirely
5. Use existing `ConnectedAccounts` sub-component (extracted in v28) as-is for write accounts section

### F29-6: Add Community Badge + ap_kind to Feed Cards 🔴
**Files:** `src/components/FeedEntryCard.tsx`, `src/components/SourceBadge.tsx`

**When `entry.content_source` is set:**
1. Render a community badge beneath author info when `content_source.community` is populated:
   ```
   !community@domain
   ```
   Pill-shaped, muted background, small text.
2. Render ap_kind indicator when `content_source.protocol === 'activitypub'`:
   - `ForumPost` → 📋
   - `ForumComment` → 💬
   - `Photo` → 📸
   - `Video` → 🎬
   - `Microblog` → no indicator (default)

**Update SourceBadge:**
- Map 5 Source values with icons:
  - `'bytescape'` → ✨ Bytescape
  - `'activitypub'` → 🌐 Fediverse (with domain tooltip from `content_source.domain`)
  - `'bluesky'` → 🦋 Bluesky
  - `'rss'` → 📡 RSS
  - `'archive'` → 📦 Archive

### F29-7: Create Subscription Store 🔴
**File:** New `src/store/subscription.ts`, update `src/store/index.ts`

```typescript
import { create } from 'zustand';
import type { Subscription } from '../types';

interface SubscriptionState {
  subscriptions: Subscription[];
  loading: boolean;
  error: string | null;

  fetchSubscriptions: (dataProvider: any) => Promise<void>;
  addSubscription: (dataProvider: any, address: string, label?: string | null) => Promise<void>;
  removeSubscription: (dataProvider: any, id: string) => Promise<void>;
  refreshSubscription: (dataProvider: any, id: string) => Promise<void>;
}

export const useSubscriptionStore = create<SubscriptionState>((set, get) => ({
  subscriptions: [],
  loading: false,
  error: null,

  fetchSubscriptions: async (dp) => {
    set({ loading: true });
    try {
      const subs = await dp.listSubscriptions();
      set({ subscriptions: subs, loading: false });
    } catch (e) {
      set({ error: String(e), loading: false });
    }
  },

  addSubscription: async (dp, address, label) => {
    const sub = await dp.addSubscription(address, label);
    set((s) => ({ subscriptions: [...s.subscriptions, sub] }));
  },

  removeSubscription: async (dp, id) => {
    await dp.removeSubscription(id);
    set((s) => ({ subscriptions: s.subscriptions.filter((sub) => sub.id !== id) }));
  },

  refreshSubscription: async (dp, id) => {
    const sub = await dp.refreshSubscription(id);
    set((s) => ({
      subscriptions: s.subscriptions.map((e) => e.id === id ? sub : e),
    }));
  },
}));
```

**Export from `src/store/index.ts`:**
```typescript
export { useSubscriptionStore } from './subscription';
```

### F29-8: Update Platform Utilities 🔴
**File:** `src/utils/platform.ts`

**Update to match new 5-variant Source enum:**
```typescript
const SOURCE_MAP: Record<string, { abbrev: string; emoji: string; label: string }> = {
  bytescape:   { abbrev: 'Byt',  emoji: '✨', label: 'Bytescape' },
  activitypub: { abbrev: 'AP',   emoji: '🌐', label: 'Fediverse' },
  bluesky:     { abbrev: 'Bsk',  emoji: '🦋', label: 'Bluesky' },
  rss:         { abbrev: 'RSS',  emoji: '📡', label: 'RSS' },
  archive:     { abbrev: 'Arch', emoji: '📦', label: 'Archive' },
};
```

Add backward compatibility: old source strings (`mastodon`, `lemmy`, `mbin`, `piefed`) → return `activitypub` defaults. Old archive strings (`facebook`, `instagram`, `google`, `twitter`) → return `archive` defaults.

## Tasks — Priority 3: Polish (only after F29-1 through F29-8)

### F29-9: Update Feed Right Panel for Subscriptions
**Files:** `src/components/FeedRightPanel.tsx`, `src/components/FriendsPanel.tsx`

- Show subscription sources grouped by ap_kind
- Show recent activity per subscription
- Quick-add subscription shortcut

### F29-10: Update Sidebar Navigation
**Files:** `src/components/Sidebar.tsx`

- Remove per-platform nav items (old Mastodon/Lemmy/PieFed tabs if any exist)
- Add "Subscriptions" nav item that opens the subscriptions settings section

### F29-11: Add Migration Progress UI
**Files:** `src/screens/ImportScreen.tsx` or new components

When `migrateFromPlatform` is called through `App.tsx`:
1. Show step progress: "Fetching posts..." → "Importing..." → "Creating subscriptions..." → "Linking identity..."
2. Show result: posts imported, follows migrated, identity linked
3. Offer to navigate to subscriptions view

## Guardrails
- Do NOT modify Rust files. That is Backend agent scope.
- Wait for Backend agent to commit Source enum consolidation before updating Source-related types and utilities. Use the existing Source type until then.
- If a Tauri command is not yet registered by Backend, implement DataProvider methods as stubs with try/catch — they compile but return friendly errors.
- All new components follow existing patterns: CSS custom properties, theme compatibility.
- The `ContentSource`, `ApContentKind`, `Subscription`, and `MigrationResult` types must match the Rust structs exactly. Check Backend agent's commit output.
- `TauriDataProvider` must continue to `implements DataProvider`.
- Run `npx tsc --noEmit` after every file change. Run `pnpm test -- --run` before each commit.
- Commit with semantic messages: `feat(types): add ContentSource, Subscription, MigrationResult`, `feat(ui): content-kind filter chips replace source dropdown`, `feat(settings): subscription management UI`, etc.

## Verification
1. `npx tsc --noEmit` — zero errors
2. `pnpm test -- --run` — all tests pass
3. `ContentSource`, `ApContentKind`, `Subscription`, `MigrationResult` types in `types/index.ts`
4. `SubscriptionProvider` interface in `interfaces/` with 5 methods
5. Feed filter shows content-kind chips instead of platform dropdown
6. Settings shows Identity + Subscriptions + Write Accounts + Imported History sections
7. `SourceBadge` and `platform.ts` work with new 5-variant Source enum
8. `useSubscriptionStore` exported from store barrel
