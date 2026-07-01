# Sprint 39: Image Upload for Cross-posting

## Target scope
Backend (posts.rs, oauth/mastodon.rs, oauth/bluesky.rs)

## Background context

Mastodon cross-post with image fails silently. The current code in `create_post_handler` reads media from disk via `std::fs::read(&format!(".{}", media_url))`. This only works if the server's CWD is `bytescape-server/`. If started from a different directory, the relative path fails.

The frontend ComposerModal uploads to `/api/media/upload` first, gets back a URL like `/uploads/media/localhost:8080/{uuid}.jpg`, then sends that URL in `media_urls` to `/api/posts/create`. The backend must resolve this path absolutely.

## Constraints from Memory

- Bluesky AT Protocol blob upload limit is 2MB; images exceeding this must be compressed before posting
- Mastodon API rejects empty status text for media-only posts — the 📷 emoji placeholder must fire regardless of whether media upload succeeded
- The `image` crate is already in Cargo.toml (added for Bluesky image compression)
- `compress_image_for_bluesky()` function exists in the codebase (verify location)

## Required changes

### 1. Resolve upload paths absolutely

File: `bytescape-server/src/api/posts.rs`
- Determine the absolute uploads directory at startup or per-request:
  - Option A: Store `upload_dir: PathBuf` in `AppState` config, set from env or default to `./uploads`
  - Option B: Resolve relative to the binary's location using `std::env::current_exe()`
- Replace all `format!(".{}", media_url)` with absolute path resolution:
  ```rust
  let upload_root = std::env::current_dir()?.join("uploads");
  let file_path = upload_root.join(media_url.trim_start_matches("/uploads/"));
  let bytes = std::fs::read(&file_path)?;
  ```

### 2. Fix Mastodon media upload flow

File: `bytescape-server/src/api/posts.rs` (Mastodon cross-post section)
- Current code reads media from disk ✓, uploads to Mastodon ✓, but `post_status` may receive empty `media_ids` if upload fails
- Ensure 📷 emoji placeholder fires regardless of media upload status:
  ```rust
  let status_text = if req.content.trim().is_empty() && !media_ids.is_empty() {
      "📷".to_string()
  } else if req.content.trim().is_empty() && media_ids.is_empty() {
      return error; // truly empty post
  } else {
      req.content.clone()
  };
  ```
- Add `tracing::error!` at every failure point (file read, media upload, post status)
- Verify `MastodonApiClient::upload_media()` sends the correct multipart form

### 3. Fix Bluesky media upload flow

File: `bytescape-server/src/oauth/bluesky.rs` (create_post)
- Verify `create_post()` reads local media URLs from disk (not HTTP download)
- Compress images over 2MB using `compress_image_for_bluesky()` before `upload_blob`
- Add `tracing::error!` at every failure point
- Ensure the blob reference is correctly attached to the post record

### 4. Per-platform error reporting

File: `bytescape-server/src/api/posts.rs`
- The `CreatePostResponse` already has `cross_posts: Vec<CrossPostResult>` with `error: Option<String>`
- Ensure frontend displays per-platform errors clearly (already wired, verify)

## Files to modify

| File | Changes |
|------|---------|
| `src/api/posts.rs` | Absolute path resolution, 📷 placeholder fix, tracing logging |
| `src/oauth/mastodon.rs` | Verify upload_media multipart format, add error logging |
| `src/oauth/bluesky.rs` | Verify create_post reads from disk, compress images, add error logging |
| `src/config.rs` | Add upload_dir config (optional) |

## Verification

1. `cargo build` passes
2. `cargo test` — all existing tests + new test for path resolution
3. `cargo clippy` clean
4. Manual test: upload image + text to Mastodon → posts with image
5. Manual test: upload image-only to Mastodon → posts with 📷 + image
6. Manual test: upload image + text to Bluesky → posts with image
7. Manual test: upload large image (>2MB) to Bluesky → compressed and posted
8. Manual test: upload image-only to Bluesky → posts with image
9. Check `/tmp/bs.log` for any silent errors — all failures should be logged

## Testing procedures (kanban Review card)

1. Start the server from the `bytescape-server/` directory
2. Open the compose dialog in the frontend
3. Attach an image (JPG, ~1MB)
4. Type text "Test post with image"
5. Select Mastodon + Bluesky as targets
6. Click Post
7. Verify: post appears in Mastodon with image + text
8. Verify: post appears in Bluesky with image + text
9. Verify: post appears in Bytescape with combined card (Sprint 36)
10. Test image-only (no text): attach image, leave text empty, post to Mastodon
11. Verify: posts with 📷 emoji + image on Mastodon
12. Test large image (>2MB): attach, post to Bluesky
13. Verify: image is compressed and posted successfully on Bluesky
14. Check server logs for any `tracing::error!` entries — should be none on success

## Boundaries

- Do NOT modify the cross-post dedup logic (Sprint 36)
- Do NOT modify the delete handler (Sprint 37)
- Do NOT modify the follow button (Sprint 38)
- Do NOT add new media upload endpoints — fix existing flow
- Video upload is out of scope for this sprint (images only)

## Post-sprint handoff

After completion, update ROADMAP.md: Sprint 39 done — image upload working for Mastodon + Bluesky.