# Implementation Plan

Fix four critical backend bugs blocking OAuth signup and feed experience.

## Mastodon OAuth port fix

- [ ] Fix frontend_url default from 5173 to 1420 in config.rs
- [ ] Verify redirect URL construction in api/oauth.rs for Mastodon callback

## Bluesky OAuth signup fix

- [ ] Investigate Bluesky OAuth authorize flow in api/oauth.rs and oauth/bluesky.rs
- [ ] Verify PAR, DPoP, code_challenge, and redirect_uri construction
- [ ] Test Bluesky OAuth signup end-to-end

## Interest bootstrap hashtag fix

- [ ] Remove delete_bootstrap_subscriptions call in api/subscriptions.rs
- [ ] Change bootstrap to UPSERT so it doesn't wipe Mastodon hashtags

## Media upload fix

- [ ] Investigate POST /api/media/upload — check handler, storage, error logging
- [ ] Fix any issues found with file storage or multipart handling