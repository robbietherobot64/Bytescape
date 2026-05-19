# Threadiverse Architecture Plan

This document outlines the execution plan for the Backend (Track A) and Frontend (Track B) agents to implement the Threadiverse sprint (Lemmy, mbin, PieFed).

## 1. Schema Extensions (Backend & Frontend)
**Backend:**
- Update `BytescapeItem` in `src-tauri/src/db.rs` to include `community_id`, `community_name`, `upvote_count`, and `downvote_count`.
- Update `FeedEntry` mapping logic.

**Frontend:**
- Update `src/types/index.ts` to include:
  - `upvote_count?: number`
  - `downvote_count?: number`
  - `community_id?: string`
  - `community_name?: string`
  - `thread_children?: FeedEntry[]` for nested replies.
- Update `FeedCard` and `ThreadReplies` components to support rendering nested `thread_children` (up to a reasonable depth, e.g., 5 levels before a "Show more" link).
- Add upvote/downvote buttons in `EngagementBar` for Threadiverse content.

## 2. Authentication Layer (Backend)
- Add new variants to the `LinkedAccount` protocol enum: `lemmy`, `mbin`, `piefed`.
- Implement new authentication flows:
  - **Lemmy**: JWT flow (`POST /api/v3/user/login`). Store the JWT in the encrypted keychain.
  - **mbin**: OAuth2 flow. Similar to Mastodon, but points to mbin endpoints.
  - **PieFed**: Custom login flow (`POST /api/alpha/user/login`).
- Note: Pixelfed can reuse the Mastodon connector. PeerTube integration is deferred to a future video-specific sprint.

## 3. Modular Backend Architecture (Backend)
- `src-tauri/src/commands/import.rs` is currently a monolithic file. **Do not add Threadiverse commands to this file.**
- Create a new module: `src-tauri/src/commands/threadiverse.rs`.
- Implement `link_lemmy_account`, `link_mbin_account`, `fetch_lemmy_feed`, etc. inside this new module.
- Expose these commands via `src-tauri/src/lib.rs`.

## 4. Frontend Data Provider Strategy (Frontend)
- `DataProvider.ts` is currently monolithic. Create a new directory structure `src/providers/` if it does not exist, or at minimum create `src/providers/ThreadiverseProvider.ts` to encapsulate all Threadiverse-specific Tauri invokes (`fetch_lemmy_feed`, etc.).
- The `useUnifiedFeed` hook should consume the `ThreadiverseProvider` transparently when assembling the "All" and "Groups" tabs.
- Ensure the "Groups" tab (defined in §6.2.2 of the Technical Spec) is wired up to query subscribed communities from linked Threadiverse accounts.

## Execution Order
1. **Backend Agent**: Implement schema changes, create `commands/threadiverse.rs`, and implement Lemmy authentication + feed fetching.
2. **Frontend Agent**: Update `types/index.ts`, update `EngagementBar` and `FeedCard` for nested replies, create `ThreadiverseProvider.ts`, and wire the "Groups" tab.
3. **Backend Agent**: Follow up with mbin and PieFed connectors.
