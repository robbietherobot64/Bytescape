# Frontend Sprint v32 — Events Integration (Track B)

**Priority:** HIGH — Second feature sprint after v31 Threadiverse  
**Depends on:** Sprint v31 complete. Backend B32-1 through B32-5.  
**Estimated effort:** Medium (5 tasks)  
**Goal:** Build the UI for creating, browsing, following, and RSVPing to events, plus a calendar view.

---

## Mission

With the backend providing event creation and federation (B32 tasks), the frontend delivers the user-facing side: event creation form, event cards in feed, RSVP buttons, and a dedicated calendar view.

**What already exists from v29/v30:**
- `ApContentKind::Event` in types
- Content-kind filter chips (can filter by Event)
- FeedEntryCard rendering pipeline
- Types already include start_time, end_time, location_name fields

---

## Task F32-1: Event Creation Form 🟡

Add an event creation form accessible from the compose box or a new "Create Event" button.

**Do:**
1. Create an `EventForm` component with fields: title, description, start time, end time, location, visibility (public/private/followers)
2. Wire to backend `create_event` command (B32-2)
3. Add a "📅 Create Event" button to the ComposeBox toolbar or sidebar
4. Show form in a modal or expandable section
5. After creation, refresh the feed to show the new event

**Verification:** Creating an event stores it locally and the event card appears in the feed.

---

## Task F32-2: Event Feed Cards 🟡

Create a `FeedEntryCard` variant for Event items.

**Do:**
1. In FeedEntryCard, detect `item_type === 'Event'` or `ap_kind === 'Event'`
2. Render a card showing:
   - Event title (bold), description preview
   - Date/time (formatted relative and absolute)
   - Location (with map icon)
   - RSVP buttons: "Going" / "Maybe" / "Not Going"
   - Attendee count
   - Author and source
3. Match the card styling to the rest of the feed

**Verification:** Event items render with date, location, and RSVP buttons.

---

## Task F32-3: RSVP Interaction 🟡

Wire up RSVP buttons on event cards to the backend.

**Do:**
1. In the event card's RSVP buttons, call `rsvp_event` backend command (B32-3)
2. Optimistic update: toggle the button state locally before backend responds
3. Update attendee count after successful RSVP
4. Track the user's current RSVP status per event
5. Style the buttons: green for "Going", yellow for "Maybe", red for "Not Going"

**Verification:** Clicking "Going" updates the button state and attendee count.

---

## Task F32-4: Calendar View 🔴 CRITICAL

Add a dedicated calendar/timeline view for events.

**Do:**
1. Create an `EventsScreen` or "Events" section in the feed tabs
2. Show events sorted by start_time (upcoming first, then past)
3. Add date-based grouping (Today, Tomorrow, This Week, Next Week, Later)
4. Filter by RSVP status (All / Going / Maybe / Past)
5. Add a compact calendar grid option (7-day view)
6. Navigate to event detail when clicking an event card
7. Wire to the existing feed pipeline for event content

**Verification:** Events screen shows events grouped by date with RSVP filters.

---

## Task F32-5: Follow Event 🟢

Allow users to follow/subscribe to events for updates.

**Do:**
1. Add a "Follow Event" button on event cards
2. Calls `follow_event` backend command (B32-3)
3. Shows notification indicator when event details update
4. Adds event to the user's subscription list

**Verification:** Following an event adds it to subscriptions and surfaces updates.

---

## Verification Checklist

- [ ] `npx tsc --noEmit` passes with zero errors
- [ ] `pnpm test` — all frontend tests pass
- [ ] Event creation form works
- [ ] Event cards render with date, location, and RSVP buttons
- [ ] RSVP buttons toggle and update attendee count
- [ ] Calendar view shows upcoming events grouped by date
- [ ] Following an event adds it to subscriptions
