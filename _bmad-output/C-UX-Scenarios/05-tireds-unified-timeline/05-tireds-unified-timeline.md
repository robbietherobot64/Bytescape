# 05: Tired's Unified Timeline

**Project:** Bytescape
**Created:** 2026-06-14
**Method:** Whiteport Design Studio (WDS)

---

## Transaction (Q1)

**What this scenario covers:**
A user links their Bluesky, Mastodon, and/or Lemmy accounts and sees all content in a single feed — no app-switching, no identity fragmentation. They can read, like, comment, and post across platforms from one place.

---

## Project Goal (Q2)

**Goal:** Account linking and cross-platform engagement
**Objective:** Also serves Federation health — native cross-platform interaction proves Bytescape's fediverse integration

---

## User & Situation (Q3)

**Persona:** Fediverse Tired (Medium-High priority)

**Situation:** They have accounts on Mastodon and Bluesky, maybe Lemmy too. They check three tabs every morning. They heard about Bytescape from a "unified fediverse client" thread on Mastodon. They're on their phone during their morning scroll, thinking "if this actually works, I could close two of these tabs permanently." Skeptical but hopeful — they've tried other "unified" clients and they always compromise something.

---

## Driving Forces (Q4)

**Hope:** That linking their accounts actually works — one feed, all their content, native interactions. No compromise, no missing features.

**Worry:** That "unified" means watered down — can't post to Bluesky from here, can't see Lemmy threads properly, likes don't federate back. Another client that promises everything and delivers half.

---

## Device & Starting Point (Q5 + Q6)

**Device:** Mobile-first — morning scroll on the phone is the primary use case

**Entry:** Heard about Bytescape from a "unified fediverse client" thread on Mastodon. Typed bytescape.social, signed up, chose "Link an account" on the Welcome page.

---

## Best Outcome (Q7)

**User Success:**
Both accounts linked in under 2 minutes. Feed shows Mastodon toots and Bluesky skeets in one timeline. They like a Mastodon post from Bytescape and it federates back. They close two browser tabs permanently.

**Project Success:**
The unified feed works across 3+ ActivityPub implementations. Users with linked accounts are more active than those without.

---

## Shortest Path (Q8)

1. **OAuth callback** — Link Bluesky via OAuth. Redirect back with account connected. Prompt: "Link another? Add Mastodon." Link Mastodon the same way.
2. **Unified feed** — One timeline, both sources. Interleaved by time, platform indicators visible. Like, comment, boost work natively.
3. **Compose post** — Write a post. Choose which platforms to post to: Bluesky, Mastodon, or both. Cross-platform posting from one box. ✓

---

## Trigger Map Connections

**Persona:** Fediverse Tired (Medium-High priority)

**Driving Forces Addressed:**
- ✅ **Want:** One timeline, one identity — all sources in one feed
- ✅ **Want:** Interact natively across platforms from one place
- ❌ **Fear:** Fragmentation exhaustion — one feed eliminates app-switching
- ❌ **Fear:** Compromise/missing features — native interactions prove it works

**Project Goal:** Account linking, Cross-platform engagement, Federation health

---

## Scenario Steps

| Step | Folder | Purpose | Exit Action |
|------|--------|---------|-------------|
| 05.1 | `05.1-oauth-callback/` | Link accounts via OAuth, prompt to link more | Finishes linking accounts |
| 05.2 | `05.2-unified-feed/` | One timeline with all sources, native interactions | Taps compose |
| 05.3 | `05.3-compose-post/` | Write post, choose platforms, cross-post ✓ | Posts to selected platforms |