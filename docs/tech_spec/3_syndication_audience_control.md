## 3. Syndication & Audience Control

### 3.1 Syndication Model

Items have explicit syndication status to prevent accidental spam:
- **LocalOnly:** Stored in vault, never posted externally (default for imports)
- **PendingSyndication:** Queued for posting
- **Syndicated:** Posted to external network (stores AT URI or ActivityPub ID)

**Import Behavior:**
- Archives import as `LocalOnly` by default
- User can opt-in to "Post to Wall on Import" which queues items as `PendingSyndication`
- Syndication happens via background job, respecting rate limits
- Consider a "Memory" post type that signals "this is from my archive"

**⚠️ Bluesky Note:** Backdating `createdAt` doesn't prevent posts from appearing in followers' timelines *now*. True backfill without notification may require `com.atproto.repo.applyWrites` batch operations or explicit "Memory/Archive" post semantics.

### 3.2 Audience Circles

Posts can be scoped to specific audiences:
- **Public:** Syndicated to all connected networks
- **P2P Only:** Shared only with direct P2P contacts
- **Circles:** User-defined groups (e.g., "Close Friends", "Family", "Work")

### 3.3 Contextual Syndication (Smart Publisher)

Outbound posts are routed based on content type:
- **Short Text:** Broadcasts natively to Bluesky/Mastodon
- **High-Res Media:** Stored locally via P2P, "Keyhole" preview (low-res thumbnail + secure link) syndicated externally
- **Long-Form:** Posted as Article with preview card
