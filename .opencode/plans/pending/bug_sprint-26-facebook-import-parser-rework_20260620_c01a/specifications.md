# Specifications

Fix the Facebook HTML archive parser to produce clean, complete imports without doubled media, leaked metadata, or missing posts.

## Functional Requirements

- Videos must not appear duplicated in a single post
- Link text must not appear twice in post content
- EXIF data, album labels, and timestamp metadata must not leak into post text
- Date-only entries, birthday events, and life events must not become posts
- Posts from album files, your_photos.html, your_videos.html, and group posts must be imported (not just your_posts.html)
- Cross-file deduplication must use timestamp + media fingerprint to catch the same post appearing in multiple HTML files

## Non-Functional Requirements

- cargo build must compile clean
- cargo clippy must produce no warnings
- cargo test must pass all existing tests
- Parser must handle both HTML and JSON format archives
- No frontend changes needed — PostCard already renders content JSON fields

## Acceptance Criteria

- Import a Facebook HTML archive → no doubled videos in any post
- Imported posts have no EXIF/album/metadata text in content
- No date-only or birthday-only posts appear in the feed
- More posts appear than before (from album/photo/video files)
- Links appear once in post text with URL stored separately in content JSON
- cargo build + clippy + test all pass

## Out of Scope

- Link preview fetching (OpenGraph metadata from external URLs)
- Reels video player
- Comments as posts
- Federation of imported content
- Frontend changes
- Instagram parser changes
- JSON parser rewrite (keep existing, prioritize HTML fixes)