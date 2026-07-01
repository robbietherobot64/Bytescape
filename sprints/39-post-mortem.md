# Sprint 39 Post-Mortem: Image Upload

## What was done

### BS-297: Resolve upload paths absolutely + Mastodon 📷 placeholder
- Replaced `format!(".{}", media_url)` with `std::env::current_dir().join("uploads").join(rel_path)` — works regardless of server CWD
- Mastodon 📷 placeholder: empty text + media → `"📷"` as post text; empty text + no media → error
- All failure points now use `tracing::error!` (structured logging) instead of `eprintln!`

### BS-298: Bluesky image upload (compress, disk read, error logging)
- `build_image_embed()` now reads `/uploads/` paths from disk with absolute resolution
- New `compress_image_for_bluesky()` function: images >2MB compressed via JPEG quality reduction (90→80→70→60→50), then resize to 2048px if still too large
- Logs original and compressed sizes
- HTTP URLs still downloaded normally (for external media)
- All failure points use `tracing::error!`

## Code audit findings

1. **Path resolution uses CWD** — `std::env::current_dir()` instead of hard-coded relative paths. If the server is started from a different directory than `bytescape-server/`, it resolves uploads relative to where the process was launched.
2. **Compression is lossy** — JPEG quality reduction is acceptable for social media posts; max 2048px dimension preserves reasonable quality.
3. **Mastodon 📷 placeholder** — fires only when `content.trim().is_empty() && !media_ids.is_empty()`. Previous bug was the `!media_ids.is_empty()` condition preventing the placeholder even when media upload failed.
4. **`tracing::error!` used throughout** — replaces scattered `eprintln!` calls. Logs go to stderr and any configured tracing subscriber.
5. **Branch created: `sprint/39-image-upload`** — pushed to GitLab origin. Will need merging back to `feature/welcome-first-session`.

## Testing instructions

### Test 1: Mastodon image + text post
1. Open compose dialog
2. Attach an image (~1MB JPG)
3. Type "Test post with image"
4. Select Mastodon as target
5. Click Post
6. **Expected:** Post appears in Mastodon with image + text

### Test 2: Mastodon image-only post
1. Open compose dialog
2. Attach an image
3. Leave text empty
4. Select Mastodon as target
5. Click Post
6. **Expected:** Post appears in Mastodon with 📷 + image (no 422 error)

### Test 3: Bluesky image + text post
1. Open compose dialog
2. Attach an image (~1MB JPG)
3. Type "Test post with image"
4. Select Bluesky as target
5. Click Post
6. **Expected:** Post appears in Bluesky with image + text

### Test 4: Bluesky large image compression
1. Attach a large image (>2MB)
2. Post to Bluesky
3. **Expected:** Image compressed under 2MB and posted successfully
4. Check server logs: should see "compressed from X to Y" log

### Test 5: Bluesky image-only post
1. Attach an image, leave text empty
2. Post to Bluesky
3. **Expected:** Posted with image (Bluesky doesn't require text)

### Test 6: Server started from wrong directory
1. Start server from `/home/korendian/` (not bytescape-server/)
2. Attempt image post to Mastodon
3. **Expected:** Either image uploads (absolute path resolves correctly) or clear error in logs