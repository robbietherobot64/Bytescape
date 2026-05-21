## 10. Systems Interaction Diagram — Current Implementation

```mermaid
sequenceDiagram
    participant U as User
    participant L as React Lens
    participant S as Zustand Stores
    participant I as Tauri IPC
    participant E as Rust Engine
    participant DB as redb
    participant IR as Iroh (P2P)
    participant BK as Bluesky API

    Note over U,BK: === Feed Load (Cold Start) ===
    U->>L: Opens Feed tab
    L->>S: Check feed cache (120s TTL)
    S-->>L: Cache MISS
    L->>I: invoke("get_timeline_unified")
    I->>E: Deserialize args
    E->>E: Check FeedCache (30s TTL)
    E->>BK: GET /xrpc/app.bsky.feed.getTimeline
    BK-->>E: JSON response
    E->>E: Parse → BytescapeItem[]
    E->>DB: Save to ITEMS_TABLE
    E-->>I: Serialize result
    I-->>L: FeedEntry[]
    L->>S: Update feed cache
    loop For each media_blob
        L->>I: invoke("resolve_blob_url")
        I->>E: Check blob_cache/
        E->>IR: get_blob(hash) if not cached
        IR-->>E: bytes
        E->>E: Write to blob_cache/{hash}.ext
        E-->>I: http://127.0.0.1:{port}/{hash}.ext
        I-->>L: URL string
    end
    L->>U: Render FeedEntryCard × N

    Note over U,BK: === Archive Import ===
    U->>L: Drop ZIP file
    L->>I: invoke("import_archive_auto", path)
    I->>E: Detect format
    E->>E: Parse ZIP → posts + media
    loop For each media file
        E->>IR: store_blob(bytes) → hash
        IR-->>E: blob hash
        E->>IR: generate_thumbnail → store_blob
    end
    E-->>I: ImportedArchive (pending)
    I-->>L: Show audit terminal
    U->>L: Click "Import"
    L->>I: invoke("commit_memories")
    I->>E: Assign Willow paths
    E->>DB: Batch insert ITEMS_TABLE
    E->>DB: Write WILLOW_WRITE_PARITY
    E-->>I: Success
    I-->>L: Navigate to Feed

    Note over U,BK: === P2P Chat ===
    U->>L: Type message, click Send
    L->>I: invoke("send_p2p_chat_message")
    I->>E: Connect to peer via Iroh
    E->>IR: endpoint.connect(node_id, "bytescape/1.0")
    IR-->>E: QUIC connection
    E->>E: Send CHAT_MESSAGE
    E->>DB: Save to VAULT_MESSAGES_TABLE
    E-->>I: Success
    I-->>L: Optimistic UI update
```

---
