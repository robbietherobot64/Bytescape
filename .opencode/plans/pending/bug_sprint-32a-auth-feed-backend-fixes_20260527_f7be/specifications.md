# Specifications

Fix backend bugs: Mastodon OAuth port redirect, Bluesky OAuth signup, interest bootstrap wiping Mastodon hashtags, and media upload endpoint.

## Functional Requirements

- FRONTEND_URL env var defaults to port 1420
- Mastodon OAuth flow uses correct redirect URLs throughout
- Bluesky OAuth uses PAR + DPoP correctly
- Interest bootstrap merges rather than replacing subscriptions
- Media upload stores files and returns valid URLs

## Non-Functional Requirements

- No regressions to existing OAuth flows
- No regressions to subscription CRUD
- cargo clippy passes without warnings

## Acceptance Criteria

- Mastodon OAuth redirects user to frontend at port 1420, not 8080
- Bluesky OAuth signup completes without error
- Interest bootstrap no longer deletes Mastodon-imported hashtag subscriptions
- Media upload returns valid URL and stores file

## Out of Scope

- Frontend changes (LoginFlow, PostCard, ComposerModal)
- Widget grid or events system
- AP delivery or chat system