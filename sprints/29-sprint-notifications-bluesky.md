# Sprint 29: Notifications System + Bluesky Feed Fix

**Branch:** `feature/notifications`

## Background

Two issues to fix:
1. **Notifications** — When a social graph match is created (someone imports an archive that matches you), there's no way to know. Need a bell icon in the top-right with a red badge showing unread count.
2. **Bluesky feed integration** — Posts from linked Bluesky accounts don't appear in the Bytescape feed. Known issue.

## Required Changes

### 1. Migration 031: `notifications` table

```sql
CREATE TABLE IF NOT EXISTS notifications (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    type TEXT NOT NULL,
    title TEXT NOT NULL,
    body TEXT,
    data JSONB,
    read BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX idx_notifications_user ON notifications(user_id);
CREATE INDEX idx_notifications_unread ON notifications(user_id) WHERE read = FALSE;
```

### 2. Backend: DB module for notifications

`bytescape-server/src/db/notifications.rs`:
- `NotificationRow` struct with FromRow
- `create(pool, user_id, type, title, body, data)` — insert new notification
- `find_unread_count(pool, user_id)` — return i64 count
- `find_by_user(pool, user_id, limit)` — list recent notifications
- `mark_read(pool, notification_id, user_id)` — mark single as read
- `mark_all_read(pool, user_id)` — mark all as read

### 3. Backend: API endpoints

- `GET /api/notifications` — list recent notifications (last 20)
- `GET /api/notifications/unread-count` — return `{ count: N }`
- `POST /api/notifications/:id/read` — mark as read
- `POST /api/notifications/read-all` — mark all as read

### 4. Backend: Create notification on social graph match

In `import.rs`, when a match is created, also create a notification for the MATCHED user:
```
type: "social_graph_match"
title: "New friend from your archive!"
body: "Someone who follows you on [Platform] just joined Bytescape."
data: { matched_user_id, match_type, source }
```

### 5. Frontend: NotificationBell component

New component `bytescape-frontend/src/components/NotificationBell.tsx`:
- 🔔 icon button in the TabBar, positioned to the right of tabs
- Red circle badge with unread count (hidden when 0)
- Polls `GET /api/notifications/unread-count` every 30 seconds
- Click opens dropdown panel:
  - List of recent notifications (icon, title, body, timestamp)
  - Unread items highlighted
  - "Mark all as read" button at bottom
  - Click notification marks as read
- Positioned as absolute dropdown below the bell

### 6. Frontend: Add NotificationBell to TabBar

In `TabBar.tsx`:
- Add NotificationBell to the right side of the tab bar
- Show it only when logged in (not during login flow)

### 7. Frontend: API functions in api.ts

```typescript
notifications: {
  list: () => api('/api/notifications'),
  unreadCount: () => api('/api/notifications/unread-count'),
  markRead: (id: string) => api(`/api/notifications/${id}/read`, { method: 'POST' }),
  markAllRead: () => api('/api/notifications/read-all', { method: 'POST' }),
}
```

### 8. Bluesky feed fix

Investigate and fix why Bluesky posts don't appear in the feed after account linking. The feed handler should fetch posts from linked Bluesky accounts and include them in the unified timeline.

## Files to Modify

| File | Changes |
|------|---------|
| `bytescape-server/migrations/031_notifications.sql` | New table |
| `bytescape-server/src/db/notifications.rs` | New DB module |
| `bytescape-server/src/db/mod.rs` | Register module + migration |
| `bytescape-server/src/api/notifications.rs` | New API routes |
| `bytescape-server/src/api/mod.rs` | Register routes |
| `bytescape-server/src/main.rs` | Merge notification routes |
| `bytescape-server/src/api/import.rs` | Create notification on match |
| `bytescape-server/src/api/feed.rs` | Fix Bluesky feed integration |
| `bytescape-frontend/src/components/NotificationBell.tsx` | New component |
| `bytescape-frontend/src/components/TabBar.tsx` | Add NotificationBell |
| `bytescape-frontend/src/utils/api.ts` | Notification API functions |

## Verification

```bash
cd bytescape-server && cargo build && cargo test && cargo clippy
cd bytescape-frontend && npm run build
```

Manual test:
1. Create two accounts, import archives from both
2. Second account imports → first account should get a notification
3. Bell icon shows red badge with "1"
4. Click bell → see notification "New friend from your archive!"
5. Mark as read → badge disappears

## Boundaries

- Do NOT build the Accounts screen unification — that's Sprint 30
- Do NOT build the discovery feed UI replacement — user said it's fine as-is
- Notification polling is fine (30s interval) — no WebSocket needed yet
- Keep notification types simple for now (social_graph_match only)

## Post-sprint handoff

Update ROADMAP.md and design log.