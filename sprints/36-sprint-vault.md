# Sprint 36 — Vault / Media Gallery Framework

**Target:** `backend-executor` + `frontend-executor` | **Files:** `bytescape-server/` + `bytescape-frontend/`

## Background

The Vault is meant to be a file-first media browser showing all media a user has uploaded or been tagged in. The backend has route stubs (`src/api/vault.rs:6-10` returns "TODO"), the `media` table is fully populated with `vault()` query builder (`src/db/media.rs:102-123`), and a migration exists. This sprint builds the MVP: backend endpoints return actual data, frontend adds a Vault tab with a grid gallery.

## Backend Changes (`backend-executor`)

### 1. Implement vault API endpoints

**File:** `src/api/vault.rs`

Replace the stubs with real handlers:

```rust
// vault_index — GET /api/vault?limit=20&offset=0&source=
// Returns paginated media items for the authenticated user
async fn vault_index(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<VaultQuery>,
) -> Result<Json<VaultResponse>, AppError> {
    let user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    let limit = query.limit.unwrap_or(20).min(100);
    let offset = query.offset.unwrap_or(0);
    let items = db::media::MediaRow::vault(&state.db, user_id, limit, offset, query.source.as_deref()).await?;
    let views: Vec<MediaView> = items.into_iter().map(|m| MediaView {
        id: m.id.to_string(),
        storage_url: m.storage_url,
        thumbnail_url: m.thumbnail_url,
        mime_type: m.mime_type,
        width: m.width,
        height: m.height,
        alt_text: m.alt_text,
        file_size: m.file_size,
        created_at: m.created_at.to_rfc3339(),
    }).collect();
    Ok(Json(VaultResponse { items: views, has_more: views.len() >= limit as usize }))
}

// media_detail — GET /api/vault/media/{id}
// Returns full media record
async fn media_detail(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<MediaView>, AppError> {
    let _user_id = extract_user_id(&headers, &state.config.jwt_secret)?;
    // Find by ID - need a query for this
    let row = sqlx::query_as::<_, db::media::MediaRow>(
        "SELECT * FROM media WHERE id = $1"
    ).bind(id).fetch_optional(&state.db).await?.ok_or_else(|| AppError::NotFound("Media not found".into()))?;
    Ok(Json(MediaView { ... }))
}
```

Add needed structs and imports. The `extract_user_id` helper needs adding (copy from `rss.rs:20-28`).

**No migration needed** — media table already exists with all fields.

## Frontend Changes (`frontend-executor`)

### 2. Add Vault tab and screen

**File:** `screens/VaultScreen.tsx` (NEW)

Create a grid gallery of the user's media:
```tsx
import { useState, useEffect } from 'react';
import { api } from '../utils/api';

interface MediaItem {
  id: string; storage_url: string; thumbnail_url: string | null;
  mime_type: string; width: number | null; height: number | null;
  alt_text: string | null; file_size: number | null; created_at: string;
}

export default function VaultScreen() {
  const [items, setItems] = useState<MediaItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [lightbox, setLightbox] = useState<string | null>(null);
  useEffect(() => { loadVault(); }, []);
  const loadVault = async () => {
    try { const d = await api<{items:MediaItem[]}>('/api/vault'); setItems(d.items); }
    catch {} finally { setLoading(false); }
  };
  // ... grid gallery rendering, lightbox on click
}
```

### 3. Register Vault tab in App.tsx

**File:** `src/App.tsx` — add Vault tab after Chat:
```tsx
import VaultScreen from './screens/VaultScreen';
// In tab list: { id: 'vault', label: 'Vault' }
// In render: case 'vault': return <VaultScreen />
```

### 4. Add Vault tab CSS

**File:** `src/styles.css` — add `.vault-screen`, `.vault-grid`, `.vault-item`, `.vault-lightbox` styles.

### 5. Add vault API to api.ts

```typescript
export const vaultApi = {
  list: (limit?: number, offset?: number) => api<{items: MediaItem[]; has_more: boolean}>(`/api/vault?limit=${limit||20}&offset=${offset||0}`),
  detail: (id: string) => api<MediaItem>(`/api/vault/media/${id}`),
};
```

## Files to Modify

| File | Change |
|------|--------|
| `bytescape-server/src/api/vault.rs` | Implement real handlers replacing stubs |
| `bytescape-server/src/api/mod.rs` | No change (already registered) |
| `bytescape-frontend/src/screens/VaultScreen.tsx` | **(NEW)** Media grid gallery |
| `bytescape-frontend/src/App.tsx` | Add Vault tab registration |
| `bytescape-frontend/src/utils/api.ts` | Add vaultApi object |
| `bytescape-frontend/src/styles.css` | Vault grid + lightbox styles |

## Verification

```bash
# Backend
cd bytescape-server && cargo clippy -- -D warnings && cargo test

# Frontend
cd bytescape-frontend && npx tsc --noEmit && npm run build
```

## Boundaries

- Vault is read-only gallery (no upload management in MVP)
- No Iroh integration (use existing S3/local file storage)
- Lightbox reuses existing lightbox styles from PostCard
- Do NOT touch widget grid, events, chat, or feed
