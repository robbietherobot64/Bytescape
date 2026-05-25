# Bytescape Project State — Full Context Summary

## Architecture
- **Backend**: Rust/axum server on port 8080 (`bytescape-server/`)
- **Frontend**: React/Vite SPA on port 1420 (`bytescape-frontend/`)
- **Database**: PostgreSQL

## Events Feature — Current State

### Backend
- `src/db/events.rs` — EventRow: id(UUID), ap_object_id, attributed_to, name, content, content_html, start_time, end_time, location(JSONB), source_url, picture_url, source, received_by, created_at, updated_at
- `src/db/events.rs::build_feed_query` — sort order ASC for all tabs; upcoming filter: `start_time > NOW()`; past filter: `start_time <= NOW()`; all filter: `TRUE`
- `src/db/events.rs::upsert` — INSERT ON CONFLICT (ap_object_id) DO UPDATE
- `src/db/event_rsvps.rs` — RSVP tracking (going/maybe/not_going)
- `src/db/event_comments.rs` — local comments on events
- `src/api/events.rs` —
  - `GET /api/events?status=...` → list_events
  - `GET /api/events/discover` → discover_events (fetches from Mobilizon GraphQL, upserts into DB, returns all events)
  - `POST /api/events/{id}/rsvp` and DELETE
  - `POST /api/events/{id}/reaction` and DELETE (uses existing reactions table with event UUID as string post_id)
  - `GET/POST /api/events/{id}/comments`
- `EventResponse` includes: content, content_html, picture_url, likes_count, shares_count, replies_count, reaction_counts, user_reaction, is_upcoming
- `fetch_mobilizon_events()` — calls Mobilizon's `searchEvents` GraphQL (returns EventSearchResult, NO description field), then batches individual `event(uuid:)` queries via aliases to get descriptions
- `event_sources.rs` — lists Mobilizon (2 instances), Gancio (2), Mastodon (1 placeholder)
- `src/activitypub/inbox.rs` — handles Create(Event) activities, stores in events table with content, content_html, picture_url from image/attachment/icon
- `src/main.rs::bootstrap_event_follows()` — on startup, queues Follow activities for event AP actors (not executed yet, no delivery worker)

### Frontend
- `src/App.tsx` → renders `EventsLayout` when activeTab === 'Events'
- `src/components/EventsLayout.tsx` → renders EventsSidebar + EventsColumn + EventsRightPanel
- `src/components/EventsColumn.tsx` → MAIN EVENT RENDERING (not EventsScreen.tsx — that's dead code)
  - `formatEventDate` — uses `toLocaleDateString` with year for non-current-year events
  - `EventPostCard` — renders event card with picture, date, content, RSVP (Going/Maybe with toggle), Like/Comment (disabled if not logged in), comments section
  - `fetchEvents` — plain async function, tab=all calls `eventsApi.discover`, others call `eventsApi.list`
- `src/utils/api.ts` — EventData interface has all fields; eventsApi has list, discover, rsvp, deleteRsvp, addReaction, removeReaction, listComments, postComment, deleteComment
- `src/styles.css` — has event-card-banner-wrapper, event-card-banner-img, action-btn-disabled, rsvp-active

### Known Data State
- DB has ~30 events from mobilizon.fr, all with start_time in 2027 (Feb 20–May 2027)
- content and content_html are NULL for all events (old binary inserted without description fetch)
- picture_url is populated and valid
- is_upcoming is true for all (2027 > 2026)

### Current Bugs
1. **Descriptions null** — batch description fetch exists in code but binary not running that code, or fetch failing silently
2. **Only Mobilizon events** — no events from Gancio, Mastodon, or other sources
3. **No past events** — all events are from 2027 (future), so past tab is empty
4. **White screen** — ProfileGrid.tsx modified by another agent to import react-grid-layout/legacy (doesn't exist in node_modules), causing app crash

### Files Modified by Other Agent (should not revert)
- `bytescape-frontend/src/components/profile/ProfileGrid.tsx` — new imports from react-grid-layout/legacy, renamed widget imports
- Widget files were being migrated (some deleted, new ones to be created)
