## 2. Data Architecture: The Willow Vault

All data is normalized into a hierarchical, path-based structure inspired by the [Willow Protocol](https://willowprotocol.org/). This enables file-manager-style browsing and P2P sync.

### 2.1 Willow Data Model

Data is organized in a 3-dimensional coordinate system:

| Dimension | Purpose | Bytescape Usage |
|-----------|---------|-----------------|
| **Namespace** | Top-level vault isolation | One per user vault |
| **Subspace** | Per-author data separation | User's own content vs imported sources |
| **Path** | Hierarchical addressing | `/{source}/{type}/{year}/{month}/{id}` |
| **Timestamp** | Version ordering | Original post timestamp (microseconds) |

**Path Schema:**
```
/{source}/{item_type}/{year}/{month}/{content_hash}

Examples:
/bluesky/status/2024/06/abc123...
/facebook/gallery/2023/12/vacation/def456...
/import/article/2022/03/ghi789...
```

**Rust crate:** `willow_25` from [earthstar-project/willow-rs](https://github.com/earthstar-project/willow-rs) provides ready-to-use types (Entry, Path, Area) with ed25519 signatures and BLAKE3 hashing.

### 2.2 The BytescapeItem Schema
The Vault stores three primary data types, each mapped to Willow entries:

1.  **Short Text (Status):** Microblogging posts (Bluesky, Mastodon).
2.  **Media Content (Gallery):** Visual posts (Instagram, Facebook Albums).
3.  **Link/Metadata (Article):** Long-form content (RSS, Substack).

Each item includes:
- `path`: Hierarchical location (`/{source}/{type}/{date}/{id}`)
- `subspace_id`: Author identity (user's key or source identifier)
- `timestamp`: Original creation time (microseconds)
- `payload_digest`: Content hash (for media: Iroh blob hash)
- `syndication_status`: `LocalOnly` | `PendingSyndication` | `Syndicated { at_uri }`

### 2.3 The Data Vault UI

The Vault is presented as a **file-manager interface**:
- **Browse by Source:** Folders for Facebook, Bluesky, Instagram, etc.
- **Browse by Type:** Filters for Status, Gallery, Article
- **Browse by Date:** Year → Month → Day hierarchy
- **Rich Media Preview:** Thumbnails, video playback, article rendering
- **Export:** Any item or folder can be exported as standard formats

### 2.4 Ingestion Pipeline
- **Live Bridge:** Real-time fetching from connected networks (Bluesky, ActivityPub).
- **Archive Importer:** Offline extraction for GDPR exports (Facebook JSON, etc.). 
  - Chunks media into Iroh blobs
  - Generates WebP thumbnails
  - Assigns Willow paths based on source and date
  - Default syndication: `LocalOnly`

### 2.5 Spatial Profile Discovery
Bytescape replaces algorithmic discovery with **spatial, graph-based exploration** — navigating the decentralized web the way hyperlinks worked on the old web.

- **Profile Graph Traversal:** Each user profile contains a manually curated list of links to other profiles, webrings, and communities. Users discover new people by following these links, not by algorithmic injection.
- **No Trending, No Explore:** The system has no discovery feed. Finding new people requires actively visiting profiles, subscribing to a hashtag, or following a webring link.
- **Webring Navigation:** Users publish a `com.platform.webring.member` Lexicon record to their local PDS pointing to a shared AT-URI. AppView indexers (see §7.3) stitch these independent records into a navigable loop or unified forum feed.
- **Network State Events:** The unified feed also surfaces **network state changes** — a contact updating their profile theme, joining a new webring, or publishing a new archive import — creating ambient awareness of the social graph without algorithmic injection.
