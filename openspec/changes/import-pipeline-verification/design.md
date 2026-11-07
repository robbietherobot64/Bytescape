# Design — import-pipeline-verification

## Current state (verified in code)

The import pipeline has three entry shapes, all ultimately feeding the same tables:

1. **Direct endpoint** (`POST /api/import/facebook` / `/api/import/instagram`):
   multipart upload → temp file → `import_*_archive_from_path` → `ParsedPost` rows →
   `import_sessions` row.
2. **Unified import** (`/api/import/*` in `import.rs`): source-dispatched, same
   underlying `import_*_archive_from_path` functions.
3. **Streaming variant** (`import_facebook_archive_streaming`): sync parse in a
   `std::thread`, events over a channel — for large archives.

All three write to `import_sessions` (status, counts) and to the posts/contacts tables.
Facebook and Instagram parsers are separate modules; Threads reuses the Instagram
parser (Meta JSON format). No Mastodon parser exists.

## What this change adds / modifies

### Mastodon archive parser (new: `import_mastodon.rs`)

Mastodon's GDPR export structure:

```
archive/
  actor.json              — the account's own actor (handle, display name, avatar)
  outbox.json             — statuses authored (posts, replies, boosts)
  likes.json              — favourited statuses
  bookmarks.json          — bookmarked statuses
  following.json          — accounts followed (as actor URLs)
  followers.json          — accounts following (as actor URLs)
  lists.json              — user lists
```

The parser walks `outbox.json` (and the other JSON files), extracts
`Create`/`Announce`/`Note` activities, and emits `ParsedPost` records using the same
shape the Facebook/Instagram parsers produce (`content_text`, `action_text`,
`media_urls`, `created_at`). Contacts from `following.json` / `followers.json` are
extracted as `@user@instance` strings and stored in the same contact table the
Facebook/Instagram contact parsers write to, with a `remote_handle` field.

Media in a Mastodon archive is referenced by attachment URL (no media files in the
export). The importer records the URL as a placeholder media reference — the media
itself is not downloaded (the archive is a GDPR export, not a mirror). This is
consistent with how the other importers treat external media.

### Facebook / Instagram verification

No behavioral change expected. The verification work:

1. Build fixture ZIPs (small, representative — a handful of posts, one album, a
   friends list) for Facebook and Instagram.
2. Run the existing parsers against them in tests; assert expected post count, media
   count, timestamp range, contact count.
3. Document any gaps found (e.g. fields the parser silently drops) and fix only what
   breaks correctness.

### Wall display

Imported posts land in the same posts table the app serves the profile wall from.
Verification: import a fixture, query the wall endpoint, confirm the post renders
with correct media and timestamp. No UI change.

### Contact matching

The existing `social_graph_matches` mechanism (handle_match on import) is reused:
Mastodon contacts with `@user@instance` are normalized, matched against local users
by handle or by a mapped instance domain. Unmatched contacts surface in the same
"may be on the network" list the FB/IG contact-matching step produces.

## Error handling

- Malformed JSON entries in any archive are skipped with a logged error; the import
  continues (matching the existing `errors: Vec<String>` pattern).
- `import_sessions` is marked `completed` even with partial errors; the errors are
  attached to the session metadata for inspection.
- No change to the existing error surface (no new error codes).

## Performance

Mastodon archive sizes are small (typically < 50 MB). The parser is a straightforward
JSON walk — no streaming variant needed initially. If real archives prove large
(100 MB+), the streaming pattern from `import_facebook_archive_streaming` is the
model to follow.
