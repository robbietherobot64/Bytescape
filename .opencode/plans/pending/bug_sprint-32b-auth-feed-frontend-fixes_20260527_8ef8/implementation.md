# Implementation Plan

Fix frontend gaps in login, feed interaction, and composer.

## Google OAuth login button

- [ ] Add Google OAuth phase and button to LoginFlow.tsx
- [ ] Implement handleGoogleAuth using POST /api/auth/google

## Comment thread expansion for all platforms

- [ ] Remove isLemmy gate from handleExpand in PostCard.tsx
- [ ] Add fetchComments for Bluesky/Mastodon posts
- [ ] Render comments section for all platforms when expanded

## Reshare/boost and quote share

- [ ] Add handleReshare to PostCard.tsx calling POST /api/posts/repost
- [ ] Add quote share button dispatching bytescape:quotePost event

## Move post button to header

- [ ] Replace FeedColumn header text with POST button
- [ ] Remove FAB button from FeedScreen.tsx, add event listener
- [ ] Add .post-action-btn CSS styling

## Media upload error handling

- [ ] Add explicit error handling to ComposerModal media upload