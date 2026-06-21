# Bytescape Feature Verification Log

**Updated:** 2026-06-20 (after Sprint 26: Import Parser Rework)
**Purpose:** Running tally of every feature built. Two checkboxes per feature:
- **[W]** = Working (manually verified by user)
- **[B]** = Broken (doesn't work or not yet tested)

**Instructions:** After each sprint, test each feature in the sprint and mark `[x]` in the appropriate box. Add notes below each item. Do NOT mark items from other sprints unless you re-tested them.

---

## Sprint 23: Account Lifecycle P0

| Feature | W | B | Notes |
|---------|---|---|-------|
| Migrations 025/026/027 applied (FK cascades) | [x] | [ ] | |
| Account deletion cascades through all FK tables | [x] | [ ] | User confirmed deletion works |
| GET /api/account/export (ZIP with 15 JSON files) | [x] | [ ] | |
| Spec-compliant delete UI (red header, lists, username confirm) | [x] | [ ] | |
| Restore button only shows during login for deleted accounts | [x] | [ ] | Removed from settings page per user feedback |

## Sprint 24-25: Welcome/First-Session Screen (Scenario 01.3-01.4)

| Feature | W | B | Notes |
|---------|---|---|-------|
| Reordered onboarding: signup → first-session → onboarding → setup → feed | [x] | [ ] | |
| Welcome screen with 3 commitment cards (Connect/Import/Interests) | [x] | [ ] | |
| Connect walkthrough with inline platform forms (Bluesky OAuth, Mastodon, Fediverse) | [x] | [ ] | Bluesky OAuth requires production server; Mastodon/Lemmy work |
| Import walkthrough with 3 entry points (I have archive / Guide me / Connect via OAuth) | [x] | [ ] | |
| Platform-specific DYI guide (Facebook, Instagram, Threads) with step-by-step instructions | [x] | [ ] | |
| Interest picker 3-minimum gate | [x] | [ ] | |
| Profile setup with Skip button | [x] | [ ] | |
| Real-time terminal display during import (Posts/Images/Videos/Trackers) | [x] | [ ] | |
| Blinking cursor spinner in empty terminals | [x] | [ ] | |

## Sprint 26: Import Parser Rework

| Feature | W | B | Notes |
|---------|---|---|-------|
| Facebook HTML import — DOM-based parser using div._a6-g | [x] | [ ] | Major rewrite from regex-based to DOM traversal |
| Facebook JSON import — extracts data[*].post, attachments media/links | [x] | [ ] | |
| Facebook: link metadata extraction (URLs in text → link_url, skip from content) | [x] | [ ] | |
| Facebook: line breaks preserved (<br> → \n, </div> → \n) | [x] | [ ] | white-space: pre-wrap in CSS |
| Facebook: album labels stripped (Mobile uploads, Timeline photos, etc.) | [x] | [ ] | |
| Facebook: repeated caption lines deduped | [x] | [ ] | |
| Facebook: birthday/life event entries skipped | [x] | [ ] | |
| Facebook: comment duplicates filtered (no `post` field + no real media) | [x] | [ ] | |
| Facebook: action text "shared a link" not truncated to "shared a" | [x] | [ ] | |
| Facebook: ZIP prefix detection for media extraction | [x] | [ ] | |
| Facebook: only parse your_facebook_activity/posts/ HTML files | [x] | [ ] | |
| Facebook: GIF/image URLs rendered as inline media, not link previews | [x] | [ ] | |
| Instagram JSON import | [x] | [ ] | |
| Instagram HTML import | [x] | [ ] | Fixed metadata label filtering, posts.html summary skip |
| Threads JSON import | [x] | [ ] | |
| Threads HTML import | [x] | [ ] | Uses shared Instagram/Threads HTML parser |
| Post source shows correct platform (facebook/instagram/threads) | [x] | [ ] | |
| OG metadata fetch endpoint (GET /api/og) | [x] | [ ] | Link previews with images |
| LinkPreview component (fetches OG data, renders card with image+title+desc) | [x] | [ ] | |
| Vault shows imported media | [x] | [ ] | Vault API queries content.media_urls from imported posts |
| Media renders on wall (mime_type set for imported media) | [x] | [ ] | |
| Streaming import via OS thread (not blocking tokio) | [x] | [ ] | Fixed multiple hangs |
| Pre-compiled regexes (LazyLock) for performance | [x] | [ ] | |
| ZIP entry index for O(1) media lookup | [x] | [ ] | |

---

## Known Issues

| Issue | Status |
|-------|--------|
| Bluesky feed federation — posts from linked Bluesky accounts don't appear in feed | [ ] Open — backend feed integration for later sprint |
| Accounts screen import doesn't match onboarding walkthrough quality | [ ] Open — unify import flow |
| Instagram HTML: some posts may still show metadata labels if not in filter list | [ ] Monitor |
| Facebook "shared a post" entries have empty content (archive limitation) | [ ] Won't fix — Facebook GDPR export doesn't include shared content |
| Link previews for expired URLs show fallback domain display | [ ] Expected behavior |
| Group posts ("shared a link to the group: X") appear on wall | [ ] Expected — these ARE wall posts in the archive |
| Rich link previews across entire app (not just imported posts) | [ ] Future sprint — LinkPreview component exists, needs wider integration |

---

## How to Update This File

After each sprint:
1. Test all features from that sprint using the test sequence
2. Mark `[x]` in **W** (working) or **B** (broken) for each feature
3. Add notes below items that don't work
4. Update the "Updated:" date at the top