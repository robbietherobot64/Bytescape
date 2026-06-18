# Sprint 43a — Profile Polish: Feed Filter Backend Fix

**Target:** `backend-executor` | **Directory:** `bytescape-server/`

## Background

The ROADMAP lists a known issue: **"Profile feed filters — filters render but don't actually filter the displayed posts."**

The root cause is in `src/api/profile.rs` in the `public_feed` handler. It fetches local posts from Postgres with `source_filter` and `date_from`/`date_to`, but then appends external posts (Bluesky and Mastodon) fetched via their APIs **without applying those same filters**. The result: selecting "Bluesky" source shows correctly-filtered local posts (usually zero) plus ALL Bluesky posts regardless of date range. Selecting a date range shows local posts in range + all external posts.

## Required Changes

### 1. Apply source and date filtering to external posts

**File:** `src/api/profile.rs:551-607`

After fetching external posts (Bluesky `bsky_posts`, Mastodon posts added to `all_posts`), apply filtering **before** inserting them into `all_posts`.

For Bluesky (lines ~551-591):
```rust
// After the bsky_posts vec is populated (both DPoP and fallback):
// Filter by source and date range
if source_filter.map(|s| s != "bluesky").unwrap_or(false) {
    bsky_posts.clear(); // exclude all Bluesky if filtering by a different source
} else if source_filter.is_none() || source_filter == Some("bluesky") {
    // keep them (unless date filter removes)
} else {
    bsky_posts.clear();
}

// Apply date range
if date_from.is_some() || date_to.is_some() {
    bsky_posts.retain(|p| {
        let created = p.created_at.parse::<chrono::DateTime<chrono::Utc>>();
        match created {
            Ok(ts) => {
                let mut keep = true;
                if let Some(df) = date_from { if ts < df { keep = false; } }
                if let Some(dt) = date_to { if ts > dt { keep = false; } }
                keep
            }
            Err(_) => true, // parse failed — keep to avoid losing data
        }
    });
}
all_posts.extend(bsky_posts);
```

For Mastodon (lines ~593-603):
```rust
// After the Mastodon posts are fetched and normalized
let mut mdn_posts: Vec<FeedPost> = Vec::new();
for item in arr {
    if let Some(post) = normalize_mastodon_post(item) {
        mdn_posts.push(post);
    }
}

// Apply source and date filtering
if source_filter.map(|s| s != "mastodon").unwrap_or(false) {
    mdn_posts.clear();
}
if date_from.is_some() || date_to.is_some() {
    mdn_posts.retain(|p| {
        let created = p.created_at.parse::<chrono::DateTime<chrono::Utc>>();
        match created {
            Ok(ts) => {
                let mut keep = true;
                if let Some(df) = date_from { if ts < df { keep = false; } }
                if let Some(dt) = date_to { if ts > dt { keep = false; } }
                keep
            }
            Err(_) => true,
        }
    });
}
all_posts.extend(mdn_posts);
```

## Files to Modify

| File | Change |
|------|--------|
| `src/api/profile.rs:551-591` | Add source/date filtering to Bluesky posts before extending `all_posts` |
| `src/api/profile.rs:593-603` | Add source/date filtering to Mastodon posts before extending `all_posts` |

## Verification

```bash
cd bytescape-server
cargo check
cargo test
```

### Manual verification:
1. Open a profile with linked Bluesky + local posts
2. Select "Bluesky" source in the Posts tab filter → only Bluesky posts shown
3. Select "Bytescape" source → only local posts shown
4. Select a date range → only posts in that range shown (including Bluesky and local)
5. Select "Mastodon" source → only Mastodon posts shown

## Boundaries

- Do NOT modify the DB layer (`db/posts.rs` filtering is already correct for local posts)
- Do NOT touch the widget grid, theme editor, or profile layout
- Do NOT modify the feed API (`api/feed.rs`)
- Do NOT change external API request sizes or pagination

## Post-Sprint Handoff

Update ROADMAP.md: remove "Profile feed filters" from Known Issues.
