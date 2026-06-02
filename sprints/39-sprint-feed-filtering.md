# Sprint 39 — Feed Filtering: Comments, Reposts, Quote Posts

**Target:** `backend-executor` + `frontend-executor`

## Background

Three related feed issues discovered during testing:
1. **Comments appear as standalone posts** — Bluesky/Mastodon replies are pulled into the main feed as individual items, out of context
2. **Reposts/boosts missing from feed** — The feed sync code doesn't fetch or display reposted/boosted content
3. **Quote posts don't show as quotes** — When they do appear, they look like regular posts without the "quoted @handle" notation

## Backend Changes (`backend-executor`)

### 1. Filter out reply posts from feed sync

**Files:** `src/api/feed.rs` (Bluesky sync), `src/oauth/bluesky.rs` (feed fetch), `src/oauth/mastodon.rs` (timeline fetch)

**Bluesky:** In `bluesky.rs` where `getAuthorFeed` is called, each returned `feed` item has a `post` with an optional `reply` field. If `post.record.reply` exists, this is a reply/comment — skip it (don't create a feed item).

**Mastodon:** In `mastodon.rs` timeline fetch, each status has `in_reply_to_id`. If non-null, skip it.

### 2. Handle reposts/boosts

**Bluesky:** In `getAuthorFeed`, some items have `reason` with type `app.bsky.feed.defs#reasonRepost` and `reason.by` showing the reposter. These should be stored as feed items with:
- `source: "bluesky"` 
- `content: [original post content]`
- Add `reposted_by: "@handle"` field to the feed item metadata

**Mastodon:** In timeline fetch, some statuses have `reblog` field (the boosted status). Store these as:
- `source: "mastodon"`
- `content: [reblog.content]`
- Add `boosted_by: "@acct"` field

### 3. Handle quote posts

**Bluesky:** Posts with `embed` of `$type: app.bsky.embed.record` are quote posts. The embed has `record.uri` pointing to the quoted post. Add `quoted_post_uri` to feed item metadata.

**Mastodon:** Some instances support quote posts with `quote_id` or similar. Check for `quote` field in status.

## Frontend Changes (`frontend-executor`)

### 4. Repost/boost notation in PostCard

Add a repost banner at the top of PostCard when `reposted_by` or `boosted_by` is present:
```tsx
{post.reposted_by && (
  <div className="repost-banner">🔁 Reposted by {post.reposted_by}</div>
)}
{post.boosted_by && (
  <div className="boost-banner">🔄 Boosted by {post.boosted_by}</div>
)}
```

### 5. Quote post notation

When `quoted_post_uri` is present, show a quote card inside the post:
```tsx
{post.quoted_post_uri && (
  <div className="quote-card">
    <div className="quote-label">💬 Quoted post</div>
    <div className="quote-handle">{extractHandleFromUri(post.quoted_post_uri)}</div>
  </div>
)}
```

### 6. Add reply composer to thread view

In the expanded comments section of PostCard, add a text input + "Reply" button at the bottom:
```tsx
<div className="comment-composer">
  <textarea placeholder="Write a reply..." />
  <button onClick={handleReply}>Reply</button>
</div>
```
Backend endpoint: `POST /api/feed/comments` with `{post_id, source, content, parent_reply_id?}`

## Files to Modify

| File | Change |
|------|--------|
| `src/oauth/bluesky.rs` | Skip reply posts in feed sync; extract repost info; extract quote post URIs |
| `src/oauth/mastodon.rs` | Skip reply statuses in timeline; extract boost info |
| `src/api/feed.rs` | Store repost/boost metadata; store quote post URIs |
| `src/components/PostCard.tsx` | Add repost/boost banner, quote card, reply composer |
| `src/styles.css` | `.repost-banner`, `.boost-banner`, `.quote-card`, `.comment-composer` |

## Verification
```bash
cd bytescape-server && cargo clippy -- -D warnings && cargo test
cd bytescape-frontend && npx tsc --noEmit && npm run build
```

## Boundaries
- Don't modify the reaction system
- Don't change the feed layout/columns
- Only filter at the sync level, not the DB query level (so if someone directly bookmarks a reply URL it still works)