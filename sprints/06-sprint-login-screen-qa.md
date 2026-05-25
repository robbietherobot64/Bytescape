# Sprint Q&A — Login Screen & Frontend Direction

**Date:** 2026-05-22
**Status:** Pre-implementation Q&A

---

## Current State

After the reboot:
- **Old frontend** (`bytescape-web/`) deleted
- **New frontend** (`bytescape-frontend/`) has a barebones terminal boot, login form, tab bar, feed stub, profile stub
- **Server** runs on localhost:8080 with working signup/login
- The old Bluesky/Mastodon OAuth flows use Tauri `invoke()` which doesn't work in a browser

## Questions Before Building Login Screen

### Q1: Login method dropdown — technical feasibility

You want Bluesky, Mastodon, and other fediverse OAuth as login methods. These require OAuth callbacks — the user authenticates on an external site, then gets redirected back with a token.

On the old Tauri app, this was handled by an embedded callback server. In a web app, OAuth callbacks require a reachable URL. During local development (`localhost:1420`), this works via redirects. But once deployed, it requires `bytescape.social` to handle the callback.

**For MVP on localhost, which approach?**
- **A)** Build the OAuth flows now (they'll work on localhost and bytescape.social)
- **B)** Ship email-only for MVP, add Bluesky/Mastodon OAuth as a sprint after

### Q2: Dropdown UI style

You said "dropdown that says 'Select login method'". How do you picture this?
- A `<select>` element with options?
- A set of retro pixelated buttons that expand?
- A terminal-style menu where you type the number?

### Q3: "Other fediverse accounts" — what does this look like?

For Lemmy, PieFed, Pixelfed — these are all ActivityPub servers. Signing in typically requires:
1. User enters their instance URL (e.g. `mastodon.social`)
2. Gets redirected to that instance's OAuth page
3. Comes back with an auth token

This is more complex than email. Should I build a generic "ActivityPub OAuth" flow that works for any server? Or stub it for now and say "coming soon"?

### Q4: Interest popup on first login

When a user signs up with email and lands on the feed for the first time, they see a popup to pick interests/hashtags. Once they select, those hashtags populate the feed.

Where do the posts come from? The server doesn't have a feed endpoint yet that fetches posts by hashtag from the fediverse. Should the popup just *store* the selected interests (localStorage) and show them as chips on the feed, with actual content coming later when the feed pipeline is built?
