# Backend Sprint v32 — Events Integration (Track A)

**Priority:** HIGH — Second feature sprint after v31 Threadiverse  
**Depends on:** Sprint v31 complete  
**Estimated effort:** Large (5 tasks)  
**Goal:** Enable users to create, discover, follow, and RSVP to fediverse events with ActivityPub event semantics.

---

## Mission

Sprint v31 delivered Threadiverse community integration via the AP reader and subscription model. Now v32 delivers the second priority feature: **Events** — creating, finding, following, and RSVPing to events across the fediverse.

**Key design decisions:**
- Events use the existing `ActivityPub` federation via the AP reader
- Event posts get `ap_kind: ApContentKind::Event` (already in the enum)
- RSVP uses standard ActivityPub `Join`/`Leave`/`Interested` activities
- Events appear in the unified feed with a "calendar" view option

---

## Task B32-1: Event Data Model & Type Registration 🔴 CRITICAL

Add `Event` as a first-class content type to `BytescapeType` and wire it into the feed pipeline.

**Do:**
1. Add `Event` variant to `BytescapeType` enum in `models/mod.rs`
2. Add event-specific fields to `BytescapeItem`:
   - `start_time: Option<i64>` — Unix timestamp
   - `end_time: Option<i64>` — Unix timestamp
   - `location_name: Option<String>` — human-readable location
   - `event_status: Option<String>` — "upcoming", "ongoing", "past"
   - `rsvp_status: Option<String>` — the current user's RSVP
   - `attendee_count: Option<i64>` — number of attendees
3. Update `classify_feed_entry` to recognize event types
4. Update `From<BytescapeItem> for FeedEntry` to propagate event fields
5. Add event variants to TypeScript types in `src/types/index.ts`
6. Run `cargo check` to verify no breakage

**Verification:** Events appear as a distinct content type. Frontend types are updated.

---

## Task B32-2: Create Event Command 🟡

Create a Tauri command for creating events that federates via ActivityPub.

**Do:**
1. Create `create_event` Tauri command in a new `commands/events.rs` file
2. Parameters: `title`, `description`, `start_time`, `end_time`, `location`, `visibility` (public/private/followers)
3. Store as `BytescapeItem` with `item_type: Event` and `ap_kind: Event`
4. Federate as AP `Event` object with `startTime`, `endTime`, `location`, `attributedTo`
5. Register in `commands/mod.rs` and `lib.rs` invoke_handler
6. Add to TauriDataProvider and MockDataProvider

**Verification:** Frontend can invoke `create_event` with title/time/location and get back a `BytescapeItem`.

---

## Task B32-3: Follow & RSVP Commands 🟡

Events support three RSVP states: "going", "maybe", "not going". Federate via AP activities.

**Do:**
1. Create `rsvp_event` Tauri command in `commands/events.rs`
2. Parameters: `event_id`, `status` ("going" | "maybe" | "not_going")
3. Track RSVP locally in redb (new `EVENT_RSVPS_TABLE`)
4. Federate as AP activity: `Join` (going), `Interested` (maybe), `Leave` (not going)
5. Create `follow_event` command for subscribing to event updates
6. Return updated attendee count after RSVP
7. Register all commands in `lib.rs` invoke_handler

**Verification:** RSVPing to an event updates the local state and sends AP activity.

---

## Task B32-4: Event Discovery & Feed Integration 🟡

Events from subscriptions should appear in the unified feed with proper metadata.

**Do:**
1. Extend `activitypub/reader.rs` to parse Event objects from AP outboxes
2. Map `Event` types to `BytescapeItem` with event-specific fields (start_time, end_time, location)
3. Update `feed_aggregation.rs` to include events in the feed
4. Add `ApContentKind::Event` filtering to the content-kind dropdown
5. Add a "calendar" feed tab or view that shows events chronologically by start_time

**Verification:** Events from subscribed accounts appear in the feed with metadata.

---

## Task B32-5: RSS/Atom Event Feed 🟢

Support importing events from RSS/Atom feeds (common for event calendars).

**Do:**
1. Extend `blog_feed.rs` or create a new event feed parser
2. Parse RSS `<item>` entries with event metadata (dates, location)
3. Create `BytescapeItem` entries with `item_type: Event`
4. Register a periodic refresh for event feeds

**Verification:** Subscribing to an RSS event calendar imports events.

---

## Verification Checklist

- [ ] `cargo check` passes with zero errors and zero warnings
- [ ] `cargo test` — all tests pass
- [ ] `npx tsc --noEmit` passes with zero errors
- [ ] `pnpm test` — all frontend tests pass
- [ ] Event items appear in the unified feed
- [ ] Creating an event stores it locally and federates via AP
- [ ] RSVP updates reflect locally and federate
- [ ] Events from subscribed accounts appear automatically
