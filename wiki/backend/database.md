# Database

**Schema source of truth: `bytescape-server/migrations/`** (55 files). This page is the
map — when it and a migration disagree, the migration wins. Access modules live in
`bytescape-server/src/db/` (one file per table family).

> **Fresh-database caveat:** the hand-rolled runner (`src/db/mod.rs`) executes 42 of the
> 55 migrations and skips 032–035, 037, 042–049. A fresh database therefore misses
> `invite_codes`, `appview_posts`, `appview_did_handle`, `muted_accounts`, and
> `imported_contacts.category`, and `users` lacks `visitor_count` (in no migration).
> The manual patch list is in `wiki/product/code-audit.md` (Landmines); real migration
> tooling is a roadmap item.

## Table map (47 tables)

| Area | Tables | Access module |
|---|---|---|
| Users & identity | `users`, `linked_accounts`, `posting_identities`, `refresh_tokens`, `email_verifications` | `db/users.rs`, `db/accounts.rs`, `db/posting_identities.rs` |
| Content | `posts`, `media`, `reactions`, `wall_posts`, `cached_posts` | `db/posts.rs`, `db/media.rs` |
| Social graph | `follows`, `followers`, `subscriptions` | `db/follows.rs`, `db/subscriptions.rs` |
| Import & migration | `import_sessions`, `imported_contacts`, `social_graph_matches`, `archive_identities`, `cross_posts` | `db/imports.rs`, `db/imported_contacts.rs`, `db/social_graph_matches.rs` |
| Events & community | `events`, `event_rsvps`, `event_comments`, `forum_topics`, `forum_replies`, `exchange_listings`, `exchange_messages`, `rss_feed_items` | `db/events.rs`, `db/forums.rs`, `db/exchange.rs`, `db/rss.rs` |
| Chat (legacy/bridge) | `chat_messages`, `chat_profiles`, `matrix_events`, `matrix_room_members`, `matrix_sync_tokens` | `db/chat.rs`, `db/chat_profiles.rs`, `db/matrix.rs` |
| Notifications & moderation | `notifications`, `muted_accounts`, `invite_codes` | `db/notifications.rs`, `db/invite_codes.rs` |
| PDS internals | `pds_accounts`, `pds_repo_roots`, `pds_ipld_blocks`, `pds_indexed_records`, `pds_firehose_seq`, `pds_consumer_offset` | `db/` + `src/pds/` |
| OAuth | `oauth_par_requests`, `oauth_auth_codes`, `oauth_sessions`, `oauth_dpop_nonces` | `src/oauth/`, `src/auth/` |
| AppView index | `appview_posts`, `appview_did_handle`, `appview_cursor` | `src/appview/` |

## Storage model

- **Native posts, follows, likes** are AT Protocol records written to the user's PDS
  first (AD-01); the database rows are the queryable index.
- **Imported archives and community surfaces** (events, exchange, wall) currently live
  as app-database rows — migrating them to custom lexicon records is the documented
  architecture direction, not today's behavior.
- **Presentation state** (widget layout, themes, profile customization) is app-database
  by design (`users.widget_layout`, `users.widget_themes`, `users.theme`).
