# Hotfix Sprint 20c — Event Display Bugs

**Target:** Both backend and frontend

**Purpose:** Address the bugs found during Sprint 20 testing: missing event descriptions, missing pictures, upcoming/past tab confusion, and non-functional interaction buttons.

---

## Background

- `fetch_mobilizon_events` in `src/api/events.rs` queries Mobilizon GraphQL but does NOT fetch the `description` field. All discovered events get `content = None` and `content_html = None`.
- The `formatEventDate` function in `EventsScreen.tsx` strips the year for single-day events. If Mobilizon returns 2027 events, they display as just "Wed, Feb 20" — looking like past events from the current year.
- Reaction and comment buttons are visible even when the user is not logged in. The APIs require auth and return 401; the frontend silently fails with no UI feedback.
- `discover_events` returns all events sorted by `start_time ASC`, but the frontend might cache data across tab switches.

## Required Changes

### Backend (by backend-executor)

**File:** `src/api/events.rs`

1. Add `description` to the Mobilizon GraphQL query in `fetch_mobilizon_events`:
   ```graphql
   searchEvents(...) {
     total
     elements {
       title
       description
       uuid
       beginsOn
       endsOn
       physicalAddress { description }
       url
       picture { url }
     }
   }
   ```

2. Extract `description` in the `filter_map`:
   ```rust
   let desc = el["description"].as_str();
   ```

3. Pass `desc` to both `content` and `content_html` when upserting in `discover_events`:
   ```rust
   let _ = db::events::EventRow::upsert(
       &state.db,
       &ev.ap_object_id,
       &ev.attributed_to,
       &ev.name,
       ev.content.as_deref(),      // now populated from description
       ev.content.as_deref(),      // content_html = same as content
       ev.start_time,
       ev.end_time,
       ev.location,
       ev.source_url.as_deref(),
       ev.picture_url.as_deref(),
       &ev.source,
       user_id,
   ).await;
   ```

4. Update `ApEventItem` struct to include `content` (already exists, now populated).

**Verification:**
- `cargo check` passes.
- After running the server and triggering discover, events in the DB should have non-null `content` and `content_html`.

### Frontend (by frontend-executor)

**File:** `src/screens/EventsScreen.tsx`

1. **Fix date formatting to always show the year when it's not the current year:**
   ```typescript
   const fmtDateWithYear = (d: Date) => {
     const now = new Date();
     const opts: Intl.DateTimeFormatOptions = { weekday: 'short', month: 'short', day: 'numeric' };
     if (d.getFullYear() !== now.getFullYear()) {
       opts.year = 'numeric';
     }
     return d.toLocaleDateString(undefined, opts);
   };
   ```
   Replace `fmtDate` usage with `fmtDateWithYear` everywhere in `formatEventDate`.

2. **Hide reaction/comment buttons when not authenticated:**
   - Check if `localStorage.getItem('bytescape_token')` exists. If not, don't render the Like/Share/Comment buttons at all, or render them disabled with a tooltip "Login required".
   - Alternatively, catch 401 errors in `handleReact` and `loadComments` and show an alert or inline error message.

3. **Force re-fetch on tab switch:**
   The current code clears `events` and `offset` on tab switch, but `fetchEvents` is memoized with `[offset]` dependency. Ensure the `useEffect` that triggers on tab switch actually awaits the fetch correctly. Add `fetchEvents` to the `useEffect` dependency array (or remove `useCallback` entirely since the function is cheap):
   ```typescript
   useEffect(() => {
     setOffset(0);
     setEvents([]);
     fetchEvents(activeTab, false);
   }, [activeTab, fetchEvents]);
   ```
   Wait — including `fetchEvents` creates an infinite loop because `fetchEvents` depends on `offset` which is set in the effect. Better fix:
   - Restructure `fetchEvents` to NOT depend on `offset`. Instead, manage `currentOffset` locally inside the function via a ref or by passing it as a parameter (it's already passed as `append` parameter).
   - Actually, `fetchEvents` already computes `currentOffset = append ? offset : 0`. The dependency on `offset` is only needed for append. For the initial fetch, it doesn't need `offset`.
   - Simplest fix: change the dependency array of `fetchEvents` to `[]` and read `offset` from a ref instead:
     ```typescript
     const offsetRef = useRef(0);
     // sync offsetRef with offset state
     useEffect(() => { offsetRef.current = offset; }, [offset]);
     const fetchEvents = useCallback(async (tab, append = false) => {
       const currentOffset = append ? offsetRef.current : 0;
       ...
     }, []);
     ```
   - Or even simpler: just make `fetchEvents` a regular function, not `useCallback`. There's no expensive computation here.

4. **Better picture fallback:** In `EventCard`, the `<img>` onError hides the image but leaves an empty container. Let's hide the container too:
   ```tsx
   {event.picture_url && (
     <div className="event-card-banner-wrapper">
       <img
         className="event-card-banner-img"
         src={event.picture_url}
         alt={event.name}
         loading="lazy"
         onError={e => {
           const target = e.target as HTMLImageElement;
           target.style.display = 'none';
           target.parentElement!.style.display = 'none';
         }}
       />
     </div>
   )}
   ```

**Verification:**
- `npx tsc --noEmit` passes.
- Switching between All / Upcoming / Past tabs triggers a fresh API call.
- Dates from future years show the year (e.g. "Wed, Feb 20, 2027").
- Reaction/Comment buttons are hidden or disabled when not logged in.

---

## Boundaries

- Do NOT modify the events table schema.
- Do NOT change AP inbox event handling (it's already correct).
- Do NOT add new API endpoints.
- Keep all existing UI styling.

## Post-fix verification

1. Start the backend and frontend.
2. Open the Events tab. Check the "All" tab first.
3. Verify that events now show descriptions.
4. Check if events show a year when applicable.
5. Switch to "Upcoming" — should show only future events.
6. Switch to "Past" — should show only past events.
7. Try clicking Like/Comment while logged out → should get a clear message.
8. Log in and try Like/Comment → should work.
