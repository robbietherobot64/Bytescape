## 5. Data Flow Analysis — Critical Paths

### 5.1 Feed Rendering Path (Latency-Critical)

```
User opens Feed tab
    → useUnifiedFeed checks feed cache store (120s TTL)
        → Cache HIT: render immediately, background refresh
        → Cache MISS:
            → invoke("get_timeline_unified") — Rust
                → Check FeedCache (30s TTL timeline, 5m saved feeds)
                    → API Cache HIT: return cached
                    → API Cache MISS:
                        → SHARED_CLIENT.get(bsky API) — HTTP
                        → Parse response → BytescapeItem[]
                        → Save to redb ITEMS_TABLE
                        → Return to frontend
            → TypeScript: adapt to FeedEntry[]
            → For each media_blob: invoke("resolve_blob_url") — individual IPC!
            → Render FeedEntryCard × N
```

**Bottleneck analysis:**
1. **Cold start:** No cache → API fetch → redb write → IPC return → blob resolution × N. Estimated: 2-5 seconds.
2. **Warm start:** Feed cache hit → immediate render. Estimated: <100ms.
3. **Tab switch:** Tab preserved in DOM (`display: none` swap). Estimated: instant.
4. **Blob resolution:** N sequential IPC calls for N images. This is the primary warm-path bottleneck.

**Recommendation:** Add a batch blob resolution command (`resolve_blob_urls(hashes: Vec<String>)`) to cut N IPC calls to 1.

### 5.2 Archive Import Path (Throughput-Critical)

```
User drops ZIP onto ImportScreen
    → Tauri drag-drop event → filesystem path
    → invoke("import_archive_auto") — Rust
        → Detect format (FB HTML / FB JSON / IG JSON)
        → Open ZIP in memory
        → Parse all posts → Vec<BytescapeItem>
        → For each media file:
            → Extract from ZIP
            → Store in Iroh Blobs → hash
            → Generate WebP thumbnail → store → hash
        → Emit progress events → frontend terminal
    → Result stored in AppState.pending_import
    → User clicks "Import"
    → invoke("commit_memories") — Rust
        → For each BytescapeItem:
            → Assign Willow path
            → Save to redb ITEMS_TABLE
            → Write parity audit to WILLOW_WRITE_PARITY
        → For each VaultMessage:
            → Save to VAULT_MESSAGES_TABLE
```

**Bottleneck analysis:**
1. **Memory:** Entire ZIP is processed before any results are returned. A 5GB archive with 10,000 photos will hold all parsed data in memory simultaneously.
2. **Thumbnail generation:** Each WebP thumbnail is generated synchronously. Image decoding + resizing + encoding is CPU-intensive.
3. **No resume/checkpoint:** If the app crashes mid-import, everything must be re-processed.

**Recommendation:** Implement chunked streaming import — process N items at a time, commit each chunk, emit progress. Use `tokio::task::spawn_blocking` for CPU-intensive thumbnail generation to avoid starving the async runtime.

### 5.3 P2P Message Path (Latency-Sensitive)

```
Peer A sends message
    → invoke("send_p2p_chat_message")
        → Iroh endpoint.connect(peer_B_node_id, "bytescape/1.0")
            → NAT traversal / relay fallback
        → Send CHAT_MESSAGE over bidirectional stream
        → Save to local VAULT_MESSAGES_TABLE
        → Return success

Peer B receives message
    → BytescapeProtocol::accept() triggered
    → Rate limit check (3 conn/peer, 60 req/min)
    → Parse CHAT_MESSAGE
    → Save to VAULT_MESSAGES_TABLE
    → Emit "p2p-message" Tauri event → frontend
    → ChatScreen event listener updates UI
```

**This path is clean.** The only concern is the lack of store-and-forward — if Peer B is offline, the send fails immediately with no retry queue. This is acceptable for now; Community Stations (Phase 5) will add relay buffering.

---
