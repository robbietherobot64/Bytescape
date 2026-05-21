## Overview

Bytescape uses a **dual-storage architecture**:

| Storage | Purpose | Sync | Location |
|---------|---------|------|----------|
| **redb** | Local indexes, cache, user preferences | ❌ No sync | `$APPDATA/db.redb` |
| **Iroh Blobs** | Media files (images, videos) | ✅ P2P synced | `$APPDATA/sync/blobs/` |
| **Iroh Docs** | Vault file metadata, P2P documents | ✅ P2P synced | `$APPDATA/sync/docs.db` |

---
