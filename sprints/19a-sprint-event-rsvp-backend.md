# Sprint 19a — Backend: Event RSVP Tracking + Search

**Target:** `bytescape-server/` (backend)

---

## Target Scope

Add event RSVP/following tracking so users can indicate interest in events. Add search and filtering to the events API. Add user RSVP list endpoint.

---

## Background Context

The events table already stores fetched events. The events API supports `status=upcoming|past|all`. Users need RSVP ("Going"/"Maybe"/"Can't go") and a way to follow/bookmark events. Also need filter/search capabilities (date range, location text, keyword search on event names).

---

## Required Changes

### 1. Create `event_rsvps` table

**File:** `migrations/005_event_rsvps.sql` (new)

```sql
CREATE TABLE IF NOT EXISTS event_rsvps (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id     UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    event_id    UUID NOT NULL REFERENCES events(id) ON DELETE CASCADE,
    status      TEXT NOT NULL DEFAULT 'going',  -- 'going', 'maybe', 'not_going'
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE(user_id, event_id)
);
```

### 2. Create `db/event_rsvps.rs`

**File:** `src/db/event_rsvps.rs` (new)

```rust
pub struct EventRsvpRow { ... }

impl EventRsvpRow {
    pub async fn upsert(pool, user_id, event_id, status) -> Result<Self>;
    pub async fn find(pool, user_id, event_id) -> Result<Option<Self>>;
    pub async fn list_for_user(pool, user_id) -> Result<Vec<(Self, EventRow)>>;  // joined with event
}
```

### 3. Add RSVP API endpoints

**File:** `src/api/events.rs` — extend

```
POST /api/events/{event_id}/rsvp    body: { status: "going"|"maybe"|"not_going" }
GET  /api/events/my-rsvps           returns user's RSVP'd events
DELETE /api/events/{event_id}/rsvp   removes RSVP
```

### 4. Add search/filter to GET /api/events

Add query params: `q` (keyword search in name), `date_from`, `date_to` (ISO date range), `location` (substring match on location name).

Update `event_feed` and `event_feed_count` in `src/db/events.rs` to accept filter params.

### 5. Register migration and routes

---

## Files

| File | Change |
|------|--------|
| `migrations/005_event_rsvps.sql` | New |
| `src/db/event_rsvps.rs` | New |
| `src/db/mod.rs` | Add module and migration |
| `src/db/events.rs` | Extend feed/count with search/filter params |
| `src/api/events.rs` | Add RSVP endpoints, search params |

---

## Verification

```bash
cargo check && cargo test
```
