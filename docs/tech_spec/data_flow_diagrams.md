## Data Flow Diagrams

### Import Flow (Bluesky/Facebook)

```
┌──────────────┐     ┌─────────────┐     ┌──────────────┐
│  External    │────▶│  Parser/    │────▶│  redb        │
│  API/ZIP     │     │  Connector  │     │  ITEMS_TABLE │
└──────────────┘     └─────────────┘     └──────────────┘
                            │
                            ▼
                     ┌─────────────┐
                     │  Iroh       │
                     │  Blobs      │
                     │  (media)    │
                     └─────────────┘
```

**Process:**
1. Connector fetches/parses external data
2. Media downloaded → stored in Iroh Blobs (returns hash)
3. Metadata + blob hashes → stored in redb `ITEMS_TABLE`
4. Item is queryable locally, media is P2P-synced

---

### Vault File Upload Flow

```
┌──────────────┐     ┌─────────────┐     ┌──────────────┐
│  User        │────▶│  Iroh       │────▶│  Iroh        │
│  File        │     │  Blobs      │     │  Docs        │
└──────────────┘     │  (content)  │     │  (metadata)  │
                     └─────────────┘     └──────────────┘
```

**Process:**
1. File bytes → stored in Iroh Blobs (returns hash)
2. Thumbnail generated → stored in Iroh Blobs (returns hash)
3. `VaultFile` metadata (name, size, hashes, tags) → stored in Iroh Docs
4. File is immediately P2P-synced to connected peers

---

### P2P Message Flow

```
┌──────────────┐     ┌─────────────┐     ┌──────────────┐
│  Remote      │────▶│  Iroh       │────▶│  redb        │
│  Peer        │     │  Connection │     │  MESSAGES_   │
│              │     │             │     │  TABLE       │
└──────────────┘     └─────────────┘     └──────────────┘
                            │
                            ▼
                     ┌─────────────┐
                     │  Frontend   │
                     │  Event      │
                     └─────────────┘
```

**Process:**
1. Incoming P2P connection accepted
2. Message received via bidirectional stream
3. Message persisted to redb `MESSAGES_TABLE`
4. Frontend notified via Tauri event
5. Message queryable from local DB

---
