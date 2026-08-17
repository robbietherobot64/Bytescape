# User Testing Checklist — Fused Story-1.1 Build (`test.bytescape.social`)

**Environment:** `https://test.bytescape.social` (v1 backend :8091 + fused frontend static :8099)
**Identity path:** Real Bluesky login (you are the first/only user)
**Fused story:** BYTES-100 — Customizable Profile & Identity (v1 rebuild), merge `2784651c`
**Date:** 2026-08-15

---

## How to use

1. Open `https://test.bytescape.social/` in a fresh/incognito browser (clean localStorage).
2. Work the checklist top-to-bottom. For each case record **PASS / FAIL / NOTE**.
3. Any FAIL → note the exact screen, action, and error text; report it.
4. This is the **first user on an empty DB** — every record you create is real test data that will persist.

---

## 1. Login / Auth

| # | Action | Expected | Result |
|---|--------|----------|--------|
| 1.1 | Open `https://test.bytescape.social/` | Landing page renders: "BYTESCAPE — your home on the open web" + "🦋 Sign in with Bluesky" | Pass |
| 1.2 | Click **Sign in with Bluesky** | Redirect to `bsky.social/oauth/authorize?…&request_uri=…` (Bluesky auth page) | Pass |
| 1.3 | Sign in with a real Bluesky account (e.g. `lovingisliving.bsky.social`) | Bluesky shows the consent screen ("Bytescape… wants to access your account") | Pass |
| 1.4 | Approve / allow access | Redirect back to `test.bytescape.social`, app authenticates you | Pass |
| 1.5 | After redirect | You land on your profile/feed, **logged in** (no error toast, no "invalid data submitted") | Pass |
| 1.6 | In another tab, hard-refresh the main tab | Session persists; you stay logged in (token in localStorage, no re-auth) | Pass |
| 1.7 | Reload `test.bytescape.social/` | Does NOT show login screen again (recognizes existing session) | Pass |
| 1.8 | Check the account is your real one | Profile/@handle matches the Bluesky account you used | Pass |

**Failure markers (report if seen):** `The data you submitted is invalid` · `invalid_client_metadata` · blank/OAuth error page after approve · 403 on `/` · 404 on `/@handle`.

---

## 2. Profile (BYTES-100 core)

| # | Action | Expected | Result |
|---|--------|----------|--------|
| 2.1 | Go to `https://test.bytescape.social/@<your-handle>` | Profile page renders: **grid layout**, banner + avatar, display name, handle | Pass |
| 2.2 | Profile stats row | **No `undefined`/`NaN` values** — shows `0 posts / 0 followers / 0 following` (empty DB) | ***STATS STILL NOT FULLY IMPORTING, SHOULD HAVE "99 followers 219 following 90 posts", BUT ONLY SHOWING 0, 1, AND 214***** Partial - Only following stat is accurate.  Followers and posts are not accurate. |
| 2.3 | Profile toolbar | Toolbar buttons present and clickable (Edit Profile / follow / message as applicable) | Pass |
| 2.4 | Tabs under profile | Tab row present (Posts / Replies / Likes / etc. per design); switching tabs does not blank the page | ****STILL NOT PRESENT AS OF LAST TEST**** Fail, not present at all.|
| 2.5 | Interests | Interests section renders (empty state or placeholder, no error) | ****TUTORIAL STILL RUNS AS OF LATEST TEST, EVERY LOGIN***  Pass (but the tutorial still runs for some reason, just for the interests)|
| 2.6 | Visitor counter | "👁 Visitors" widget visible somewhere on profile; count increments on reload | ****VISITOR COUNTER DOES NOT INCREMENT AT ALL***  Partial - counter there but doesn't increment (anonymous logged out views do not register and don't see counter at all when logged out - can't scroll down)|
| 2.7 | Edit profile (if enabled) | Open edit → display name/avatar/bio fields load your Bluesky data, no crash | Pass |
| 2.8 | Save an edit | Profile reflects the change after save (image/name/bio) | Partial - Bio and name still not saving on logout, but others are saving, hometown, pronouns, birthday, working.  Adding a custom page works, but if you log out it STILL does not save. Etc. |
| 2.9 | Refresh after any edit | Edited values persist (server round-trip, not just client state) | Pass - refresh is ok, logout is STILL not |

---

## 3. Feed / Wall

| # | Action | Expected | Result |
|---|--------|----------|--------|
| 3.1 | Create a post from your profile | Post form accepts text, publishes | ***STILL AN ISSUE*** Fail - no post option available |
| 3.2 | After posting | Post appears in your feed/wall immediately | Fail - see above |
| 3.3 | Hard-refresh after posting | Post **persists** (server-backed, not lost) | Fail - see above |
| 3.4 | Profile stats after posting | Count updates: `1 post` (no longer all zeros) | Fail - see above |
| 3.5 | Comment on your own post | Comment posts and renders under the post | STILL Fail - tested direclty, does not work |
| 3.6 | Reload after commenting | Comment persists | Fail |
| 3.7 | Feed empty-state (if fresh view) | If a feed view has no content, shows a clean empty state, not a crash | Didn't test |
| 3.8 | Cross-check handle in URL | `/@<handle>` maps to the right account's wall | Pass |

---

## 4. Identity / Link

| # | Action | Expected | Result |
|---|--------|----------|--------|
| 4.1 | Confirm linked identity | Your profile reflects the Bluesky identity (handle/avatar imported from bsky) | Pass! |
| 4.2 | OAuth metadata reachable | `GET https://test.bytescape.social/oauth/client-metadata.json` returns JSON with `client_id` = `https://test.bytescape.social/oauth/client-metadata.json` and same-origin `client_uri` = `https://test.bytescape.social` | STILL Fail - error code: 1010 |
| 4.3 | Public API healthy | `GET https://test.bytescape.social/api/health` → `{"status":"ok","database":"connected"}` | Fail - error code: 1010 |
| 4.4 | Sign out | Sign-out control logs you out; returning to `/` shows the landing/login screen again | Pass |
| 4.5 | Re-login after sign-out | Full OAuth again completes successfully (loop is stable, not one-shot) | Pass |

---

## 5. User submitted feedback

5.1 - Editing the profile header results in content overflow, and requires the window to scroll, which is not ideal.  Instead, it should dynamically adjust the position and size of content to fit the shape of the window as best as it can.  There is a lot of unused space in the profile header that can be used to optimize the layout of the content.  Maybe the widget itself can even become a grid that the different content pieces can be dragged around and resized on the widget canvas to the user's preference.  But by default, it should do its best to optimize the layout.
5.2 - Lose the interests from the profile entirely.  Let's keep that as a feed feature, and something users have the option of adding if they want, but we don't need to take up so much space for it on the profile.  We can get rid of it from the profile header as well, we don't need them showing up there at all.
5.3 - Resizing widgets can be pretty finicky.  Due to the aforementioned scroll issue, it's hard to tell where the resize icon is, and it's hard to see and grab overall, it's not really quite aligned with the corner.  That definitely needs to be cleaned up.
5.4 - Let's change up the way editing widgets works.  Each widget has a gear icon at the top right.  When clicked, it pops up a generic theme picker.  Let's remove that from every widget and instead have a "Edit Theme" button next to the Add Widget button up top.  While we're at it, we need to fully rework this theme picker.  However, I think that is more in depth than we have time for here, but let's note this for future sprints.
5.5 Missing the [+] button from the profile feed, with the options for Post and Import
5.6 Add Widget results in a huge version of the widget, rather than an ideal version of the widget, and when you try to resize it, it glitches to a small height that cannot get any taller, only wider.  Or sometimes the opposite, super tall that can't get any smaller, only wider/narrower.  It should also snap to the closest available space, and resize to it if it is close to the right size.  It should be an intelligent and flexible widget system.
5.7 The overall layout and default aethetics needs to be more free form and chaotic, like a geocities (neocities) site.  Themes need to lean more in the direction of that aesthetic, even the terminal one.  Sharp corners on all windows, space between sections, images or patterns for backgrounds and on widgets themselves, thick borders and shadows, etc.  This needs to be top of the line web design, straight out of 1999.

## Test Data / Notes

- DB starts at **0 users** — this run makes your account the first and only record.
- **Known manual step:** completing the real Bluesky credential/consent flow is the one action an automated agent can't perform for you; it's your login.
- After testing, key artifacts are: merged profile grid (Team B normalizeProfile), ProfileScreen/App (Team C), toolbar (Team A).

---

## Result Summary

| Area | Pass | Fail | Notes |
|------|------|------|-------|
| Login/Auth (1.1–1.8) | | | |
| Profile (2.1–2.9) | | | |
| Feed/Wall (3.1–3.8) | | | |
| Identity/Link (4.1–4.5) | | | |
| **TOTAL** | | | |

**Blocking FAILs:** any #1.x or #2.2 failure blocks release. Everything else is reportable but non-blocking.
