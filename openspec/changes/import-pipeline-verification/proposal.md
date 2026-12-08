# Proposal — import-pipeline-verification

## Why

The GDPR archive import pipeline (Facebook / Instagram / Threads) was built as part of
the legacy email+password signup flow. The current signup path is Bluesky OAuth
(`oauth.rs` → `consume_temp_token`), which short-circuits the route the import step was
wired into. The import endpoints and parsers still exist and are reachable via
`/api/import/*`, but nothing in the current auth path invokes them — and no one has
tested whether the pipeline actually ingests correctly in months. The migration wave
thesis (VISION.md, PRD) depends entirely on "import your history, find your friends"
working when that wave arrives. This change verifies and hardens the data pipeline
itself, independent of how the user reaches it.

## What Changes

- **Mastodon / ActivityPub GDPR archive** added as a first-class import source
  (`mastodon_archive.json` → posts, replies, boosts; `actor.json` / `following.json` /
  `followers.json` → contacts), alongside the existing Facebook and Instagram parsers.
  No live ActivityPub protocol — archive parsing only.
- **Parser verification**: end-to-end test of the existing Facebook and Instagram
  parsers against representative archive ZIPs (fixture-based), covering posts, media
  extraction, timestamps, and contact/friend lists. Known gaps documented and fixed.
- **Wall display correctness**: imported posts render on the profile wall with correct
  media, timestamps, and content — verified against the current display code (not a
  redesign; that's a separate change).
- **Follower linking at import**: contacts from Mastodon archives (`@user@instance`)
  are matched against existing users and queued as "may be on the network" — same
  mechanism the Facebook/Instagram contact matching already uses. No live AP resolution
  (deferred to the ActivityPub adapter change).
- **Import session reporting**: `import_sessions` rows are accurate for all sources
  (started / completed / counts / errors), so the pipeline state is inspectable.

## Out of scope

- The profile/import UI redesign and its reintroduction into the signup flow
  (separate change: `profile-import-rework`).
- Live ActivityPub federation — actor assignment, inbound/outbound AP, Pixelfed/Mastodon
  live content intake (separate future change).
- Google/YouTube import path (exists, unverified, not part of this scope).

## Capabilities

### New Capabilities

- `import/mastodon-archive`: parsing a Mastodon GDPR archive ZIP into posts and
  contacts; ingestion into the same post/contact tables the other importers use.

### Modified Capabilities

- `import/facebook-archive`, `import/instagram-archive`: verified against fixtures;
  gaps found during verification are fixed here (behavior-preserving unless a fix is
  required for correctness).

## Decisions (confirmed 2026-11-06)

| # | Decision | Choice |
|---|---|---|
| D1 | Mastodon archive post shape | Boosts/replies preserved as `action_text` ("boosted", "replied") matching the existing ParsedPost pattern |
| D2 | `@user@instance` contact matching | Stored with `remote_handle`; matched against local users (handle or instance); unmatched entries surface in the "may be on the network" list |
| D3 | Fixture strategy | Small representative fixture ZIPs in the test suite; tests assert on known parsed counts |
