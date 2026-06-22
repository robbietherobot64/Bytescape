# Implementation Plan

6 changes to import_facebook.rs fixing specific parser bugs reported by user testing.

## Video and Link Extraction

- [ ] BS-194: Add FB_VIDEO_RE regex for <video>/<source> tags, extract video URLs in _2pin loop, handle <a href=.mp4> patterns, prevent thumbnail duplication
- [ ] BS-195: Extract <a href> tags as link_url/link_title fields on ParsedPost, prevent anchor text duplication in post text blob

## Metadata and Non-Post Filtering

- [ ] BS-196: Apply clean_facebook_content at _2pin level before concatenation, add more metadata patterns (Taken without 'on', GPS, EXIF), filter pure-metadata _2pin blocks
- [ ] BS-197: Filter date-only posts after cleaning, expand action_skip_re patterns, skip empty _2ph_ entries, skip location-only posts

## Expanded File Processing and Dedup

- [ ] BS-198: Remove your_posts-only filter, process your_photos/your_videos/album/group_posts HTML files, create extract_media_posts_from_html for album files
- [ ] BS-199: Use timestamp + media fingerprint for dedup, prefer entries with more media when collapsing duplicates