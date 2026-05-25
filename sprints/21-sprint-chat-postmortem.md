# Sprint 21 Post-Mortem — Matrix Chat Implementation

## What Was Built

### Sprint 21a — Backend (Mini-Matrix Engine)
A lightweight, custom Matrix Client-Server (C-S) API surface was implemented directly inside the existing Axum backend. This is **not** a full homeserver, but it implements the exact endpoints that `matrix-js-sdk` needs to function.

**New Files:**
- `migrations/011_matrix.sql` — PostgreSQL schema for `matrix_events`, `matrix_room_members`, and `matrix_sync_tokens`.
- `src/db/matrix.rs` — DB operations for room creation, event insertion, membership tracking, timeline fetching, and user room listing.
- `src/api/matrix.rs` — All Matrix C-S API handlers:
  - `/.well-known/matrix/client` (homeserver discovery)
  - `POST /_matrix/client/v3/login` (JWT bridge via `org.matrix.login.jwt`)
  - `GET /_matrix/client/v3/account/whoami`
  - `POST /_matrix/client/v3/createRoom`
  - `POST /_matrix/client/v3/rooms/{id}/join`
  - `POST /_matrix/client/v3/rooms/{id}/invite`
  - `GET /_matrix/client/v3/rooms/{id}/messages`
  - `PUT /_matrix/client/v3/rooms/{id}/send/{type}/{txnId}`
  - `GET /_matrix/client/v3/sync` (long-polling timeline sync)

**Modified Files:**
- `src/db/mod.rs` — Registered `matrix` module and migration 011.
- `src/api/mod.rs` — Registered `matrix` module and added the well-known route.
- `src/main.rs` — Nested the Matrix router under `/_matrix` path alongside existing API routes.

**Verification:** `cargo build` passed, 14/14 existing tests passed, zero new warnings.

### Sprint 21b — Frontend (Matrix Chat UI)
The official `matrix-js-sdk` (v41.6.0-rc.0) was integrated into the React frontend, replacing the chat placeholder in `SocialPanel.tsx` with a fully functional chat interface.

**New Files:**
- `src/utils/matrix.ts` — Singleton SDK client manager: `getMatrixClient()`, `getSyncedRooms()`, `getRoomName()`, `getMessagesForRoom()`, `disposeMatrixClient()`.
- `src/screens/ChatScreen.tsx` — Full-screen two-pane chat: room list sidebar (left) + message pane with composer (right).
- `.env.development` — `VITE_API_URL=http://localhost:8080` for dev server.
- `src/vite-env.d.ts` — Type declarations for `import.meta.env`.

**Modified Files:**
- `package.json` & `package-lock.json` — Added `matrix-js-sdk` dependency.
- `src/components/SocialPanel.tsx` — Replaced hardcoded chat placeholder with:
  - Live room list view
  - Active chat view with message history and text input
  - Back button (←) to return to room list
  - Expand button (⛶) to open full-screen chat tab
  - Clicking a friend in `FRIENDS` tab auto-creates a DM room and switches to chat
- `src/components/TabBar.tsx` — Added `Chat` to `TabName` union and icons.
- `src/App.tsx` — Added `expandChat` handler, passed `onExpandChat` to `FeedScreen`, added `Chat` tab rendering, calls `disposeMatrixClient()` on logout.
- `src/screens/FeedScreen.tsx` — Added optional `onExpandChat` prop propagation.
- `src/components/FeedLayout.tsx` — Added optional `onExpandChat` prop propagation.
- `src/styles.css` — Added chat-specific styles using theme variables.

**Verification:** `npm run build` passed, TypeScript compiles cleanly.

---

## Key Decisions

1. **Custom Mini-Matrix vs. Full Homeserver:** We chose to build a custom C-S API surface inside Axum rather than deploying Synapse/Conduit as a separate service. This decision was driven by the need for deep integration with Bytescape's existing JWT auth and user database, and to avoid the massive operational complexity of running a separate Matrix homeserver.
2. **JWT Auth Bridge:** Our existing Bytescape JWT tokens are reused as Matrix access tokens via the `org.matrix.login.jwt` custom login type. This means users do not need a separate Matrix login; the auth is completely transparent.
3. **No E2EE in V1:** The `matrix-js-sdk` is initialized without the Rust crypto WASM backend. This means rooms are unencrypted for V1. Adding E2EE (`initRustCrypto()`) is a future sprint.
4. **Timestamp-based Sync Tokens:** For MVP, the `since` parameter in `/sync` is a simple millisecond timestamp. This is simpler than an opaque event stream cursor but is sufficient for basic functionality.

---

## What Is NOT Working Yet

- **End-to-End Encryption (E2EE):** Not implemented. Messages are plaintext in the database and on the wire.
- **Matrix Server-to-Server (S2S) Federation:** The backend cannot yet talk to other Matrix homeservers (e.g., `matrix.org`). This is the critical next step to make Bytescape chat truly part of the wider Matrix ecosystem.
- **Group chat creation UI:** Only DMs are supported. There is no UI to create named group rooms.
- **Reactions, read receipts, typing indicators:** Not implemented.
- **File uploads / media sharing in chat:** Text only.
- **Push notifications for new messages:** Not implemented.

---

## Phase D Q&A

Please answer the following three questions:

1. **What did you think of the result?**
   - Does the compact sidebar chat + full-screen Chat tab match your vision?
   - Was the "click a friend → start DM" flow intuitive?
   - Any issues during testing?

2. **What should we change about the process?**
   - Was the Mini-Matrix approach described clearly enough before we started?
   - Should we have done a smaller proof-of-concept first, or was the full sprint scope appropriate?

3. **What should the next sprint focus on?**
   - **Option A: Matrix S2S Federation** — Make our server talk to other Matrix homeservers so you can chat with `@user:matrix.org`.
   - **Option B: Chat Polish** — Add message reactions, read receipts, typing indicators, and group room creation.
   - **Option C: E2EE** — Add the Rust crypto WASM to `matrix-js-sdk` for end-to-end encrypted rooms.
   - **Option D: Return to existing roadmap** — Fix media gallery, subscription interaction, post composer, etc.
   - Or propose something else entirely.

---

## Feedback Document

Please test the following features and mark them as **Working [W]**, **Partially Working [P]**, or **Not Working [N]**.

**New Features (Sprint 21):**

| # | Feature | [W] [P] [N] | Notes |
|---|---|---|---|
| 93 | `/.well-known/matrix/client` returns correct JSON | [ ] [ ] [ ] | |
| 94 | Matrix login with Bytescape JWT works | [ ] [ ] [ ] | `org.matrix.login.jwt` |
| 95 | Whoami shows correct MXID | [ ] [ ] [ ] | e.g., `@alice:bytescape.social` |
| 96 | Create DM room from friend click | [ ] [ ] [ ] | Click friend → chat opens |
| 97 | Send text message in sidebar chat | [ ] [ ] [ ] | Type + Enter |
| 98 | Receive text message in sidebar chat | [ ] [ ] [ ] | Two browsers / incognito |
| 99 | Expand button opens full-screen Chat tab | [ ] [ ] [ ] | ⛶ icon |
| 100 | Full-screen Chat tab shows room list + messages | [ ] [ ] [ ] | 2-pane layout |
| 101 | Back button returns to room list | [ ] [ ] [ ] | ← in sidebar |
| 102 | Logout disposes Matrix client cleanly | [ ] [ ] [ ] | No sync errors in console |

Add your notes, checkmarks, and any bug observations directly below this line in the `sprints/user-feedback.md` file.

(End of file)
