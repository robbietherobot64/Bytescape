# Sprint 19b — Frontend: Events 3-Column Layout + RSVP

**Target:** `bytescape-frontend/` (frontend)

---

## Target Scope

Redesign the events screen as a 3-column layout matching the main feed. Events render as feed-width PostCard-style posts. Left sidebar has date/time/location filters. Right panel shows user's RSVP'd events.

---

## Required Changes

### 1. Create `EventsLayout.tsx`

**File:** `src/components/EventsLayout.tsx` (new)

Three-column grid layout (same as `.feed-layout`): 280px | 1fr | 300px.

```tsx
<div className="feed-layout">
  <EventsSidebar filters={...} onChange={...} />
  <EventsColumn ... />
  <EventsRightPanel rsvps={...} />
</div>
```

State management:
- `filters: { dateFrom, dateTo, location, query }`
- `rsvps: EventData[]` — user's RSVP'd events
- Sub-tab: All / Upcoming / Past

### 2. Create `EventsSidebar.tsx`

**File:** `src/components/EventsSidebar.tsx` (new)

Left panel with filter controls:

- **Date range**: "From" and "To" date inputs
- **Location**: text input for location search
- **Search**: text input for event name search
- "Apply Filters" button
- "Clear Filters" button

Style matches existing `.sidebar-column` / `.category-group` pattern.

### 3. Create `EventsColumn.tsx`

**File:** `src/components/EventsColumn.tsx` (new)

Center column rendering events as feed posts:

```
<div className="feed-column">
  <div className="feed-column-header">
    <div className="events-sub-tabs">All | Upcoming | Past</div>
  </div>
  <div className="feed-column-scroll">
    <div className="post-list">
      {events.map(e => <EventPostCard event={e} />)}
    </div>
    <LoadMore />
  </div>
</div>
```

Events render using a compact `EventPostCard` component that:
- Shows event name, date, location in a PostCard-like format
- Has RSVP buttons (Going/Maybe) when user is logged in
- Clickable to open source URL

### 4. Create `EventsRightPanel.tsx`

**File:** `src/components/EventsRightPanel.tsx` (new)

Right panel showing user's RSVP'd/following events:

```
<div className="social-column">
  <div className="social-tabs">
    <button>Going</button>
    <button>Maybe</button>
  </div>
  <div className="social-content friends-list">
    {rsvps.map(rsvp => (
      <div className="friend-item" onClick={...}>
        <span>{rsvp.name}</span>
        <span>{rsvp.start_time}</span>
      </div>
    ))}
  </div>
</div>
```

### 5. Update `App.tsx`

Replace `<EventsScreen />` with `<EventsLayout />`. Import the new component.

### 6. Add `eventsApi.rsvp`, `eventsApi.myRsvps`, `eventsApi.deleteRsvp` to `api.ts`

---

## Files

| File | Change |
|------|--------|
| `src/components/EventsLayout.tsx` | New |
| `src/components/EventsSidebar.tsx` | New |
| `src/components/EventsColumn.tsx` | New |
| `src/components/EventsRightPanel.tsx` | New |
| `src/utils/api.ts` | Add RSVP API methods |
| `src/App.tsx` | Replace EventsScreen with EventsLayout |
| `src/styles.css` | Minimal additions (reuses existing classes) |

---

## Verification

```bash
npx tsc --noEmit
```
