# Sprint 21d — Bluesky Unlike Fix / Sprint 21e — Profile Linking Fixes

## Sprint 21d: Bluesky Unlike Fix

**Target**: `bytescape-server/src/api/feed.rs`

**Root Cause**: `perform_platform_react` tried to store the like `rkey` in `reactions.metadata` via `update_metadata(...)` **before** the DB row existed. Since `update_metadata` is `UPDATE reactions SET ... WHERE ...`, zero rows were affected. Then `post_reaction` called `upsert(...)` which only sets `emoji`, not `metadata`. Result: the reaction row exists but `metadata = '{}'` — no `bluesky_like_rkey` stored.

When toggling off, `perform_platform_unreact` found the row but `reaction.metadata["bluesky_like_rkey"]` was `None`, so `delete_like` was never called.

**Fix**: Change `perform_platform_react` to return `Option<String>` (the Bluesky rkey) instead of `()`. Move the metadata update to `post_reaction`, **after** the `upsert`.

## Sprint 21e: Future Profile Linking Fixes (pending)

**Target**: `bytescape-frontend/src/components/OAuthCallback.tsx`, `bytescape-frontend/src/screens/AccountsScreen.tsx`

These are unrelated to the unlike bug — will be handled in a separate sprint after user confirmation.
