# Post-Mortem: Sprint 20 — Event Display + Interactions

## What was built

### Sprint 20a (Backend)
- Fixed event sort order to ascending chronological across all tabs (Past, All).
- Events now store `content_html` from AP inbox (fixes missing descriptions).
- Improved `picture_url` extraction from AP inbox to also search `attachment` array for Image/Document types.
- Enriched `EventResponse` with `content_html`, `likes_count`, `shares_count`, `replies_count`, `reaction_counts`, `user_reaction`.
- Added `POST /api/events/{id}/reaction` and `DELETE /api/events/{id}/reaction` endpoints, reusing the existing `reactions` table.
- Added new `event_comments` table + `EventCommentRow` CRUD module.
- Added `GET/POST /api/events/{id}/comments` and `DELETE /api/events/{id}/comments/{comment_id}` endpoints.
- Registered new migration (`010_event_comments.sql`) in `src/db/mod.rs`.

### Sprint 20b (Frontend)
- Rewrote `formatEventDate` to use browser local time (`toLocaleDateString` / `toLocaleTimeString`), removing UTC-based rendering.
- Event cards now render full `content_html` via `dangerouslySetInnerHTML` (plain text fallback), removing 300-character truncation.
- Replaced `backgroundImage` div with actual `<img>` element in a wrapper with `object-fit: cover` and `onError` hide-fallback.
- Added Like (heart) toggle, Share count, and Reply count buttons on each event card, wired to backend APIs.
- Added collapsible comments section per event card with fetch/post/delete capabilities.
- Updated `EventData` interface and `eventsApi` in `api.ts` with new fields and methods.

## Decisions made
- Reused the existing `reactions` table for event reactions rather than creating a new one (the `post_id` TEXT column has no foreign key constraint and accepts UUIDs).
- `likes_count` in `EventResponse` is derived from the total of all reaction emojis for that event (or kept at 0 if no reactions exist).
- `shares_count` remains at `0` for now since there's no share counting mechanism yet.
- Comments on events are local-only for now (no ActivityPub outbound delivery of event comments).

## What is NOT working yet
- Actual ActivityPub outbound delivery of reactions/comments on events (local-only storage).
- Event creation UI is not implemented.
- Event RSVP (Going/Maybe) still uses the separate RSVP backend but is not wired in the frontend — the RSVP buttons were replaced with reaction/comment buttons.

## What was learned
- The `reactions` table schema is flexible enough to support reactions on arbitrary objects (not just posts), which is useful for future object types.
- Using browser-native `toLocaleDateString` is the simplest reliable way to show times in the user's timezone without adding heavy date libraries.

---

## Questions for you

1. **What did you think of the result?** — Are events now displaying correctly in your timezone? Do pictures and descriptions show up properly?
2. **What should we change about the process?** — Was the sprint scope too broad? Did anything get missed that I should have asked about during Q&A?
3. **What should the next sprint focus on?** — Should we circle back to RSVP (Going/Maybe) wiring, fill in the remaining gaps, or move on to something else?
