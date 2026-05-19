# Sprint v27: Forums Feature Parity — Systems Architecture

## Objective
Define the architecture to bring Forums (Lemmy, mbin, PieFed — collectively "forums") to feature parity with Mastodon and Bluesky within Bytescape. This covers feed integration, media rendering, feed filtering, and user following.

## Terminology
- **Forums** = user-facing label for Lemmy, mbin, and PieFed content.
- **Threadiverse** = internal/code-level term (connectors, commands, types).

## Architecture Decisions

### AD-1: Feed Integration into Unified Timeline
Forums content MUST flow through the existing `get_timeline` / `get_timeline_unified` pipeline in `import.rs`. The backend will:
1. Check for linked forum accounts in the keychain (protocol = "lemmy" | "mbin" | "piefed").
2. For each linked account, fetch their subscribed feed in parallel alongside Bluesky/Mastodon.
3. Normalize results into `FeedEntry` (already done for Lemmy in `connectors/lemmy.rs`).
4. Merge into the unified timeline sorted by timestamp.

### AD-2: Feed Tab / Filter for Forums
Add a new `FeedTab` value: `'forums'`.
- When active, the frontend filters `FeedEntry.source` to `['lemmy', 'mbin', 'piefed']`.
- The "All" tab continues to show everything including forum posts.
- The tab label should be "Forums" with a 📋 emoji.

### AD-3: Media Handling
Forum posts can contain:
- **Images**: Direct URL links (`.jpg`, `.png`, `.gif`, `.webp`) — already partially handled.
- **Videos**: Direct URL links or embedded players — map to `media_kinds: ["video"]`.
- **Thumbnails**: Lemmy provides `thumbnail_url` on posts — use as `media_thumbnails`.
- **External links**: `post.url` when not media — map to `link_url`/`link_title`/`link_description`.

The existing `FeedEntryCard` image/video rendering pipeline handles these fields; no new rendering code is needed if the connector populates them correctly.

### AD-4: Following Users
Forums don't have a direct "follow user" concept like Bluesky/Mastodon. Instead:
- **Subscribe to Community**: The primary action. Backend exposes `subscribe_lemmy_community` command.
- **Follow User** (ActivityPub): Lemmy users are ActivityPub actors. The existing AP follow infrastructure could be extended, but this is out of scope for v27. Mark as "Coming soon" in the UI.

### AD-5: JWT Session Persistence
Forum JWTs must be stored securely in the keychain. Extend `AuthData` or use a new `forum_sessions: HashMap<String, ForumSession>` stored alongside existing session data. Each `ForumSession` holds:
```rust
struct ForumSession {
    protocol: String,     // "lemmy", "mbin", "piefed"
    instance: String,     // "lemmy.ml"
    jwt: String,          // auth token
    username: String,
    linked_at: u64,
}
```

### AD-6: File Placement
| New/Modified File | Purpose |
|---|---|
| `connectors/lemmy.rs` | Extend with community subscribe, improved media detection |
| `connectors/mbin.rs` | Implement full feed fetch + auth |
| `connectors/piefed.rs` | Implement full feed fetch + auth |
| `commands/threadiverse.rs` | Add `subscribe_lemmy_community`, `fetch_forums_feed` |
| `import.rs` | Add forum fetch alongside Bluesky/Mastodon in `get_timeline` |
| `types/index.ts` | Add `'forums'` to `FeedTab` |
| `hooks/useUnifiedFeed.ts` | Handle `'forums'` tab data fetching |
| `components/feed/FeedEntryCard.tsx` | Ensure community badge renders for forum posts |

## Guardrails
- All new backend code goes in `commands/threadiverse.rs` or `connectors/*.rs`. **Do not add to import.rs** except the 10-line forum fetch block in `get_timeline`.
- Forum JWT tokens must never be logged in production builds.
- Network requests must have 10s timeouts.
