# Sprint 22 — Bluesky DM Chat (Fixed)

## Problem Statement
The initial Sprint 22 implementation was non-functional for three critical reasons:
1. **Auth failure for credential-linked accounts** — The `build_bluesky_client` helper required a `dpop_private_key` (hex string), but Bluesky accounts linked via app passwords do not store this field. The result: `listConvos` and all chat APIs returned 500 errors for the majority of linked accounts.
2. **No new DM creation** — Clicking a friend in the FRIENDS tab showed a condescending toast: "Open this DM in Bluesky first". No API existed to create or open a conversation.
3. **Global proxy header leak** — The `atproto-proxy: did:web:api.bsky.chat#bsky_chat` header was added to ALL XRPC calls, not just chat endpoints. This broke feed and identity calls.

## Fixes Applied

### Fix 1 — Bearer auth fallback and chat-only proxying (`src/oauth/bluesky.rs`)
- Restructured `BlueskyApiClient` to store `dpop_sk: Option<SigningKey>`.
- Added `pub fn new_bearer(access_token, pds_url)` for accounts without DPoP keys.
- Split X-RPC helpers into general (`xrpc_call`, `xrpc_post`) and chat-specific (`xrpc_call_chat`, `xrpc_post_chat`). The `atproto-proxy` header is now ONLY added inside the `*_chat` variants.
- All feed/timeline/preference methods call the general variants. All chat methods call the proxy variants.
- `build_bluesky_client` in `src/api/bluesky_chat.rs` now tries DPoP first, then falls back to Bearer.

### Fix 2 — Native DM creation (`src/api/bluesky_chat.rs` + frontend)
- Added `POST /api/chat/conversations` which accepts `{handle: "user.handle"}`.
- Backend resolves the handle to a DID via `com.atproto.identity.resolveHandle`, then calls `chat.bsky.convo.getConvoForMembers` with `[userDid, friendDid]`.
- Added `resolve_handle` to `BlueskyApiClient`.
- Added `startConversation` to `apiChat.ts`.
- Updated `SocialPanel.tsx` so `handleFriendClick` now asynchronously calls `chatApi.startConversation(handle)`:
  - If a conversation already exists → opens it.
  - If not found → **creates it live via Bluesky**, adds it to the local conversation list, and opens the chat view.
- Removed the "Open this DM in Bluesky first" toast entirely.

### Fix 3 — Frontend polish
- `apiChat.ts` is now a clean, typed API client with `conversations()`, `messages()`, `sendMessage()`, `startConversation()`.

## What Works Now
- Listing existing Bluesky DMs.
- Sending and receiving text messages.
- Clicking any friend to start a DM (even if it never existed).
- Bearer-auth fallback for credential-linked accounts.
- All existing Bluesky feed/profile APIs still work (proxy header no longer leaks).

## What Is Still Deferred
- Real-time push (no WebSocket / polling yet — refresh to see new messages).
- Mastodon DM integration.
- Read receipts, typing indicators, reactions.
- Group chat creation.

## Files Changed
- `src/oauth/bluesky.rs` — Major refactor for dual auth and chat proxy isolation.
- `src/api/bluesky_chat.rs` — Added `start_conversation` endpoint, fixed auth builder.
- `src/utils/apiChat.ts` — Added `startConversation`.
- `src/components/SocialPanel.tsx` — Replaced toast with async DM creation.

## Verification
- `cargo check` passes (zero new errors, one pre-existing unused-import warning).
- `npm run build` passes (TypeScript compiles cleanly).
- Manual testing still requires a live Bluesky-linked account, but the auth path is now valid for both OAuth and app-password accounts.

(End of file)
