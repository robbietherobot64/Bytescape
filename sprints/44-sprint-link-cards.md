# Sprint 44: Postcard Link Cards & Import Refinement

## Target scope
- Frontend: `bytescape-frontend/src/components/PostCard.tsx`
- Backend: `bytescape-server/src/api/import_facebook.rs` (`should_skip_post`)

## Background

### Bug 2 — Comments & Profile Updates in Timeline
Current `should_skip_post` filters run AFTER action-prefix decomposition strips "commented on" and "replied to" text. A post that started as "Rob Meyer commented on User Timeline photos: 'cool!'" gets decomposed into `display_name="Rob Meyer"`, `action_text="commented on"`, `content_text="User Timeline photos cool!"`. Then `should_skip_post("User Timeline photos cool!")` does NOT match the comment regex (it lost the "commented on" prefix). **Comments and profile updates leak into the feed.**

Fix: de-dupe by checking BOTH original combined_text AND final post_text.

### Bug 3 — Duplicate Links/Videos in Same Post
`PostCard.tsx` renders YouTube embeds twice:
1. From `post.embeds` array (line 295-299)
2. From URL scanning `post.content` (line 301-309)

When a post contains a YouTube URL in both places, both renderers fire and the video appears twice. Same for SoundCloud/Bandcamp (though those don't have the double-scan).

Fix: dedupe by checking if URL already appears in `post.embeds` before rendering from content text.

### Bug 4 — Raw URLs in Link Preview Cards
The link card at line 324-333 shows `<span className="link-card-url">{e.url}</span>` — this renders the raw URL like a text string below the title/description. Per user's directive: "Links should have a preview of the page, and hide the link itself, integrating links into a post seamlessly."

Fix: remove the raw URL span. The card already has thumbnail, title, and description — the URL should be hidden.

## Required changes

### Change 1: `should_skip_post` — check both original and decomposed text
- In `extract_posts_from_html`, before pushing to `posts`, save the original `combined_text` before any decomposition.
- Pass `original_combined_text` to `should_skip_post` as an additional parameter.
- Update `should_skip_post(text, original)` to check BOTH:
  - original against comment regex (before stripping)
  - post_text against the existing patterns
- If EITHER matches, skip.

### Change 2: PostCard dedupe embeds vs content URLs
- In PostCard.tsx lines 301-309, add filter: skip URLs already present in `post.embeds`.
- Current code already does `.filter(u => ... && !knownYoutube.has(u))` but this only checks for youtube.
- For Bug 3 specifically: when a link appears in `post.content` AND `post.embeds`, only render once.
  - Fix: set the `knownYoutube` Set to be a Set of ALL embed URLs, not just youtube ones.

### Change 3: PostCard link card — hide raw URL
- In PostCard.tsx line 330, remove `<span className="link-card-url">{e.url}</span>`.
- The link card becomes: thumbnail + title + description only.
- The entire card is already wrapped in `<a>` so clicking goes to the URL.

## Files to modify
| File | Changes |
|------|---------|
| `bytescape-server/src/api/import_facebook.rs` | `should_skip_post` signature and logic |
| `bytescape-frontend/src/components/PostCard.tsx` | Embed dedup, remove raw URL from link card |

## Verification
1. Import Facebook archive
2. Check that no "commented on" posts appear
3. Check that no "Rob Meyer updated his status" posts appear
4. Verify YouTube links don't render twice
5. Verify link cards don't show raw URL

## Boundaries
- Do NOT redesign the overall card layout
- Do NOT touch embed generation backend
- Minimal changes

## Post-sprint handoff
- Update `user-feedback.md`
- Update ROADMAP if needed
