# Sprint 16b — Frontend: Events Feed + RSVP

**Target:** `bytescape-frontend/` (frontend-executor)

---

## Target Scope

Replace the Events tab placeholder with a real event feed showing AP Events from the backend. Display event cards with name, date/time, location, description, and picture. Add RSVP buttons that will be wired to AP Join/Leave in a future sprint. Support Upcoming/Past tabs.

---

## Background Context

Sprint 16a creates:
- `GET /api/events?status=upcoming|past|all&limit=&offset=` returning `EventsFeedResponse { items: EventResponse[], has_more: bool }`
- `EventResponse` shape: id, name, content, start_time, end_time, location (object), attributed_to, source_url, picture_url, source, is_upcoming

**Current state:**
- `App.tsx` has inline JSX placeholder for Events tab
- No `EventsScreen.tsx` exists (deleted)
- `api.ts` has no events types or API methods
- `PostCard.tsx` renders generic feed posts — no event-specific rendering

---

## Required Changes

### 1. Add events types and API to `api.ts`

**File:** `src/utils/api.ts`

```typescript
export interface LocationView {
  name?: string;
  address?: string;
  latitude?: number;
  longitude?: number;
}

export interface EventData {
  id: string;
  name: string;
  content?: string;
  start_time: string;
  end_time?: string;
  location?: LocationView;
  attributed_to: string;
  source_url?: string;
  picture_url?: string;
  source: string;
  is_upcoming: boolean;
}

export interface EventsFeedResponse {
  items: EventData[];
  has_more: boolean;
}

export const eventsApi = {
  list: (status: 'upcoming' | 'past' | 'all' = 'all', limit = 20, offset = 0) =>
    api<EventsFeedResponse>(`/api/events?status=${status}&limit=${limit}&offset=${offset}`),
};
```

### 2. Create `EventsScreen.tsx`

**File:** `src/screens/EventsScreen.tsx` (new)

Two-tab layout: Upcoming | Past. Default to "upcoming".

State:
- `events: EventData[]`, `loading: boolean`, `error: string | null`
- `activeTab: 'upcoming' | 'past'`
- `hasMore: boolean`, `offset: number`

On mount and tab change: call `eventsApi.list(activeTab, 20, 0)`.

Render each event as a card:

```tsx
<div className="event-card">
  {event.picture_url && (
    <div className="event-card-banner" style={{ backgroundImage: `url(${event.picture_url})` }} />
  )}
  <div className="event-card-body">
    <div className="event-card-date">
      {formatEventDate(event.start_time, event.end_time, event.is_upcoming)}
    </div>
    <h3 className="event-card-name">{event.name}</h3>
    {event.location?.name && (
      <div className="event-card-location">📍 {event.location.name}</div>
    )}
    {event.content && (
      <div className="event-card-content">{event.content.substring(0, 300)}</div>
    )}
    <div className="event-card-actions">
      <button className="btn rsvp-go" disabled>Going</button>
      <button className="btn rsvp-maybe" disabled>Maybe</button>
      {event.source_url && (
        <a href={event.source_url} target="_blank" rel="noopener noreferrer" className="event-card-link">Original →</a>
      )}
    </div>
  </div>
</div>
```

`formatEventDate` helper:
- Upcoming: "Sat, May 31 · 2:00 PM – 5:00 PM"
- Multi-day: "May 31 – Jun 2, 2026"
- Past: "Happened on Sat, May 31, 2026"

Pagination with "Load more" button at bottom.

Empty states:
- Upcoming: "No upcoming events. Follow event-posting accounts to see their events here."
- Past: "No past events."

### 3. Update `App.tsx`

**File:** `src/App.tsx`

Replace the inline Events placeholder:

```tsx
import EventsScreen from './screens/EventsScreen';

// ... in render:
{activeTab === 'Events' && <EventsScreen />}
```

### 4. CSS for events

**File:** `src/styles.css`

```css
/* Events Screen */
.events-screen {
  flex: 1;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--bg-primary);
  border-left: 1px solid var(--border-dim);
}

.events-sub-tabs {
  display: flex;
  border-bottom: 1px solid var(--border-color);
  background: var(--bg-secondary);
  flex-shrink: 0;
}

.events-sub-tab {
  padding: 10px 24px;
  border: none;
  background: transparent;
  color: var(--text-muted);
  font-family: var(--font-retro);
  font-size: 14px;
  cursor: pointer;
  border-bottom: 2px solid transparent;
  margin-bottom: -1px;
  transition: var(--transition);
}
.events-sub-tab:hover { color: var(--text-primary); background: var(--bg-tertiary); }
.events-sub-tab.active { color: var(--text-primary); border-bottom-color: var(--accent); }

.events-list {
  flex: 1;
  overflow-y: auto;
  padding: 16px 20px;
}

/* Event Card */
.event-card {
  border: 1px solid var(--border-dim);
  background: var(--bg-secondary);
  margin-bottom: 16px;
  transition: var(--transition);
}
.event-card:hover { border-color: var(--text-muted); }

.event-card-banner {
  width: 100%;
  height: 160px;
  background-size: cover;
  background-position: center;
  background-color: var(--bg-tertiary);
  border-bottom: 1px solid var(--border-dim);
}

.event-card-body {
  padding: 14px;
}

.event-card-date {
  color: var(--accent);
  font-family: var(--font-retro);
  font-size: 14px;
  margin-bottom: 6px;
}

.event-card-name {
  font-family: var(--font-retro);
  font-size: 18px;
  color: var(--text-primary);
  margin-bottom: 6px;
}

.event-card-location {
  color: var(--text-muted);
  font-size: 13px;
  margin-bottom: 6px;
}

.event-card-content {
  color: var(--text-secondary);
  font-size: 13px;
  line-height: 1.5;
  margin-bottom: 12px;
  white-space: pre-wrap;
  word-break: break-word;
}

.event-card-actions {
  display: flex;
  gap: 8px;
  align-items: center;
}

.event-card-link {
  color: var(--accent-dim);
  font-size: 12px;
  margin-left: auto;
  text-decoration: none;
}
.event-card-link:hover { text-decoration: underline; }

.events-loading, .events-empty {
  text-align: center;
  color: var(--text-muted);
  padding: 60px 20px;
  font-size: 14px;
}

.events-load-more {
  display: flex;
  justify-content: center;
  padding: 16px 0 24px;
}
```

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/utils/api.ts` | Add EventData, LocationView, EventsFeedResponse types, eventsApi.list() |
| `src/screens/EventsScreen.tsx` | New — two-tab event feed with EventCard rendering |
| `src/App.tsx` | Import EventsScreen, replace placeholder |
| `src/styles.css` | Add events screen + event card styles |

---

## Verification

```bash
cd bytescape-frontend
npx tsc --noEmit
```

### Manual tests:
1. Events tab shows Upcoming/Past tabs
2. Event cards display name, date, location, content excerpt, picture banner
3. RSVP buttons visible but disabled
4. "Load more" pagination works
5. Empty state messages shown when no events
6. External link opens original event page

---

## Boundaries

- Do NOT modify backend code
- Do NOT wire RSVP buttons — disabled placeholder only
- Do NOT implement event creation
- Do NOT implement calendar view
- Do NOT implement subscription filtering
- Reuse existing CSS variable system (--bg-primary, --text-primary, etc.)
