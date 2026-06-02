# Sprint 38 — Exchange Framework

**Target:** `backend-executor` + `frontend-executor` | **Files:** `bytescape-server/` + `bytescape-frontend/`

## Background

Exchange is a classifieds/marketplace tab with listings, categories, and basic offer/want distinction. Similar to a Craigslist or fediverse marketplace. This sprint builds the data model, API, and a tab screen.

## Backend Changes (`backend-executor`)

### 1. Migration

**File:** `migrations/023_exchange.sql` (NEW)

```sql
CREATE TABLE IF NOT EXISTS exchange_listings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    listing_type TEXT NOT NULL DEFAULT 'offer',  -- 'offer' or 'want'
    category TEXT NOT NULL DEFAULT 'other',        -- e.g. electronics, furniture, services, free
    price_cents BIGINT,                            -- NULL = free/trade
    currency TEXT DEFAULT 'USD',
    location TEXT,
    tags TEXT[] DEFAULT '{}',
    image_urls TEXT[] DEFAULT '{}',
    status TEXT NOT NULL DEFAULT 'active',         -- 'active', 'pending', 'sold', 'expired'
    view_count INTEGER DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS exchange_messages (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    listing_id UUID NOT NULL REFERENCES exchange_listings(id) ON DELETE CASCADE,
    sender_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    recipient_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    content TEXT NOT NULL,
    read BOOLEAN DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_exchange_listings_category ON exchange_listings(category);
CREATE INDEX IF NOT EXISTS idx_exchange_listings_type ON exchange_listings(listing_type);
CREATE INDEX IF NOT EXISTS idx_exchange_listings_status ON exchange_listings(status);
CREATE INDEX IF NOT EXISTS idx_exchange_listings_created ON exchange_listings(created_at DESC);
CREATE INDEX IF NOT EXISTS idx_exchange_msgs_listing ON exchange_messages(listing_id);
```

Register in `src/db/mod.rs` as migration 023, `pub mod exchange;`

### 2. Database layer

**File:** `src/db/exchange.rs` (NEW)

Listing CRUD + message CRUD. Follow existing DB patterns (FromRow, create/find/list methods).

### 3. API routes

**File:** `src/api/exchange.rs` (NEW)

```
GET    /api/exchange/listings?category=&type=&offset=0&limit=20  — browse listings
POST   /api/exchange/listings  — create listing {title, description, listing_type, category, price_cents?, location?, tags[], image_urls[]}
GET    /api/exchange/listings/{id}  — get listing detail + messages if owner
PUT    /api/exchange/listings/{id}  — update status (owner only)
DELETE /api/exchange/listings/{id}  — delete listing (owner only)
POST   /api/exchange/listings/{id}/messages  — send message to listing owner {content}
GET    /api/exchange/listings/{id}/messages  — get messages (owner only)
GET    /api/exchange/messages/inbox  — list all received messages
```

Register in `src/api/mod.rs`: `pub mod exchange;` + `.merge(exchange::routes())`

## Frontend Changes (`frontend-executor`)

### 4. Exchange tab screen

**File:** `screens/ExchangeScreen.tsx` (NEW)

```tsx
// 3-column layout (280px | 1fr | 300px)
// Left: category sidebar + listing type filter (offer/want/all)
// Center: listing cards (title, price, location, category badge, thumbnail)
// Click listing → detail modal with description, images, contact button
// Top: "Create Listing" button
// Right: user's listings + inbox messages
```

### 5. Register tab + API + styles

**File:** `App.tsx` — add `{ id: 'exchange', label: 'Exchange' }`
**File:** `api.ts` — add `exchangeApi` with list/create/get/update/delete/message methods
**File:** `styles.css` — exchange cards, listing detail, messaging styles

## Files to Modify

| File | Change |
|------|--------|
| `migrations/023_exchange.sql` | **(NEW)** exchange_listings + exchange_messages |
| `src/db/exchange.rs` | **(NEW)** Listing + Message CRUD |
| `src/db/mod.rs` | Add pub mod + migration |
| `src/api/exchange.rs` | **(NEW)** REST endpoints |
| `src/api/mod.rs` | Register exchange routes |
| `src/screens/ExchangeScreen.tsx` | **(NEW)** Exchange UI |
| `src/App.tsx` | Add Exchange tab |
| `src/utils/api.ts` | Add exchangeApi |
| `src/styles.css` | Exchange styles |

## Verification

```bash
cd bytescape-server && cargo clippy -- -D warnings && cargo test
cd bytescape-frontend && npx tsc --noEmit && npm run build
```

## Boundaries

- No ActivityPub federation for listings yet
- No payment integration
- No image upload from exchange (reuse media upload endpoint)
- Messages are simple text (no chat-style real-time)
- Categories are static strings (no admin-configurable category system)
