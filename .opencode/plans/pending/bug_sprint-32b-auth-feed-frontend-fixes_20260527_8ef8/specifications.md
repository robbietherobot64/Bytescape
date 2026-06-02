# Specifications

Fix frontend gaps: Google OAuth button, comment/reply expansion for all platforms, reshare/boost/quote share, post button relocation, and media upload error handling.

## Functional Requirements

- Google OAuth sign-in via POST /api/auth/google
- Comment threads expand on click for Bluesky, Mastodon, and Lemmy posts
- Reshare calls Bluesky repost or Mastodon reblog
- Quote share embeds original post in composer
- POST button at top-left of feed header replaces old header text
- Media upload shows error feedback

## Non-Functional Requirements

- No breaking changes to existing login flow
- CSS maintains existing theme system
- TypeScript compiles cleanly

## Acceptance Criteria

- Google OAuth button visible in login flow and functional
- Reply/comment threads expand for Bluesky and Mastodon posts
- Reshare button reposts to source platform
- Quote share button opens composer with post embedded
- Post button visible at top-left of feed, FAB removed
- Media upload shows error on failure instead of silent
- tsc --noEmit passes without errors

## Out of Scope

- Backend OAuth fixes (Sprint 32a)
- Widget grid or events system
- Google Takeout import redesign