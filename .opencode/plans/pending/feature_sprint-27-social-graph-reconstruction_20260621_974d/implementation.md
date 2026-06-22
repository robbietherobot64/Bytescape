# Implementation Plan

Implement social graph reconstruction in 6 phases: migrations, DB modules, contact parsers, import integration, matching, API endpoint

## Migrations

- [ ] Create migration 028: imported_contacts table
- [ ] Create migration 029: social_graph_matches table
- [ ] Add migration constants and run in db/mod.rs

## DB Modules

- [ ] Create db/imported_contacts.rs module
- [ ] Create db/social_graph_matches.rs module
- [ ] Register modules in db/mod.rs

## Contact Parsers

- [ ] Add Facebook contact parsing (JSON + HTML)
- [ ] Add Instagram contact parsing
- [ ] Add Threads contact parsing

## Import Integration

- [ ] Integrate contact parsing into streaming import
- [ ] Add contact storage in block_on section
- [ ] Add handle-based and name-based matching
- [ ] Add SSE social events

## API Endpoint

- [ ] Create GET /api/import/:session_id/social-graph handler
- [ ] Register route in mod.rs

## Verification

- [ ] cargo build and fix errors
- [ ] Verify no unsafe string slices
- [ ] cargo test