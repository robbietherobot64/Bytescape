# Sprint 21c — Bluesky Reaction CID (Frontend Hotfix)

## What Was Fixed

**Root cause**: Sprint 21a added `cid` to `FeedPost` on the **backend**, and `post_reaction` started accepting `cid`. But Sprint 21b (frontend) forgot to:
1. Add `cid` to the TypeScript `FeedPost` interface
2. Send `cid` in the reaction request body

As a result, clicking ❤️ on a Bluesky post always sent `"cid": null` (or omitted it), and `like_post()` on the backend received an empty string as `post_cid`. Bluesky's `com.atproto.repo.createRecord` rejects the like when the `cid` doesn't match the post URI.

## Changes Made

| File | Change |
|------|--------|
| `bytescape-frontend/src/utils/api.ts` | Added `cid?: string` to `FeedPost` interface (line 78) |
| `bytescape-frontend/src/components/PostCard.tsx` | Both reaction request bodies now include `cid: post.cid` (lines 78, 95) |

## Verification
- `npx tsc --noEmit` ✅

## Files Changed
- `bytescape-frontend/src/utils/api.ts` (1 line)
- `bytescape-frontend/src/components/PostCard.tsx` (2 lines — both request bodies)

## Notes
- This is a frontend-only hotfix (Sprint 21c, part of the 21-series)
- The backend already correctly sends `cid` in `normalize_bluesky_post`; no backend changes needed
- Mastodon/Lemmy reactions unaffected (they don't use `cid`)
