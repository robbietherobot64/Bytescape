# Sprint 20b — Frontend: Event Display + Interactions

**Target:** `bytescape-frontend/` (frontend-executor)

---

## Target Scope

Fix three frontend problems with the Events tab: dates shown in UTC instead of local time, event descriptions/content missing or truncated, and event pictures not rendering. Wire up the new backend event reaction endpoints so users can Like/React, Share, and Comment on events. Fix sorting to match the corrected ascending chronological backend order.

---

## Background Context

The `EventsScreen` in `src/screens/EventsScreen.tsx` currently:
- Uses `getUTCHours()`/`getUTCMonth()` etc. (lines 11-18), displaying all times in UTC rather than the user's local time zone.
- Truncates event content to 300 characters (line 151) and shows no `content_html`.
- Uses `background-image: url(...)` for `event-card-banner` (line 136), which silently fails if the URL is invalid or blocked; no `<img>` fallback exists.
- RSVP buttons are disabled placeholders (lines 154-155); there are no Like/Share/Comment buttons.
- The frontend `EventData` interface in `api.ts` (lines 184-196) lacks `content_html`, `likes_count`, `shares_count`, `replies_count`, `reaction_counts`, and `user_reaction`.

Backend Sprint 20a adds:
- `content_html` to `EventResponse`
- `likes_count`, `shares_count`, `replies_count`, `reaction_counts`, `user_reaction`
- `POST /api/events/{id}/reaction` and `DELETE /api/events/{id}/reaction`
- `GET /api/events/{id}/comments`, `POST /api/events/{id}/comments`, `DELETE /api/events/{id}/comments/{comment_id}`
- Fixed ascending chronological sort order for Past and All tabs

---

## Required Changes

### 1. Update `EventData` interface in `api.ts`

**File:** `src/utils/api.ts`

Add to the `EventData` interface (after `rsvp_status`):
```typescript
  content_html?: string;
  likes_count: number;
  shares_count: number;
  replies_count: number;
  reaction_counts?: Record<string, number>;
  user_reaction?: string;
```

Also add two new API methods to `eventsApi`:
```typescript
  addReaction: (eventId: string, emoji: string) =>
    api<any>(`/api/events/${encodeURIComponent(eventId)}/reaction`,
      { method: 'POST', body: JSON.stringify({ emoji }) }),
  removeReaction: (eventId: string) =>
    apiRaw(`/api/events/${encodeURIComponent(eventId)}/reaction`, { method: 'DELETE' }),
  listComments: (eventId: string, limit = 20, offset = 0) =>
    api<any>(`/api/events/${encodeURIComponent(eventId)}/comments?limit=${limit}&offset=${offset}`),
  postComment: (eventId: string, content: string) =>
    api<any>(`/api/events/${encodeURIComponent(eventId)}/comments`,
      { method: 'POST', body: JSON.stringify({ content }) }),
  deleteComment: (eventId: string, commentId: string) =>
    apiRaw(`/api/events/${encodeURIComponent(eventId)}/comments/${encodeURIComponent(commentId)}`,
      { method: 'DELETE' }),
```

### 2. Rewrite `formatEventDate` to use local time

**File:** `src/screens/EventsScreen.tsx`

Replace lines 4-36 with a helper that uses `toLocaleDateString` / `toLocaleTimeString` with the user's locale and time zone:

```typescript
function formatEventDate(startTime: string, endTime?: string, isUpcoming?: boolean): string {
  const start = new Date(startTime);
  const end = endTime ? new Date(endTime) : undefined;

  const fmtDate = (d: Date) =>
    d.toLocaleDateString(undefined, { weekday: 'short', month: 'short', day: 'numeric' });
  const fmtYear = (d: Date) =>
    d.toLocaleDateString(undefined, { year: 'numeric' });
  const fmtTime = (d: Date) =>
    d.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' });

  if (!isUpcoming) {
    return `Happened on ${fmtDate(start)}, ${fmtYear(start)}`;
  }

  if (end && start.toDateString() === end.toDateString()) {
    return `${fmtDate(start)} \u00b7 ${fmtTime(start)} \u2013 ${fmtTime(end)}`;
  }

  if (end) {
    return `${fmtDate(start)} \u2013 ${fmtDate(end)}, ${fmtYear(end)}`;
  }

  return `${fmtDate(start)} \u00b7 ${fmtTime(start)}`;
}
```

This removes all `getUTC*` calls and lets the browser render in the user's local time zone.

### 3. Render full event description

**File:** `src/screens/EventsScreen.tsx`

Replace the truncated content block (lines 150-152):
```tsx
{event.content && (
  <div className="event-card-content">{event.content.substring(0, 300)}</div>
)}
```

With a richer block that shows the full description and renders HTML if present:

```tsx
{event.content_html ? (
  <div className="event-card-content" dangerouslySetInnerHTML={{ __html: event.content_html }} />
) : event.content ? (
  <div className="event-card-content">{event.content}</div>
) : null}
```

Remove the hardcoded 300-character truncation. Let the CSS control max-height if needed.

### 4. Fix picture rendering with `<img>` fallback

**File:** `src/screens/EventsScreen.tsx`

Replace the `event-card-banner` div (lines 133-138):
```tsx
{event.picture_url && (
  <div className="event-card-banner" style={{ backgroundImage: `url(${event.picture_url})` }} />
)}
```

With a fallback `<img>` element:
```tsx
{event.picture_url && (
  <div className="event-card-banner-wrapper">
    <img
      className="event-card-banner-img"
      src={event.picture_url}
      alt={event.name}
      loading="lazy"
      onError={e => { (e.target as HTMLImageElement).style.display = 'none'; }}
    />
  </div>
)}
```

Update CSS in `styles.css` to support the new wrapper and `img`:
```css
.event-card-banner-wrapper {
  width: 100%;
  height: 160px;
  overflow: hidden;
  background-color: var(--bg-tertiary);
  border-bottom: 1px solid var(--border-dim);
}
.event-card-banner-img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}
```

Remove or adjust the old `.event-card-banner` CSS rule if present.

### 5. Add Like/Reaction buttons

**File:** `src/screens/EventsScreen.tsx`

Refactor the event card actions (lines 153-159) from disabled RSVP placeholders to working reaction buttons, reusing the same reaction bar pattern already in `PostCard.tsx`.

Import `useState` and `useCallback` from React (already imported) and add local state for reactions per event:

Within the `.map(event => ...)` callback, use local component state for reactions? Better: lift state to the parent `EventsScreen` so counts update after API calls. Track `reactionCounts` and `userReaction` per event in component state alongside the events list, or just update the event object in place.

Simplest approach: add internal `EventCard` component inside `EventsScreen` that receives `event` and an `onReact` callback.

Create an inline `EventCard` component near the top of `EventsScreen`:
```tsx
function EventCard({ event: initial }: { event: EventData }) {
  const [event, setEvent] = useState(initial);

  const handleReact = useCallback(async (emoji: string) => {
    try {
      const res = await eventsApi.addReaction(event.id, emoji);
      setEvent(prev => ({
        ...prev,
        reaction_counts: res.reaction_counts,
        user_reaction: res.user_reaction,
      }));
    } catch (e) {
      console.error('Failed to react', e);
    }
  }, [event.id]);

  const handleRemoveReaction = useCallback(async () => {
    try {
      const res = await eventsApi.removeReaction(event.id);
      setEvent(prev => ({
        ...prev,
        reaction_counts: undefined,
        user_reaction: undefined,
      }));
    } catch (e) {
      console.error('Failed to remove reaction', e);
    }
  }, [event.id]);

  return (
    <div className="event-card" ...>
      {/* banner, date, name, location, content */}
      <div className="event-card-actions">
        <button
          className={`action-btn ${event.user_reaction ? 'action-like' : ''}`}
          onClick={e => {
            e.stopPropagation();
            if (event.user_reaction) handleRemoveReaction();
            else handleReact('❤️');
          }}
        >
          {event.user_reaction || '♡'} {' '}
          <span className="action-count">
            {event.reaction_counts
              ? Object.values(event.reaction_counts).reduce((a, b) => a + b, 0)
              : 0}
          </span>
        </button>
        <button className="action-btn" onClick={e => e.stopPropagation()}>
          ↻ <span className="action-count">{event.shares_count}</span>
        </button>
        <button className="action-btn" onClick={e => { e.stopPropagation(); /* open comments */ }}>
          ↩ <span className="action-count">{event.replies_count}</span>
        </button>
      </div>
    </div>
  );
}
```

Replace the inline `<div className="event-card">` map body in the main `EventsScreen` return with `<EventCard event={event} key={event.id} />`.

### 6. Add event comments section (expandable)

On each `EventCard`, add a collapsible comments section similar to `PostCard.tsx`.

Add state inside `EventCard`:
```tsx
const [commentsOpen, setCommentsOpen] = useState(false);
const [commentsLoading, setCommentsLoading] = useState(false);
const [comments, setComments] = useState<any[] | null>(null);
const [newComment, setNewComment] = useState('');
```

Fetch comments when the comment button is clicked:
```tsx
const loadComments = useCallback(async () => {
  setCommentsLoading(true);
  try {
    const res = await eventsApi.listComments(event.id);
    setComments(res);
  } catch (e) {
    console.error('Failed to load comments', e);
  } finally {
    setCommentsLoading(false);
  }
}, [event.id]);
```

Post comment:
```tsx
const handlePostComment = useCallback(async () => {
  if (!newComment.trim()) return;
  try {
    const c = await eventsApi.postComment(event.id, newComment.trim());
    setComments(prev => (prev ? [...prev, c] : [c]));
    setNewComment('');
    setEvent(prev => ({ ...prev, replies_count: prev.replies_count + 1 }));
  } catch (e) {
    console.error('Failed to post comment', e);
  }
}, [event.id, newComment]);
```

Render a comment list below the action bar when `commentsOpen` is true, styled similar to `.post-comments` in `styles.css`.

### 7. CSS updates for event interactions

**File:** `src/styles.css`

Add `.event-card-banner-wrapper` and `.event-card-banner-img` (see step 4).

Add `.event-card-actions` to mirror `.post-actions`:
```css
.event-card-actions {
  display: flex;
  gap: 12px;
  align-items: center;
  padding-top: 8px;
  border-top: 1px solid var(--border-dim);
}
```

Reuse `.action-btn`, `.action-like`, `.action-count` classes already used by `PostCard.tsx` (do not duplicate — just ensure the same classes apply inside `.event-card`).

### 8. Remove sorting assumptions from frontend

Since backend Sprint 20a fixes sorting to ascending for all tabs, the frontend should not re-sort. Remove any `events.sort(...)` calls if they exist (there are none currently, but verify). Keep the list as returned by the API.

---

## Files to Modify

| File | Changes |
|------|---------|
| `src/utils/api.ts` | Add fields to `EventData`, add reaction + comment API methods |
| `src/screens/EventsScreen.tsx` | Local time formatting, full content_html, picture `<img>`, interaction buttons, comments section |
| `src/styles.css` | Add `.event-card-banner-wrapper`, `.event-card-banner-img`, ensure `.event-card-actions` matches `.post-actions` |

---

## Verification

```bash
cd bytescape-frontend
npx tsc --noEmit
npm run dev
```

### Manual tests:
1. Event dates render in local browser time zone (e.g. "Mon, May 26 · 2:00 PM – 5:00 PM").
2. Event cards show full description (HTML rendered if present, plain text otherwise).
3. Event picture loads as `<img>` with object-fit cover; broken images hide gracefully.
4. Events are sorted oldest → newest in Past tab and All tab.
5. Heart/Like button toggles on click, count updates after API success.
6. Comment count shows next to reply icon; clicking opens a comment list.
7. Posting a new comment appends to list and increments count.
8. No TypeScript errors (`npx tsc --noEmit` passes).

---

## Boundaries

- Do NOT modify backend code.
- Do NOT add emoji popover (reuse the simple heart toggle for now; full emoji picker can be a future sprint).
- Do NOT implement actual AP outbound sharing — Share button is a no-op or browser-native share for now.
- Do NOT modify `PostCard.tsx` or feed logic.
- Keep the existing `event-sub-tabs` layout; only change card internals.

---

## Post-Sprint Handoff

After this sprint completes, update `ROADMAP.md`:
- Mark "Event Display + Interactions" as done.
- Update "Known Issues" to remove any event-related items that are now fixed.
