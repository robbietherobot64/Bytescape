# Sprint 37 Post-Mortem: Federated Delete

## What was done

### BS-290: Route accepts String + post type detection
- Changed `Path(post_id): Path<Uuid>` to `Path(post_id): Path<String>` in delete_post_handler
- 4-way branch: UUID → local, `at://` → Bluesky, numeric → Mastodon, `lemmy:` → Lemmy

### BS-291: Federated delete for local posts
- Queries cross_posts for the post being deleted
- For each cross_post entry, calls the platform's delete API:
  - Mastodon: `MastodonApiClient::delete_status(external_id)`
  - Bluesky: new `bluesky::delete_record()` method calling `com.atproto.repo.deleteRecord`
  - Lemmy: new `lemmy::delete_post()` method calling `/api/v3/post/delete`
- Error collection: if any remote delete fails, the local post is preserved and `{deleted: false, errors: [...]}` returned
- On full success: cross_posts rows deleted, ActivityPub Delete enqueued, local post deleted

### BS-292: Cached external post deletion
- `at://` posts: Bluesky deleteRecord via cross_posts lookup
- Numeric posts: Mastodon delete_status via cached_posts lookup
- `lemmy:` posts: Lemmy delete API
- After remote delete: removes from cached_posts table

### BS-293: Frontend error handling
- PostCard handleDelete parses JSON response
- Shows alert() on deleted:false with error details
- Shows network error on fetch failure
- Removes post from local state on success

## Code audit findings

1. **`bluesky::delete_record()` added** at src/oauth/bluesky.rs:1279 — normalizes PDS URL, calls deleteRecord xrpc endpoint with `{ repo, collection, rkey }`
2. **`lemmy::delete_post()` added** at src/oauth/lemmy.rs:206 — calls `/api/v3/post/delete` with JWT auth
3. **Delete handler is now ~190 lines** — larger than ideal but contained. Future refactor: extract platform-specific delete into trait methods.
4. **Error collection preserves local post** — per user spec, remote deletion failure keeps the local post so the user can retry.
5. **Cached post deletion uses direct SQL** — `DELETE FROM cached_posts WHERE source = $1 AND external_id = $2` because cached posts are identified by external platform IDs, not UUIDs.

## Testing instructions

### Test 1: Delete local-only post
1. Post a "Bytescape only" post (no platforms selected)
2. Click the trash icon on the post
3. **Expected:** Post disappears from feed immediately
4. **Expected:** No error alert shown

### Test 2: Delete cross-posted post (all platforms succeed)
1. Post a cross-post to Mastodon + Bluesky
2. Click the trash icon on the post
3. **Expected:** Post disappears from Bytescape
4. **Check Mastodon:** Log into the Mastodon instance, verify the post is deleted
5. **Check Bluesky:** Log into bsky.social, verify the post is deleted

### Test 3: Delete with remote failure (simulate)
1. Temporarily disconnect from the internet, OR revoke one platform's token
2. Create a cross-post
3. Attempt to delete
4. **Expected:** Alert shows "Remote deletion failed: {platform}: {error}"
5. **Expected:** Local post remains visible (not deleted)

### Test 4: Delete a Bluesky cached post
1. Find a Bluesky post in the feed (from a followed account)
2. Click trash icon (only shows on own posts — use your own cross-posted Bluesky copy which is cached locally)
3. **Expected:** Post deleted from cached_posts, and from Bluesky

### Test 5: Delete a Mastodon cached post
1. Find a Mastodon post from your linked account timeline
2. Similar to Test 4 — verify remote + local deletion