# User Feedback — All Implemented Features

Test each feature and mark it Working, Partially, or Not Working. Add notes for any bugs or observations.

Legend: [W] Working  [P] Partially  [N] Not Working

---

## 🔐 Signup & Login Flow

| # | Feature | [W] [P] [N] | Notes |
|---|---------|-------------|-------|
| 1 | Email signup → boot → feed | [W] [ ] [ ] | |
| 2 | Email login → boot → feed | [W] [ ] [ ] | Used throughout all testing |
| 3 | Login persistence on reload | [W] [ ] [ ] | Persists across server restarts |
| 4 | Bluesky OAuth in login flow | [ ] [ ] [N] | Not tested since Sprint 10 |
| 5 | Mastodon OAuth in login flow | [ ] [P] [ ] | Only works from Accounts screen, signup with mastodon gives "> Missing or invalid Authorization header" |
| 6 | "Other Fediverse" in login flow | [ ] [P] [ ] | Lemmy tested, Mastodon OAuth not, piefed doesn't work with outside apps |
| 7 | Terminal boot animation | [W] [ ] [ ] | |

## 🦋 Bluesky Account Linking

| # | Feature | [W] [P] [N] | Notes |
|---|---------|-------------|-------|
| 8 | Credential link (handle + app password) | [W] [ ] [ ] | |
| 9 | Following count 100% accurate | [W] [ ] [ ] | Validated with count_follow_records |
| 10 | Follow import → sidebar "Following" | [W] [ ] [ ] | |
| 11 | Dead DID accounts with labels | [W] [ ] [ ] | |
| 12 | Saved feeds import → sidebar "Feeds" | [W] [ ] [ ] | |
| 13 | Profile stats (followers/following/posts) | [W] [ ] [ ] | |
| 14 | Refresh follows | [W] [ ] [ ] | |
| 15 | Unlink cleanup (follows + feeds) | [W] [ ] [ ] | |
| 16 | Mutual friends | [W] [ ] [ ] |
| 17 | Session expiry error | [ ] [ ] [ ] | Not tested |

## 🐘 Mastodon Account Linking

| # | Feature | [W] [P] [N] | Notes |
|---|---------|-------------|-------|
| 18 | OAuth flow (instance → authorize → linked) | [ ] [P] [ ] | Works but lands on localhost:5173, successful after changing to 1420 |
| 19 | Follow import → sidebar "Following" | [W] [ ] [ ] | |
| 20 | Hashtag import → sidebar "Hashtags" | [W] [ ] [ ] | "showing posts from hashtags" |
| 21 | Hashtag cleanup on unlink | [W] [ ] [ ] | Works now |
| 22 | Profile stats after re-link | [W] [ ] [ ] | |
| 23 | Feed posts (timeline) | [W] [ ] [ ] | Hashtag posts confirmed |

## 🦊 Lemmy Account Linking

| # | Feature | [W] [P] [N] | Notes |
|---|---------|-------------|-------|
| 24 | Credential login (platform detect → form → link) | [W] [ ] [ ] | |
| 25 | Username parsing (not @unknown@) | [ ] [ ] [N] | Still says "@unknown@lemmy.zip" |
| 26 | Community import → sidebar "Subscriptions" | [W] [ ] [ ] | 3 communities imported |
| 27 | Feed posts from communities | [W] [ ] [ ] | "subscriptions are showing up now" |
| 28 | Post formatting (title / community · user) | [ ] [ ] [N] | Post title should show up above the name of the user, at the very top of the card, community name should show up as a chip at the top right of the post that can be clicked to visit the community directly in bytescape (for now can just open a new browser tab in the UI that is native to the platform clicked) |
| 29 | Community cleanup on unlink | [W] [ ] [ ] | Just applied, needs re-test |
| 30 | Profile stats (post count) | [ ] [ ] [N] | Zeros across the board |

## 🔍 Platform Detection

| # | Feature | [W] [P] [N] | Notes |
|---|---------|-------------|-------|
| 31 | Mastodon detection → OAuth flow | [W] [ ] [ ] | indieweb.social confirmed |
| 32 | Pixelfed detection → OAuth flow | [ ] [P] [ ] | Lands on localhost:8080 when complete, gives following error: ""Mastodon token exchange failed: Failed to parse token response: invalid type: string" |
| 33 | Lemmy detection → credential form | [W] [ ] [ ] | lemmy.zip confirmed |
| 34 | PieFed detection → unsupported error | [W] [ ] [ ] | Clear error message shown |
| 35 | Unknown instance → clear error | [ ] [ ] [ ] | Not tested |

## 📰 Feed & Posts

| # | Feature | [W] [P] [N] | Notes |
|---|---------|-------------|-------|
| 36 | Interest-based feed | [W] [ ] [ ] | Since Sprint 09 |
| 37 | Combined feed (all sources merged) | [W] [ ] [ ] | Bluesky + Mastodon + Lemmy |
| 38 | Post author info (avatar, name, handle, source) | [W] [ ] [ ] | |
| 39 | Post actions (likes/shares/replies) | [ ] [ ] [N] | Buttons exist, but don't function|
| 40 | Post media — images (full-width, no crop) | [W] [ ] [ ] | Code in place, not rendering |
| 41 | Post media — videos (autoplay muted loop) | [ ] [P] [ ] | Need to implement filtering by content type to check this, since videos on mastodon/bluesky are rare, could also look into adding a loops account |
| 42 | Post media — lightbox (full-screen viewer) | [W] [ ] [ ] | Code in place, not rendering |
| 43 | YouTube embeds | [W] [ ] [ ] | |
| 44 | SoundCloud/youtube music embeds | [ ] [ ] [N] | Soundcloud/bandcamp not tested, which check once implemented posting, youtube music doesn't work, just functions as a link, but not sure if it's supported by youtube, could we make our own detection and auto player? |
| 45 | Link cards (thumbnail + title + desc) | [W] [ ] [ ] | Not tested |

## 📂 Sidebar & Navigation

| # | Feature | [W] [P] [N] | Notes |
|---|---------|-------------|-------|
| 46 | CategorySidebar (all 4 categories expandable) | [W] [ ] [ ] | |
| 47 | Subscription chips (clickable, enable/disable) | [W] [ ] [ ] | |
| 48 | TabBar (tabs + close buttons) | [W] [ ] [ ] | |
| 49 | Hamburger menu (all options) | [W] [ ] [ ] | |
| 50 | Interest picker (55 interests, 10 cats) | [W] [ ] [ ] | |
| 51 | Interest picker hidden with linked accounts | [W] [ ] [ ] | |

## 🏠 Accounts Screen

| # | Feature | [W] [P] [N] | Notes |
|---|---------|-------------|-------|
| 52 | Account list with provider badges | [W] [ ] [ ] | |
| 53 | Account card (username, date, stats) | [ ] [P] [ ] | Bluesky stats ✓, Mastodon stats ✓, Lemmy needs work |
| 54 | Bluesky add form (handle + app password) | [W] [ ] [ ] | |
| 55 | Fediverse add card (two-step detect) | [W] [ ] [ ] | Mastodon OAuth + Lemmy creds both work |
| 56 | Unlink with confirm dialog | [W] [ ] [ ] | |
| 57 | Success notification toast | [ ] [P] [ ] | Works for mastodon if the redirect is made to the correct local host, didn't see it for bluesky  or other accounts |
| 58 | Error display (readable, no HTML) | [W] [ ] [ ] | PieFed error confirmed readable |

## 👤 User Profiles (Sprint 15 — OLD, replaced by Sprint 16)

## 👤 Profile Rebuild (Sprint 16)

## 👤 Profile Rebuild (Sprint 16)

| # | Feature | [W] [P] [N] | Notes |
|---|---------|-------------|-------|
| 62 | 3-column layout (friends left | profile center | following right) | [ ] [P] [ ] | Right layout, but the text from the side columsn overflows outside of the outer columns, so we need to make those columns wider, and format the text to be more conducive to overflows|
| 63 | Terminal theme (dark, green, monospace) | [W] [ ] [ ] | |
| 64 | 1999 GeoCities theme (bright, Comic Sans, starfield) | [W] [ ] [ ] | |
| 65 | Windows XP Aero theme (light, blue, rounded panels) | [W] [ ] [ ] | |
| 66 | Avatar (150px, center-left, square, NOT overlapping banner) | [ ] [P] [ ] | avatar exists but unable to edit |
| 67 | Profile details as chips (location, age, occupation, status, pronouns, website, interests) | [W] [ ] [ ] | |
| 68 | Add/remove detail chips in edit mode | [ ] [ ] [ ] | I didn't ask for this, that is not how we want edit mode to work. |
| 69 | Extended profile fields (location, website, pronouns, relationship, birthday, occupation, interests) | [ ] [W] [ ] | We want custom sections to, we need to rethink how the profile editing works overall|
| 70 | Birthday auto-calculates age display | [ ] [P] [ ] | This works, but I do also want to see the birthday, which is kind of more important than age.  Never really asked for that in general. |
| 71 | Friends sidebar (mutual follows with avatars) | [W] [ ] [ ] | |
| 72 | Following sidebar (all follows with external indicator) | [ ] [P] [ ] | Works but there is no reason to not show avatars on follows as well as friends|
| 73 | Wall tab — 1999 guestbook style | [W] [ ] [ ] | Style is fine |
| 74 | Wall — persistent posts (not local state) | [ ] [ ] [N] | Does not seem to save, and there is a completely black screen when you hist "submit entry" (which also happens when you save any edits in the edit tab)|
| 75 | Wall — mutual follows only can post | [ ] [ ] [ ] | Have not been able to test this yet, will test once social interactions are fully in. |
| 76 | Wall — alternating row colors, visitor counter, "Sign My Guestbook!" | [ ] [ ] [ ] | Unknown |
| 77 | Posts tab — paginated user posts via PostCard | [W] [ ] [ ] | |
| 78 | Edit tab — all fields editable with theme picker | [W] [ ] [ ] | |
| 79 | Interests tag input (add/remove) | [ ] [ ] [N] | Black screen when saving, no suggestions from entry, doesn't save|
| 80 | Relationship status dropdown | [ ] [P] [ ] | Add tagging a person with your relationship to them |
| 81 | Avatar/header upload in edit mode | [ ] [ ] [N] | Only option for editing is header, no avatar, but even header doesn't actually work |
| 82 | Theme persistence (save → reload → theme remembered) | [W] [ ] [ ] | Black screen after saving, but does persist |
| 83 | Author click → internal profile (Bytescape users) | [ ] [ ] [ ] | We have not made multiple accounts yet, so not tested, will let you know |
| 84 | Author click → external link (Mastodon/Bluesky/Lemmy) | [W] [ ] [ ] | |
| 85 | Follow/unfollow button on other user's profile | [ ] [ ] [ ] | Have not tested yet |

## 📱 General UX

| # | Feature | [W] [P] [N] | Notes |
|---|---------|-------------|-------|
| 59 | Feed layout width (600px max) | [W] [ ] [ ] | |
| 60 | Logout (clears localStorage, reloads) | [W] [ ] [ ] | |
| 61 | Responsive layout | [W] [ ] [ ] | |

---

## 🔁 Reactions (Sprint 21)

| # | Feature | [W] [P] [N] | Notes |
|---|---|---|---|
| 103 | Bluesky like toggle ON ( ❤️ button) | [ ] [ ] [ ] | Should create like on bsky.app |
| 104 | Bluesky like toggle OFF (click ❤️ again) | [ ] [ ] [ ] | Should remove like from bsky.app |
| 105 | Mastodon like toggle ON | [ ] [ ] [ ] | Should create favourite on instance |
| 106 | Mastodon like toggle OFF | [ ] [ ] [ ] | Should remove favourite |
| 107 | Local counts update immediately | [ ] [ ] [ ] | Click emoji → count changes without refresh |
| 108 | Reaction swap (😢 → 👍) | [ ] [ ] [ ] | Old one removed, new one added, counts update |
| 109 | Author click → Bluesky profile (bsky.app) | [ ] [ ] [ ] | Should open in new tab |
| 110 | Author click → Mastodon profile (instance) | [ ] [ ] [ ] | Should open in new tab |
| 111 | Author click → Bytescape profile (no author_url) | [ ] [ ] [ ] | Should open internal profile tab |

---

## Summary

| Status | Count |
|--------|-------|
| Working | 46 |
| Partially | 7 |
| Not Working | 5 |
| Untested | 24 |

## Known Issues

1. **#4 Bluesky OAuth in login flow** — Regression, not tested since Sprint 10, now fails
2. **#5 Mastodon OAuth in login flow** — Fails with "Missing or invalid Authorization header" during signup (no JWT yet)
3. **#18 OAuth redirect port** — Lands on `localhost:5173` instead of `localhost:1420`. `frontend_url` config mismatch.
4. **#25 Lemmy username** — Still `@unknown@lemmy.zip`. `fetch_site_profile` fallback not working for this instance.
5. **#28 Lemmy post formatting** — Title should be at top of card; community name as clickable chip at top right.
6. **#30 Lemmy profile stats** — All zeros (inactive communities).
7. **#32 Pixelfed token exchange** — `"invalid type: string"` when parsing token response. Different format than Mastodon.
8. **#39 Post actions** — Like/share/reply buttons exist but don't function.
9. **#41 Video content** — Rare on Mastodon/Bluesky; needs video-heavy source (e.g. Loops).
10. **#44 YouTube Music embed** — Not detected as embed, just renders as link.
11. **#57 Success notification** — Only shows for OAuth callback, not for credential-based linking.

---

## 🗓️ Events (Sprint 20)

| # | Feature | [W] [P] [N] | Notes |
|---|---------|-------------|-------|
| 86 | Sort order (ascending chronological, oldest first) | [W] [ ] [ ] | Past tab, All tab |
| 87 | Local timezone display | [Y] [ ] [ ] ||
| 88 | Full event description / content | [ ] [ ] [N] | Should show HTML or plain text, not truncated |
| 89 | Event picture renders | [ ] [ ] [N] | Should see banner image on cards |
| 90 | Like / heart button on event | [ ] [ ] [N] | Toggle on click |
| 91 | Comment button + list on event | [ ] [ ] [N] | Should open comments, show existing, allow posting |
| 92 | Share count shown on event | [ ] [ ] [N] | Placeholder count, not functional yet |

---

## 💬 Matrix Chat (Sprint 21)

| # | Feature | [W] [P] [N] | Notes |
|---|---|---|---|
| 93 | `/.well-known/matrix/client` returns correct JSON | [ ] [ ] [ ] | |
| 94 | Matrix login with Bytescape JWT works | [ ] [ ] [ ] | `org.matrix.login.jwt` |
| 95 | Whoami shows correct MXID | [ ] [ ] [ ] | e.g., `@alice:bytescape.social` |
| 96 | Create DM room from friend click | [ ] [ ] [ ] | Click friend → chat opens |
| 97 | Send text message in sidebar chat | [ ] [ ] [ ] | Type + Enter |
| 98 | Receive text message in sidebar chat | [ ] [ ] [ ] | Two browsers / incognito |
| 99 | Expand button opens full-screen Chat tab | [ ] [ ] [ ] | ⛶ icon |
| 100 | Full-screen Chat tab shows room list + messages | [ ] [ ] [ ] | 2-pane layout |
| 101 | Back button returns to room list | [ ] [ ] [ ] | ← in sidebar |
| 102 | Logout disposes Matrix client cleanly | [ ] [ ] [ ] | No sync errors in console |

---

## 💬 Bluesky DM Chat (Sprint 22)

| # | Feature | [W] [P] [N] | Notes |
|---|---|---|---|
| 103 | `GET /api/chat/conversations` loads Bluesky DMs | [ ] [ ] [ ] | |
| 104 | Conversation list shows names, avatars, last message preview | [ ] [ ] [ ] | |
| 105 | Clicking conversation opens message history | [ ] [ ] [ ] | |
| 106 | Sending a message appears in Bytescape immediately | [ ] [ ] [ ] | |
| 107 | Sent message appears in Bluesky app | [ ] [ ] [ ] | Verify on official app |
| 108 | Replies from Bluesky app appear in Bytescape after reload | [ ] [ ] [ ] | |
| 109 | Expand button opens full-screen Chat tab | [ ] [ ] [ ] | |
| 110 | Full-screen Chat tab shows platform filter dropdown | [ ] [ ] [ ] | Bluesky / All |
| 111 | Platform filter hides other platforms (when added later) | [ ] [ ] [ ] | Currently Bluesky only |
| 112 | Clicking friend in FRIENDS tab opens existing DM or shows toast | [ ] [ ] [ ] | "Start this DM in Bluesky first" |
| 113 | No Matrix "Initializing chat..." placeholder | [ ] [ ] [ ] | Should not see this anymore |

---
