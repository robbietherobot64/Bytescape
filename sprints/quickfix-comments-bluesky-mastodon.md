# Quick Fix — Bluesky + Mastodon Comment Threads

**Target:** `backend-executor` | **File:** `bytescape-server/src/api/feed.rs`

## Bug
`post_comments` handler (`feed.rs:1176`) returns empty `vec![]` for any source other than "lemmy". The frontend correctly sends source=bluesky/mastodon, but backend rejects them.

## Fix

Modify `post_comments` (around line 1171) to add branches for Bluesky and Mastodon:

**Bluesky thread fetch:**
```rust
"bluesky" => {
    // Bluesky thread URI is in post.url or post.thread_id
    // Call GET https://public.api.bsky.app/xrpc/app.bsky.feed.getPostThread?uri={at_uri}
    // Parse thread.replies array into CommentItem
}
```

**Mastodon context fetch:**
```rust
"mastodon" => {
    // Mastodon status context API: GET /api/v1/statuses/{id}/context
    // Need the original status ID from post.id or post.cid
    // Parse descendants array into CommentItem
}
```

Follow existing patterns in `feed.rs` — look at `lemmy` branch for structure. The CommentItem type already exists in the same file.

## Verification
```bash
cd bytescape-server && cargo clippy && cargo test
```

Return: modified code snippet and build result.