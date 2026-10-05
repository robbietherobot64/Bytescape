# Facebook/Instagram Import Parser Redesign

## Problem Statement
Current parser produces: same video repeated 20+ times, no images in posts, no text context.
Root cause: the HTML parser extracts posts from the wrong DOM elements and doesn't handle multi-image posts.

## Facebook Archive Structure
A Facebook post is contained in a `div._2ph_` (entry wrapper) with:
- Date header: `div._a72d` — contains the timestamp
- Post body: `div._2pin` — contains text + embedded images + shared content
  - Images: `<img src="your_facebook_activity/posts/media/...">` tags inside the post body
  - A single post body can contain MULTIPLE images (gallery/carousel post)
  - Videos: `<a href="...">Watch Video</a>` or `<source src="...">` 
  - Shared links: have a title + URL preview
- Action prefix in text: "Rob Meyer updated his status. " → decompose into:
  - display_name: "Rob Meyer"
  - action_text: "updated status"
  - action_chip shown below name

## Instagram Archive Structure
Each post entry has:
- `title` / `caption` — post text
- `media` array — each item has `uri` (path in ZIP) and creation timestamp
- Multi-image posts have multiple media items in the array
- Reels are single-video posts (investigate later, store as video for now)

## New Parsing Strategy (Facebook)
1. For each `div._2ph_` (entry):
   a. Extract date from `div._a72d`
   b. Extract all `div._2pin` inside this entry
   c. For each `div._2pin`:
      - Get plain text content (strip HTML tags, collapse whitespace)
      - Extract ALL `<img>` tags with src matching `your_facebook_activity/posts/media/`
      - Convert each src to served URL via `media_url_from_zip_path()`
      - If post has images: content = `{text, media_urls: [url1, url2, ...]}`
      - If no images: content = plain text string
      - Decompose action text: detect "Name action_type. " prefix, remove from text
      - detect_group_name: check if text starts with "Name posted in GroupName. " → strip, store as group_name
2. Skip entries with no text AND no images (pure metadata/empty)
3. Deduplicate: fingerprint by `(content_text, first_media_url)`

## Instagram Parser
Already correct structure (JSON array of posts). Only needs:
- Store media as array in content JSON (already does)
- Pass multiple media_urls to frontend gallery

## Gallery Viewer (PostCard)
When a post has `media_urls.length > 1`:
- Render first image as main thumbnail
- Add arrow buttons (left/right) on hover
- Clicking thumbnail opens fullscreen carousel modal
- Keyboard: Left/Right arrows navigate, Escape closes

## Action Chip Decomposition
Backend: when parsing, detect action prefix, remove from post text, store in separate fields
Frontend: PostCard renders:
```
[Display Name]
[action chip: "updated status"]
[Post text content]
[Gallery if images]
[Date]
```

## Implementation Plan
1. Rewrite `extract_posts_from_html` Facebook parser
2. Add `action_text` and `display_name` fields to `ParsedPost`
3. Update `post_row_to_feed_post` to include these fields
4. Update PostCard with gallery carousel
5. Deduplicate by fingerprint

## Files to Modify
- `bytescape-server/src/api/import_facebook.rs`
- `bytescape-server/src/api/profile.rs` (post_row_to_feed_post)
- `bytescape-frontend/src/components/feeds/PostCard.tsx`
- `bytescape-server/src/api/feed.rs` (FeedPost struct)
