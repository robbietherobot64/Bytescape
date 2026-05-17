## 1. System Topology — Actual vs. Planned

The diagram below reflects the **actual, verified implementation state** as of this audit. Dashed lines indicate designed-but-unimplemented pathways.

```mermaid
flowchart TD
    subgraph External ["External Data Sources"]
        BSKY["Bluesky<br/>(AT Protocol)"]
        FB["Facebook Archive<br/>(HTML + JSON ZIP)"]
        IG["Instagram Archive<br/>(JSON ZIP)"]
        AP_EXT["ActivityPub Fediverse<br/>(Mastodon/Lemmy)"]
        RSS_EXT["RSS/Atom Feeds"]
    end

    subgraph Engine ["The Engine: src-tauri/src/ (Rust)"]
        direction TB
        AUTH["Auth Layer<br/>OAuth (DPoP/PKCE) + App Password"]
        CONN["Connectors<br/>bluesky.rs (2,072L)<br/>facebook.rs (2,675L)<br/>instagram.rs (507L)"]
        INGEST["Ingest Pipeline<br/>Normalize → BytescapeItem<br/>Assign Willow paths"]
        DB["redb (13 tables)<br/>Items · Messages · Contacts<br/>Peers · Collab · Profile"]
        SYNC["SyncManager<br/>Iroh Docs · Blobs · Gossip"]
        PROTO["P2P Protocol<br/>bytescape/1.0 ALPN<br/>PING · PROFILE · CHAT · FEED"]
        SYND["Syndication Worker<br/>syndicate_vault_item"]
        COLLAB["Collab Engine<br/>Yrs (Yjs) CRDT"]
        CACHE["Feed Cache<br/>TTL: 30s timeline, 5m feeds"]
        MEDIA["Media Server<br/>localhost Warp (blob_cache/)"]
        CMDS["110+ Tauri Commands<br/>IPC Bridge → Frontend"]
    end

    subgraph Lens ["The Lens: src/ (React/TypeScript)"]
        direction TB
        FEED["Feed Screen<br/>All · Following · Subscribed · You"]
        CHAT["Chat Screen<br/>Bluesky · P2P · Archives"]
        VAULT["Vault Screen<br/>File Manager + Media Viewer"]
        PROFILE["Profile System<br/>Builder (GrapesJS) + Renderer"]
        SOCIAL["Social Screen<br/>Friends · Peers · Browser"]
        IMPORT["Import Screen<br/>+ Audit Terminal"]
        BROWSER["WebView Screen<br/>(compiles, runtime broken)"]
        COMPOSE["ComposeBox<br/>Rich text · @mentions · #tags<br/>Link preview · Multi-target"]
        THEME["Theme Engine<br/>4 themes · 21 CSS vars<br/>Custom BG · Per-color picker"]
        STORES["Zustand (6 stores)<br/>Auth · UI · Nav · Feed · Peers · Theme"]
    end

    %% Solid connections (implemented)
    BSKY -->|"OAuth + App-PW"| AUTH
    BSKY -->|"Timeline / Feeds / DMs"| CONN
    FB -->|"ZIP parse (HTML+JSON)"| CONN
    IG -->|"ZIP parse (JSON)"| CONN
    CONN --> INGEST
    INGEST -->|"BytescapeItem + path"| DB
    INGEST -->|"Media bytes → hash"| SYNC
    DB <-->|"Tauri IPC (JSON)"| CMDS
    SYNC <-->|"Blob store/retrieve"| CMDS
    CMDS <-->|"invoke() / listen()"| STORES
    STORES --> FEED & CHAT & VAULT & PROFILE & SOCIAL & IMPORT
    PROTO <-->|"QUIC / NAT traversal"| SYNC
    SYND -->|"createRecord"| BSKY
    COLLAB <-->|"Yrs state"| DB
    CACHE --> CMDS
    MEDIA -->|"http://127.0.0.1:{port}"| FEED & VAULT

    %% Dashed connections (not yet implemented)
    AP_EXT -.->|"A1.2: Not connected"| CONN
    RSS_EXT -.->|"A4.2: Not connected"| CONN
    SYND -.->|"A1.2: AP syndication"| AP_EXT

    classDef engine fill:#2d5016,stroke:#4a8c28,stroke-width:2px,color:#fff;
    classDef lens fill:#1a3a5c,stroke:#2980b9,stroke-width:2px,color:#fff;
    classDef external fill:#4a2040,stroke:#8e44ad,stroke-width:2px,color:#fff;
    classDef broken fill:#5c1a1a,stroke:#c0392b,stroke-width:2px,color:#fff;
    class AUTH,CONN,INGEST,DB,SYNC,PROTO,SYND,COLLAB,CACHE,MEDIA,CMDS engine;
    class FEED,CHAT,VAULT,PROFILE,SOCIAL,IMPORT,COMPOSE,THEME,STORES lens;
    class BSKY,FB,IG,AP_EXT,RSS_EXT external;
    class BROWSER broken;
```

### Key Observations from Topology

1. **Bluesky is the only live external protocol.** ActivityPub has scaffold code (7 modules, ~1,271 lines) but no live connection. RSS is not started.
2. **The Tauri IPC bridge is the single chokepoint.** All 110+ commands serialize as JSON strings over the Tauri IPC channel — there is no streaming, no binary protocol, no batching.
3. **P2P is operational but siloed.** Iroh handles blob storage, doc sync, and the custom `bytescape/1.0` protocol for peer chat/feeds, but the Iroh layer and the redb layer don't share transactional boundaries — orphan states are possible.
4. **The frontend has no router.** All navigation is Zustand-driven. `wouter` is installed as a dependency but never imported.

---
