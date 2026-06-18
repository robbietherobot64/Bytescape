# Bytescape Feature Verification Log

**Updated:** 2026-06-06 (after Sprint 43)
**Purpose:** Running tally of every feature built. Two checkboxes per feature:
- **[W]** = Working (manually verified by user)
- **[B]** = Broken (doesn't work or not yet tested)

**Instructions:** After each sprint, test each feature in the sprint and mark `[x]` in the appropriate box. Add notes below each item. Do NOT mark items from other sprints unless you re-tested them.

---

## Sprint 1: Refresh Token Rotation

| Feature | W | B | Notes |
|---------|---|---|-------|
| Backend: `refresh_tokens` table | [ ] | [ ] | |
| Backend: `POST /api/auth/refresh` | [ ] | [ ] | |
| Backend: Token family rotation (prevents replay) | [ ] | [ ] | |
| Backend: 15-minute access tokens | [ ] | [ ] | |
| Frontend: Store refresh_token in localStorage | [ ] | [ ] | |
| Frontend: Auto-refresh on 401 | [ ] | [ ] | |

## Sprint 2: OAuth Bug Fixes

| Feature | W | B | Notes |
|---------|---|---|-------|
| Bluesky client_id defaults to bytescape.social | [ ] | [ ] | |
| Bluesky refresh_session uses account metadata | [ ] | [ ] | |
| Mastodon account linking requires valid JWT | [ ] | [ ] | |

## Sprint 3: Frontend Token Refresh

| Feature | W | B | Notes |
|---------|---|---|-------|
| Frontend: `refreshAccessToken()` function | [ ] | [ ] | |
| Frontend: `api()` interceptor for 401 | [ ] | [ ] | |
| Frontend: `setTokens()` stores both tokens | [ ] | [ ] | |

## Sprint 9: Interest System

| Feature | W | B | Notes |
|---------|---|---|-------|
| 55 interests across 10 categories | [ ] | [ ] | |
| `GET /api/feed/interests` — public search | [ ] | [ ] | |
| `POST /api/subscriptions/bootstrap` | [ ] | [ ] | |
| Interest picker UI | [ ] | [ ] | |
| Picker hidden for returning users | [ ] | [ ] | |

## Sprint 10: Bluesky Account Linking

| Feature | W | B | Notes |
|---------|---|---|-------|
| POST /api/accounts/link (app password) | [ ] | [ ] | |
| Following count accurate via `count_follow_records` | [ ] | [ ] | |
| ALL follows imported (no 50-limit) | [ ] | [ ] | |
| Saved feeds imported as subscriptions | [ ] | [ ] | |
| GET /api/friends — mutual follows | [ ] | [ ] | |
| Bluesky session expiry detection | [ ] | [ ] | |
| Bearer-auth fallback in feed | [ ] | [ ] | |

## Sprint 11: Fediverse Account Linking

| Feature | W | B | Notes |
|---------|---|---|-------|
| Mastodon: OAuth flow (register → authorize → exchange) | [ ] | [ ] | |
| Mastodon: Profile stats stored | [ ] | [ ] | |
| Mastodon: Hashtags cleaned on unlink | [ ] | [ ] | |
| Mastodon: `https://` normalization | [ ] | [ ] | |
| Lemmy: JWT credential login | [ ] | [ ] | |
| Lemmy: Communities paginated (limit=50) | [ ] | [ ] | |
| Lemmy: Profile stats from site endpoint | [ ] | [ ] | |
| Lemmy: Feed posts normalized | [ ] | [ ] | |
| Platform detection: nodeinfo 2.0/2.1 | [ ] | [ ] | |
| Frontend: Two-step flow (instance → detect → auth) | [ ] | [ ] | |

## Sprint 12: Fix Fediverse Login

| Feature | W | B | Notes |
|---------|---|---|-------|
| Mastodon: normalize_instance_url() helper | [ ] | [ ] | |
| Mastodon: authorize endpoints use get_or_temp_user_id | [ ] | [ ] | |
| Bluesky: authorize uses get_or_temp_user_id | [ ] | [ ] | |
| Frontend: mastodonSignup sends POST with JSON body | [ ] | [ ] | |
| Frontend: blueskySignup sends POST | [ ] | [ ] | |

## Sprint 13: Fix Fediverse Failures

| Feature | W | B | Notes |
|---------|---|---|-------|
| OAuth callbacks redirect to frontend (not raw JSON) | [ ] | [ ] | |
| Bluesky: urlencoding crate for safe URL params | [ ] | [ ] | |
| Lemmy: unauthenticated link_account flow | [ ] | [ ] | |
| Lemmy: create temp user, return access+refresh tokens | [ ] | [ ] | |

## Sprint 14: Feedback Fixes

| Feature | W | B | Notes |
|---------|---|---|-------|
| Mastodon double-@ fix | [ ] | [ ] | |
| Mastodon profile URL filter | [ ] | [ ] | |

## Sprint 15: User Profiles

| Feature | W | B | Notes |
|---------|---|---|-------|
| GET /api/profile/me | [ ] | [ ] | |
| PUT /api/profile/me | [ ] | [ ] | |
| GET /api/profile/{username} | [ ] | [ ] | |
| GET /api/profile/{username}/feed | [ ] | [ ] | |
| Avatar upload | [ ] | [ ] | |
| Header upload | [ ] | [ ] | |
| Follow/unfollow | [ ] | [ ] | |
| Batch follow check | [ ] | [ ] | |
| Profile editing (display_name, bio, theme) | [ ] | [ ] | |
| Theme picker (default, dark, synthwave, forest, ocean) | [ ] | [ ] | |
| Author click navigation | [ ] | [ ] | |

## Sprint 16: Profile Rebuild

| Feature | W | B | Notes |
|---------|---|---|-------|
| MySpace-inspired 3-column layout | [ ] | [ ] | |
| Terminal theme (default) | [ ] | [ ] | |
| GeoCities 1999 theme | [ ] | [ ] | |
| Windows XP Aero theme | [ ] | [ ] | |
| Extended profile fields (location, website, pronouns, etc.) | [ ] | [ ] | |
| Deletable/addable profile chips | [ ] | [ ] | |
| Guestbook wall (mutual-follows-only posting) | [ ] | [ ] | |
| Friends sidebar (mutual follows) | [ ] | [ ] | |
| Following sidebar | [ ] | [ ] | |
| Profile edit form | [ ] | [ ] | |

## Sprint 17: Profile Linked-Data

| Feature | W | B | Notes |
|---------|---|---|-------|
| Following merges local + Bluesky + Mastodon | [ ] | [ ] | |
| Friends merges local + Bluesky mutuals | [ ] | [ ] | |
| Feed merges local + Bluesky + Mastodon posts | [ ] | [ ] | |
| MastodonApiClient::get_account_statuses() | [ ] | [ ] | |

## Sprint 18: Widget Grid

| Feature | W | B | Notes |
|---------|---|---|-------|
| Migration 014: widget_layout, widget_themes columns | [ ] | [ ] | |
| 12-column CSS Grid widget system | [ ] | [ ] | |
| 13 widget types | [ ] | [ ] | |
| Per-widget theme system (4 themes) | [ ] | [ ] | |
| WidgetThemeEditor modal | [ ] | [ ] | |
| ProfileToolbar (Edit/Preview/Save/Cancel/Add) | [ ] | [ ] | |
| Default layout auto-generation | [ ] | [ ] | |
| Mobile responsive: single-column below 900px | [ ] | [ ] | |

## Sprint 19: Event RSVP + Corrected Profile

| Feature | W | B | Notes |
|---------|---|---|-------|
| Event RSVP backend | [ ] | [ ] | |
| Event RSVP frontend | [ ] | [ ] | |
| Widget coordinate backend | [ ] | [ ] | |
| Corrected profile frontend | [ ] | [ ] | |

## Sprint 20: Event Display + Interactions

| Feature | W | B | Notes |
|---------|---|---|-------|
| Event sort order (asc chronological) | [ ] | [ ] | |
| Local time display | [ ] | [ ] | |
| Full content_html rendering | [ ] | [ ] | |
| picture_url extraction from attachments | [ ] | [ ] | |
| Like/Comment/Share UI on events | [ ] | [ ] | |

## Sprint 21: Emoji Reactions

| Feature | W | B | Notes |
|---------|---|---|-------|
| Per-post emoji voting with up/down mapping | [ ] | [ ] | |
| Platform forwarding (Bluesky/Mastodon) | [ ] | [ ] | |
| DB reaction counts | [ ] | [ ] | |
| Reaction toggle/remove | [ ] | [ ] | |
| Bluesky like fix (AT URI instead of CID) | [ ] | [ ] | |
| Bluesky unlike (deleteRecord) | [ ] | [ ] | |

## Sprint 22: Post Composer

| Feature | W | B | Notes |
|---------|---|---|-------|
| Text/media/link composer | [ ] | [ ] | |
| Floating FAB | [ ] | [ ] | |
| Modal overlay | [ ] | [ ] | |
| Cross-posting to Bluesky + Mastodon | [ ] | [ ] | |

## Sprint 23: Chat Realtime

| Feature | W | B | Notes |
|---------|---|---|-------|
| Chat realtime backend | [ ] | [ ] | |
| Chat realtime frontend | [ ] | [ ] | |

## Sprint 24: Chat Stability

| Feature | W | B | Notes |
|---------|---|---|-------|
| Chat stability improvements | [ ] | [ ] | |

## Sprint 30: RSS Import

| Feature | W | B | Notes |
|---------|---|---|-------|
| RSS backend: DB migrations, CRUD API, 5-min polling | [ ] | [ ] | |
| RSS frontend: Sidebar category, chip toggle/delete | [ ] | [ ] | |
| Google Takeout ZIP import | [ ] | [ ] | |

## Sprint 31: Restore Field Visibility

| Feature | W | B | Notes |
|---------|---|---|-------|
| Restore field visibility | [ ] | [ ] | |

## Sprint 32: Auth + Feed

| Feature | W | B | Notes |
|---------|---|---|-------|
| Bluesky OAuth PAR flow | [ ] | [ ] | |
| Mastodon redirect URI from env | [ ] | [ ] | |
| Interest bootstrap merge fix | [ ] | [ ] | |
| Media upload with S3 pre-signed URL | [ ] | [ ] | |
| Google OAuth login button | [ ] | [ ] | |
| Comment thread expansion | [ ] | [ ] | |
| Reshare/boost | [ ] | [ ] | |
| Quote share | [ ] | [ ] | |
| Post button in header | [ ] | [ ] | |

## Sprint 33: Widget Grid Recovery

| Feature | W | B | Notes |
|---------|---|---|-------|
| react-grid-layout/legacy removed | [ ] | [ ] | |
| Resize handles restored | [ ] | [ ] | |
| Auto-positioning for new widgets | [ ] | [ ] | |
| Username overflow CSS fix | [ ] | [ ] | |

## Sprint 34: Platform + Events

| Feature | W | B | Notes |
|---------|---|---|-------|
| AP delivery worker | [ ] | [ ] | |
| Mobilizon descriptions | [ ] | [ ] | |
| Mastodon event source (#event hashtag) | [ ] | [ ] | |

## Sprint 35: Data Import

| Feature | W | B | Notes |
|---------|---|---|-------|
| Google OAuth authorize/callback endpoints | [ ] | [ ] | |
| Google import jobs (photos, calendar, YouTube) stubs | [ ] | [ ] | |
| Google OAuth button (frontend) | [ ] | [ ] | |

## Sprint 36: Vault

| Feature | W | B | Notes |
|---------|---|---|-------|
| Vault backend: list, upload, delete | [ ] | [ ] | |
| Vault frontend: upload form, gallery, lightbox | [ ] | [ ] | |

## Sprint 37: Forums

| Feature | W | B | Notes |
|---------|---|---|-------|
| Forums backend: migration 015, 5 API endpoints | [ ] | [ ] | |
| Forums frontend: 3-column layout, breadcrumbs | [ ] | [ ] | |

## Sprint 38: Exchange

| Feature | W | B | Notes |
|---------|---|---|-------|
| Exchange backend: migration 016, 8 API endpoints | [ ] | [ ] | |
| Exchange frontend: marketplace, listing detail, filters | [ ] | [ ] | |

## Sprint 39: Feed Filtering

| Feature | W | B | Notes |
|---------|---|---|-------|
| Feed filtering backend (source, date range) | [ ] | [ ] | |
| Feed filtering frontend (dropdown, date pickers, clear) | [ ] | [ ] | |

## Sprint 40: Epic 1 — Onboarding

| Feature | W | B | Notes |
|---------|---|---|-------|
| Email verification (6-digit code, 5-attempt lockout, 10-min expiry) | [ ] | [ ] | |
| hCaptcha on signup | [ ] | [ ] | |
| OAuth-only signup flow (temp_token JWT) | [ ] | [ ] | |
| OAuth error handling | [ ] | [ ] | |
| Account soft-deletion (30-day grace) | [ ] | [ ] | |
| Hourly purge + restore | [ ] | [ ] | |
| hCaptcha widget (frontend) | [ ] | [ ] | |
| Email verification flow UI | [ ] | [ ] | |
| OAuth error display helper | [ ] | [ ] | |
| Account deletion UI (confirmation, soft-delete, restore) | [ ] | [ ] | |
| Login error handling (ACCOUNT_DELETED, ACCOUNT_PENDING) | [ ] | [ ] | |

## Sprint 41: Localhost Cleanup

| Feature | W | B | Notes |
|---------|---|---|-------|
| Health endpoint `GET /api/health` | [x] | [ ] | Returns {"status":"ok","database":"connected"} |
| Token refresh race condition fix (deduplicated) | [x] | [ ] | Deleting token + F5 now auto-refreshes and restores session |
| Localhost mode (hides OAuth, shows email/password) | [x] | [ ] | Email login confirmed working. OAuth buttons show "Coming soon" |
| Localhost banner in App.tsx | [x] | [ ] | Banner visible at top of screen |
| Dynamic import warning eliminated | [x] | [ ] | Build clean, no console warnings |
| Email verification code display (dev mode) | [x] | [ ] | Code displays on screen when SMTP not configured |
| **Feed** loading speed (parallel fetch + cache) | [x] | [ ] | First load ~2s from API, subsequent loads instant from cache |
| **Infinite scroll** (IntersectionObserver) | [x] | [ ] | Scrolling to bottom auto-loads next 15 posts |
| **Background refresh** (tokio spawn) | [x] | [ ] | Non-blocking API refresh after serving cached data |
| **Mastodon OAuth** on localhost | [x] | [ ] | Links, returns proper handle format (@user@domain) |

**Issues discovered and fixed during Sprint 41:**
- ✅ Feed loading speed — Fixed by fetching linked account timelines in parallel (was sequential)
- ✅ Mastodon OAuth timeout on localhost — Fixed by configuring .env for localhost redirects
- ✅ Mastodon handle format — Fixed to strip `https://` from instance domain
- ✅ Email verification on localhost — Code now displays on screen (no SMTP required)
- ✅ Token refresh on F5 — Auto-restores session without login screen flash

---

## Sprint 43: Profile Polish

| Feature | W | B | Notes |
|---------|---|---|-------|
| Feed filter backend fix (source + date apply to Bluesky/Mastodon) | [ ] | [X] | Feed starts out with "No posts yet" , but when you click a date, the posts show up.  So the initial filtering breaks the actual unfiltered feed, but the filter does work. |
| Mobile profile renderer (accordion layout at ≤900px) | [X] | [ ] | Yes, works on profile, but this should be a comprehensive rework for the whole app, as other windows don't work in mobile...not for this sprint, but add it to the "known issues"|
| About Me / My Posts / Connections / More groups | [ ] | [X] | Technically works, but some don't show up properly.  For example, location is hard coded in as a button that cannot be changed, when it should just show up as a fillable field.  It can save as a button with a location pin, for flair, but it should still be editable.  Same goes for the website.  It seems the info you put up front gets hard coded into the profile on some options, which is not what we want, we want it to be editable at any time.  Also, age/birthday and several other options don't seems to actually show up at all, but it does shift when they are added, so it's trying to add them.  Lastly, when you save your changes in the profile heading, it does not actually save, it just deletes your changes and goes back to the default version |
| Mobile edit lock (no edit button on mobile) | [X] | [ ] | |
| Widget username overflow ellipsis | [X] | [ ] | |

---

## Known Issues (from ROADMAP)

| Issue | Status |
|-------|--------|
| Profile feed filters don't actually filter | [x] Fixed in Sprint 43a |
| Widget CSS overflow (username text) | [x] Fixed in Sprint 43b |
| Event comment delete missing | [ ] |
| PieFed auth not implemented | [ ] |
| Google OAuth redirect URI is localhost | [ ] |

---

## Sprint 42: Epic 2 — GDPR Import (Facebook & Instagram)

| Feature | W | B | Notes |
|---------|---|---|-------|
| Backend: `POST /api/import/facebook` — Facebook GDPR ZIP parser | [ ] | [X] | api.ts:63  POST http://localhost:8080/api/import/facebook 400 (Bad Request) |
| Backend: `POST /api/import/instagram` — Instagram GDPR ZIP parser | [ ] | [X] | |
| Frontend: "📘 Import Facebook Archive" card in AccountsScreen | [X] | [ ] | |
| Frontend: "📷 Import Instagram Archive" card in AccountsScreen | [X] | [ ] | |
| Facebook import stores posts with original timestamp in DB | [ ] | [ ] | |
| Instagram import stores posts with original timestamp in DB | [ ] | [ ] | |
| Schema fix: `posts` table `start_time`/`end_time`/`location` columns | [ ] | [ ] | Added via ALTER TABLE |

---

## Testing Checklist for Current Sprint

### Sprint 42 Test Sequence

1. **Start backend:** `cd bytescape-server && cargo run` (or use `/tmp/start_bytescape.sh`)
2. **Start frontend:** `cd bytescape-frontend && npm run dev`
3. **Open:** `http://localhost:1420/app/`
4. **Navigate to AccountsScreen:** Click gear icon (⚙️) → "My Accounts"
5. **Test Facebook import card:**
   - Click "📘 Import Facebook Archive"
   - Select `/tmp/fb_test.zip` (or any Facebook GDPR export ZIP)
   - Click upload
   - **If you see a 400 error:** Open browser DevTools → Network tab → find the `facebook` request → check Request Headers (should show `Content-Type: multipart/form-data` and `Authorization: Bearer ...`) and Response Body (paste it here)
   - Verify: "Imported 1 posts" appears (with test ZIP)
6. **Test Instagram import card:**
   - Click "📷 Import Instagram Archive"
   - Select `/tmp/ig_test.zip` (or any Instagram GDPR export ZIP)
   - Click upload
   - **If you see a 400 error:** Same DevTools check as above
   - Verify: "Imported 1 posts" appears (with test ZIP)
7. **Verify imported posts in feed:**
   - Go to feed
   - Check if imported posts appear (source: "facebook" or "instagram")

**After testing, mark [x] in the W or B boxes above for each Sprint 42 item.**

### Sprint 43 Test Sequence (from previous sprint — NOT Sprint 42)

1. **Start backend:** `cd bytescape-server && cargo run`
2. **Start frontend:** `cd bytescape-frontend && npm run dev`
3. **Open:** `http://localhost:5173`
4. **Test profile feed filter (desktop):**
   - Open a profile with linked Bluesky + Mastodon accounts
   - Select "Bluesky" from source dropdown → only Bluesky posts should appear
   - Select a date range → only posts in that range should appear
   - Click "Clear filters" → all posts reappear
5. **Test mobile profile layout:**
   - Shrink browser to 800px wide
   - Verify: widget grid disappears, accordion layout appears
   - Verify: groups are About Me, My Posts, Connections, More
   - Tap/toggle each group → verify expand/collapse
6. **Test mobile edit lock:**
   - On mobile width, verify Edit button, Add Widget button, and ProfileToolbar are hidden
   - Follow button should still appear on other users' profiles
7. **Test username overflow:**
   - Narrow a Friends/Following widget by making browser narrow
   - Verify long display names or handles show "..." instead of spilling out

**After testing, mark [x] in the W or B boxes above for each Sprint 43 item.**

---

## How to Update This File

After each sprint:
1. Test all features from that sprint using the test sequence
2. Mark `[x]` in **W** (working) or **B** (broken) for each feature
3. Add notes below items that don't work
4. Copy the sprint's feature list from the sprint doc and paste at the bottom
5. Update the "Updated:" date at the top

**Do NOT mark items from older sprints as working unless you re-tested them.**
