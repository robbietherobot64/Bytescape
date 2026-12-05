# Status

**Snapshot: 2026-11-21.** The living source is [STATUS.md](../STATUS.md);
this page is a short public summary.

## Live

- Sign-in: Bluesky (OAuth), Mastodon/fediverse accounts, and invite-gated
  native accounts. AT Protocol repositories for every account.
- ActivityPub federation: accounts are AP actors (actor documents, webfinger,
  shared inbox); Mastodon follow requests, likes, comments, and reposts work
  end to end.
- Home feed blending follows, topic feeds, and hashtags — one derived index
  covering Bluesky and fediverse posts, each labeled with its source.
- Likes, emoji reactions, reposts, comments, and follows (including
  cross-protocol ones).
- Facebook, Instagram, and Threads archive import (Instagram fully verified).
- Custom profile widgets, themes, the profile wall, stories, and the Vault
  media browser.
- Direct messages and group chat.
- Events — create, browse, RSVP, and comment — including the standalone
  Events site.

## In progress

- Public-alpha hardening (in progress): SSRF guard, body/upload limits, the
  CORS allowlist (`cors_allowed_origins` in `config.rs`), secret/invite hygiene,
  graceful shutdown, and worker supervision.
- Classifieds: live in beta (data model, API, feed-style browsing, map view, comments);
  fee checkout and broader federation remain.
- Broader federation coverage (Update/Delete/Flag handling).
- Automated UI and browser test coverage.

## Next

- Moderation: reports, labels, queues, and appeals.
- Groups, once their ship gates are met.
- Dead-code cleanup and security-stub removal (`rss_sync` is no longer dead code — it
  started in prod 2026-12-05).

Feature details and current work: [STATUS.md](../STATUS.md) and
`openspec/changes/`.
