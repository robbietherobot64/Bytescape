# Threadiverse Architecture Plan (Updated — Sprint v31)

## Context

This document was originally written before Sprint v29 (Identity-First Architecture). The v29 consolidation changed how Threadiverse works fundamentally:

- **Before v29:** Per-platform connectors (Lemmy/mbin/PieFed), separate auth flows (JWT/OAuth2/custom), modular `commands/threadiverse.rs`, `!community@instance` was a *concept*
- **After v29:** Unified AP reader, subscription model (`@user@domain`, `!community@domain`), Source enum 11→5 (no Threadiverse variant), all federation through ActivityPub
- **After v30:** Dead legacy commands removed, `eprintln!`→`tracing`, security closure (SEC-8/9/10/12)
- **After v31:** Community outbox fetching, ForumPost content kind, upvote/downvote voting, community browser UI

## Architecture (Current v31+)

### Data Flow

```
User enters "!technology@lemmy.world"
    │
    ▼
resolve_community_handle()                ← B31-5, commands/ap.rs
    │  Resolves via WebFinger → actor URL → fetches actor metadata
    ▼
Subscription created in SUBSCRIPTIONS_TABLE ← Existing v29 infrastructure
    │  address: "!technology@lemmy.world"
    │  resolved_url: "https://lemmy.world/c/technology"
    │  ap_kind: Some(ForumPost)
    ▼
fetch_subscription_outbox()               ← B31-1, reader.rs
    │  Fetches actor document → gets outbox URL → fetches collection
    ▼
parse_activities()                        ← reader.rs
    │  Detects !-prefixed subscription → ap_kind = ForumPost/ForumComment
    │  Sets community_id, community_name from subscription metadata
    ▼
BytescapeItem stored in redb (vault)
    │  source: "activitypub"
    │  ap_kind: ForumPost | ForumComment
    │  community_id: URL of community actor
    │  community_name: "technology@lemmy.world"
    │  upvote_count/downvote_count from AP object
    ▼
Feed aggregation (feed_aggregation.rs)     ← B31-2
    │  ForumPost items appear in "All" and "Groups" feed tabs
    │  Classification: classify_feed_entry → Article for forum posts
    ▼
Frontend: FeedEntryCard renders ForumPost card ← F31-2
    │  Community badge, title, body excerpt, vote buttons
    ▼
Interaction: VoteForumPost                  ← B31-3
    │  Sends AP Like/Dislike activity
    │  Tracks local voter state in VOTES_TABLE
    ▼
Frontend: EngagementBar with upvote/downvote ← F31-4
    │  Optimistic toggle, wired to vote_forum_post command
```

### Key Design Decisions

1. **No per-platform connectors.** All community access goes through `activitypub/reader.rs`. The `fetch_subscription_outbox()` function handles both `@user@domain` (personal timeline) and `!community@domain` (community outbox).

2. **`!` prefix is a Bytescape convention.** It signals to the AP reader: fetch the **community outbox** (not the user inbox). The `!` is stripped before WebFinger resolution.

3. **ForumPost/ForumComment detection.** The `parse_activity()` function determines `ApContentKind`:
   - `!`-prefixed subscription + `"Page"` object type → `ForumPost`
   - `!`-prefixed subscription + `inReplyTo` set → `ForumComment`
   - Non-community subscription → `Microblog` (existing behavior)

4. **Vote tracking is local-first.** Votes are stored in `VOTES_TABLE` (redb) and federated via AP `Like`/`Dislike` activities. The local table enables optimistic UI updates and offline resilience.

### Existing Infrastructure (from v29/v30)

| Component | Path | Purpose |
|-----------|------|---------|
| AP Reader | `activitypub/reader.rs` | Unified outbox fetching, activity parsing, BytescapeItem conversion |
| Subscription model | `models/mod.rs:Subscription` | Address format `@user@domain`, `!community@domain` |
| SUBSCRIPTIONS_TABLE | `db/mod.rs` | Persistent subscription storage |
| ContentSource | `models/mod.rs:ContentSource` | Structured source metadata with `community` field |
| ApContentKind | `models/mod.rs:ApContentKind` | `ForumPost`, `ForumComment`, `Microblog`, etc. |
| BytescapeItem fields | `models/mod.rs:BytescapeItem` | `community_id`, `community_name`, `upvote_count`, `downvote_count` |
| Feed aggregation | `commands/feed_aggregation.rs` | Unified feed with ForumPost filtering |

### New in v31

| Component | Path | Purpose |
|-----------|------|---------|
| Community outbox fetch | `reader.rs:fetch_subscription_outbox()` | Detects `!` prefix, fetches community outbox |
| ForumPost classification | `reader.rs:parse_activity()` | Maps object type + subscription type to `ApContentKind` |
| Vote system | `commands/interactions.rs:vote_forum_post()` | AP federated voting + local `VOTES_TABLE` |
| Community subscription list | `commands/feed_aggregation.rs:list_community_subscriptions()` | Query subscriptions by `!` prefix |
| Community discovery | `commands/ap.rs:resolve_community_handle()` | WebFinger-based `!community@instance` resolution |
| Subscription UI | `SubscriptionsScreen.tsx` | Input for `!community@instance` |
| ForumPost cards | `FeedEntryCard.tsx` | Community badge, title, vote buttons |
| Vote buttons | `EngagementBar.tsx` | Upvote/downvote for ForumPost items |
| Community browser | `ForumScreen.tsx` | Subscribed communities list + filtered feed |
| Nested replies | `ThreadReplies.tsx` | ForumComment rendering up to 5 levels |

## Risks

1. **AP outbox pagination:** Large communities may have thousands of items. Initial fetch fetches first page (up to 50 items). Incremental sync via `last_cursor`.

2. **Platform metadata variance:** Different fediverse platforms expose different metadata in actor objects (some have `icon`, some have `image`, some have `summary`). Handle missing fields gracefully.

3. **`!` prefix compatibility:** The `!community@instance` convention is Bytescape-specific. It must not conflict with existing fediverse handle syntax. The `!` is stripped before any WebFinger/AP calls.
