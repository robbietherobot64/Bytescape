# Specifications

Build the social graph reconstruction feature: parse contacts from imported archives, store in imported_contacts table, run handle-based and name-based matching, store matches in social_graph_matches table, expose GET /api/import/:session_id/social-graph endpoint

## Functional Requirements

- Create imported_contacts table to store parsed contacts
- Create social_graph_matches table to store confirmed matches
- Parse contacts from Facebook JSON/HTML archive
- Parse contacts from Instagram JSON archive
- Parse contacts from Threads JSON archive
- Store contacts during streaming import
- Run handle-based matching (one-way) against linked_accounts
- Run name-based matching (two-way) against other users' contacts
- Send SSE events during social graph mapping
- Expose GET /api/import/:session_id/social-graph API endpoint

## Non-Functional Requirements

- New DB module files follow existing conventions
- All contact parsing runs synchronously in std::thread scope
- DB inserts and matching run in block_on async section
- SSE events use same tx channel as existing import events
- API returns JSON matching spec in sprint doc

## Acceptance Criteria

- cargo build passes
- cargo clippy passes
- cargo test passes (existing tests)
- Migration SQLs are correct and use IF NOT EXISTS
- Contact parsers handle all file formats from sprint doc
- Matching algorithm handles handle-based and name-based matching
- SSE events fire in correct order during import

## Out of Scope

- Import Results UI (Sprint 28)
- Discovery feed UI replacement (Sprint 29)
- RSS feed detection for unmatched contacts
- Push notifications
- Frontend changes