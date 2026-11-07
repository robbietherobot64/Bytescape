# import/mastodon-archive

## ADDED Requirements

### Requirement: R1 — Archive parsing

The system SHALL accept a Mastodon GDPR archive ZIP and extract:
- **Posts** (from `outbox.json` `Create` activities): text content, timestamp,
  `action_text` = "posted".
- **Boosts** (from `outbox.json` `Announce` activities): original post text where
  available in the archive, timestamp, `action_text` = "boosted".
- **Replies** (from `outbox.json` `Create` activities with `inReplyTo`): text content,
  timestamp, `action_text` = "replied".
- **Media**: attachment URLs recorded as media references (URLs are not fetched).
- **Contacts** (from `following.json` / `followers.json`): `@user@instance` handles
  with direction (following / follower).

#### Scenario: Import a Mastodon archive with posts, a reply, and a boost

- **Given** a Mastodon GDPR archive ZIP containing `actor.json`, `outbox.json` (with
  3 `Create` activities — 1 top-level post, 1 reply with `inReplyTo`, 1 `Announce`),
  `following.json` (2 accounts), and `followers.json` (1 account)
- **When** the import is run
- **Then** 3 `ParsedPost` records are created with `action_text` values "posted",
  "replied", and "boosted" respectively
- **And** 3 `ContactEntry` records are created (2 following, 1 follower) with
  `remote_handle` populated

### Requirement: R2 — Ingestion

Parsed posts SHALL be stored in the same posts table the Facebook/Instagram importers
write to, with `source = 'mastodon'` (or equivalent), preserving the `action_text`
distinction. Contacts SHALL be stored in the same contact table, with `remote_handle`
holding the `@user@instance` string.

#### Scenario: Imported posts appear alongside Facebook/Instagram imports

- **Given** a user who has previously imported a Facebook archive (posts in the posts
  table with `source = 'facebook'`)
- **When** the same user imports a Mastodon archive
- **Then** the new posts appear in the same posts table with `source = 'mastodon'`
- **And** `action_text` distinguishes posted vs. boosted vs. replied

### Requirement: R3 — Contact matching

Mastodon contacts SHALL be matched against existing local users where handle or
instance aligns. Unmatched contacts SHALL appear in the "may be on the network"
contact list, same as unmatched Facebook/Instagram contacts.

#### Scenario: A Mastodon contact matches a local user

- **Given** a Mastodon archive with a contact `@alice@mastodon.example`
- **And** a local user with handle `alice` or instance `mastodon.example`
- **When** the import contact-matching step runs
- **Then** a `social_graph_matches` row is created linking the two users

#### Scenario: A Mastodon contact does not match any local user

- **Given** a Mastodon archive with a contact `@nobody@nowhere.social`
- **When** the import contact-matching step runs
- **Then** the contact appears in the "may be on the network" list with no match

### Requirement: R4 — Import session

An `import_sessions` row SHALL be created with `source = 'mastodon'`, updated with
post/contact counts on completion, and marked `completed` even when individual
entries were skipped with errors.

#### Scenario: Import session is created and completed

- **Given** a Mastodon archive with 3 posts (1 of which is malformed)
- **When** the import runs to completion
- **Then** the `import_sessions` row shows `status = 'completed'`, `total_posts = 3`,
  `imported_posts = 2`, and the error in session metadata

### Requirement: R5 — Error tolerance

Malformed entries in the archive SHALL be skipped with a logged error; the import
SHALL continue and report skipped entries in the session metadata.

#### Scenario: Malformed JSON entry does not abort the import

- **Given** a Mastodon archive where one `outbox.json` entry has invalid JSON
- **When** the import runs
- **Then** the remaining entries are imported successfully
- **And** the malformed entry is recorded in session metadata as skipped

### Requirement: R6 — No live ActivityPub

This requirement does not include any live ActivityPub protocol interaction. Actor
resolution, federation, and inbound content intake are out of scope (deferred to the
ActivityPub adapter change).

#### Scenario: No network calls to external ActivityPub instances

- **Given** a Mastodon archive containing actor URLs (`https://mastodon.example/users/alice`)
- **When** the import runs
- **Then** no HTTP requests are made to `mastodon.example` or any external instance
- **And** all data is extracted solely from the archive ZIP contents
