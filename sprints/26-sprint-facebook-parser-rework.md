# Sprint 26: Facebook Import Parser Rework

## Target Scope

Backend only — `bytescape-server/src/api/import_facebook.rs`. No frontend changes needed (PostCard already renders `media_urls`, `display_name`, `action_text`, `group_name` from content JSON).

## Background

User imported a Facebook HTML archive and reported these specific bugs:

1. **Videos doubled** — same video appears twice in a post (sometimes but not always)
2. **Links doubled with no link previews** — link text appears twice, no OpenGraph/card preview
3. **Metadata displays on image upload posts** — EXIF data, album labels, "Taken on..." timestamps leak into post text
4. **Random dates shown as posts** — birthday events, life events, date-only entries become posts with no real content
5. **Missing tons of media and posts** — only `your_posts*.html` files are parsed; album files, `your_photos.html`, `your_videos.html`, `uncategorized_photos.html` are all skipped

The parser is at `bytescape-server/src/api/import_facebook.rs` (655 lines).

## Root Cause Analysis

### Bug 1: Videos doubled
- `FB_IMG_RE` (line 17) only matches `<img>` tags, NOT `<video>` or `<source>` tags
- Videos are extracted as files in Phase 1 (`extract_media_from_zip`, line 390) but never associated with posts
- Video thumbnails (poster images) may appear in multiple `_2pin` blocks with slightly different paths, bypassing the dedup at line 280
- The cross-file dedup at line 557-570 uses `content_text + first_media_filename` as fingerprint — if text differs slightly between files, the same video gets two posts

### Bug 2: Links doubled
- The parser extracts all text from `_2pin` blocks via `.text()` (line 266) — this includes anchor text
- No separate link extraction — links are just part of the text blob
- No link preview/card extraction (no OpenGraph metadata fetching)
- If a link appears as both `<a href="url">url</a>` and plain text, it shows twice

### Bug 3: Metadata leaking
- `clean_facebook_content` (line 142-183) has regex patterns for EXIF, album labels, timestamps
- But it's applied AFTER text from all `_2pin` blocks is concatenated (line 316)
- Some metadata patterns don't match the regex — e.g., "Taken Haines Falls, NY 2023" (without "on") or camera-specific formats
- The `should_skip_post` function (line 91-140) catches some patterns but not all

### Bug 4: Non-post entries
- `should_skip_post` filters "changed their birthday" etc. via `action_skip_re` (line 101-103)
- But this checks the ORIGINAL text before decomposition — if the original doesn't start with a recognized action verb, it passes
- Date-only entries from `_2ph_` containers with no real content become posts with just a date string
- The check at line 270 (`text_clean != date_text`) only skips exact date matches, not partial ones

### Bug 5: Missing posts and media
- Line 539: `if !path.contains("your_posts") { continue; }` — ONLY processes `your_posts*.html`
- `skip_patterns` at line 532-537 explicitly skip: `your_photos`, `uncategorized_photos`, `your_videos`, `album/`, `group_posts_and_comments`
- This means: photos posted without a status update, videos, album photos, and group posts are ALL never imported
- Phase 1 (`extract_media_from_zip`) extracts files to disk and creates MediaRow entries, but these media items are never associated with posts

## Required Changes

### Change 1: Add video element extraction
**File:** `import_facebook.rs`, in `extract_posts_from_html`

Add a regex for `<video>` and `<source>` tags:
```rust
static FB_VIDEO_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(
    r##"<(?:video|source)[^>]+src="(your_facebook_activity/[^"]+\.(?:mp4|mov|webm))"[^>]*>"##
).unwrap());
```

In the `_2pin` loop (line 263-284), after extracting images, also extract videos:
```rust
for caps in FB_VIDEO_RE.captures_iter(&inner_html) {
    let path = &caps[1];
    let url = media_url_from_zip_path(path);
    if !all_media_urls.contains(&url) {
        all_media_urls.push(url);
    }
}
```

Also check for `<a>` tags linking to video files (Facebook sometimes uses `<a href="...mp4">Watch Video</a>`).

### Change 2: Extract links separately, prevent duplication
**File:** `import_facebook.rs`, in `extract_posts_from_html`

Add link extraction from `_2pin` blocks:
- Find `<a href="...">` tags inside `_2pin`
- Extract the href as a separate `link_url` field on `ParsedPost`
- Extract the anchor text as `link_title`
- When accumulating text, DON'T include anchor text that matches a link URL (to prevent doubling)
- Store link info in content JSON as `link_url`, `link_title`

Add to `ParsedPost` struct:
```rust
link_url: Option<String>,
link_title: Option<String>,
```

### Change 3: Strengthen metadata filtering
**File:** `import_facebook.rs`

Apply cleaning at the `_2pin` level BEFORE concatenation, not after:
- In the `_2pin` loop (line 263-284), clean each `text_clean` individually before adding to `combined_text`
- Add more metadata patterns to `clean_facebook_content`:
  - "Taken [Place] [Year]" without "on"
  - Camera-specific EXIF formats (GPS coordinates, lens data)
  - Album metadata with location names
  - Photo count labels in various formats
- Filter out `_2pin` blocks that are pure metadata (skip them entirely, don't concatenate)

### Change 4: Filter non-post entries more aggressively
**File:** `import_facebook.rs`, in `should_skip_post` and `extract_posts_from_html`

- After cleaning, if the remaining text is just a date string (matches `date_re`), skip the post
- Add more patterns to `action_skip_re`: "changed their birthday", "added a life event", "is celebrating", "became engaged", etc.
- If a `_2ph_` entry has no `_2pin` blocks with meaningful content AND no media, skip it entirely
- Skip posts where the text is only a location name (common in check-in metadata)

### Change 5: Expand file processing to include album/photo/video files
**File:** `import_facebook.rs`, in `import_facebook_archive_from_path` (line 526-551)

Remove the `your_posts` filter at line 539 and the `skip_patterns` that exclude photo/video files. Instead:

Process these additional HTML files:
- `your_photos.html` / `uncategorized_photos.html` — extract photos as posts with timestamp
- `your_videos.html` — extract videos as posts with timestamp
- `album/*.html` — extract album photos as posts (group by album name)
- `group_posts_and_comments.html` — extract group posts (already have `posted_in_re` for group detection)

For album/photo/video files, the HTML structure may differ from `your_posts.html`. These files typically have:
- A title/header with the album name
- Individual photo/video entries with timestamps
- Less text content (often just the photo + date)

Create a separate parser function `extract_media_posts_from_html` for these files that:
- Extracts each photo/video as a ParsedPost
- Uses the file/album name as context
- Uses the photo's timestamp from the HTML

### Change 6: Improve cross-file deduplication
**File:** `import_facebook.rs`, line 555-577

Current dedup uses `content_text + first_media_filename` as fingerprint. Improve to:
- Use `timestamp + first_media_filename` (same photo at same time = same post, even if text differs)
- If no media, use `timestamp + cleaned_text` (first 200 chars)
- When keeping one of duplicates, prefer the one with MORE media (album version over timeline version)
- Count and log deduplication for debugging

## Files to Modify

| File | Changes |
|------|---------|
| `bytescape-server/src/api/import_facebook.rs` | All changes above — video extraction, link extraction, metadata filtering, non-post filtering, expanded file processing, improved dedup |
| `bytescape-server/src/api/import_facebook.rs` | Update `ParsedPost` struct with `link_url`, `link_title` fields |
| `bytescape-server/src/api/import_facebook.rs` | Update content JSON in Phase 3 to include `link_url`, `link_title` |

## Verification

1. `cargo build` — must compile clean
2. `cargo clippy` — no warnings
3. `cargo test` — all existing tests pass
4. Manual: Import a Facebook HTML archive → verify:
   - No doubled videos
   - No doubled link text
   - No EXIF/album metadata in post text
   - No date-only or birthday posts
   - More posts appear (from album/photo/video files)
   - Posts have correct timestamps

## Boundaries (What NOT to do)

- Do NOT add link preview fetching (OpenGraph metadata from external URLs) — store URL only
- Do NOT implement Reels player — store as video posts
- Do NOT implement comments as posts
- Do NOT attempt federation of imported content
- Do NOT modify the frontend — PostCard already renders the content JSON fields
- Do NOT modify the Instagram parser in this sprint (separate concern)
- Do NOT remove the JSON parser (`extract_posts_from_json`) — JSON format is recommended but HTML must work too

## Post-sprint

- Update `sprints/user-feedback.md` with parser rework results
- Update `ROADMAP.md` with import quality status