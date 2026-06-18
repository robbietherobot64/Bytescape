# 07: Tired's Community Hub

**Project:** Bytescape
**Created:** 2026-06-14
**Method:** Whiteport Design Studio (WDS)

---

## Transaction (Q1)

**What this scenario covers:**
A user discovers and browses forum-style communities on Bytescape — organized as a traditional hierarchical directory by topic, with a search bar for directed discovery. Communities are a global pool across all instances (no local/all distinction). They join threads, post replies, subscribe to communities for feed content, or view a community-specific feed. Community discovery that works and spreads users across communities, not into super-communities.

---

## Project Goal (Q2)

**Goal:** Cross-platform engagement and Federation health
**Objective:** Communities that federate with Lemmy/Piefed prove Bytescape's integration goes beyond microblogging. Forum activity creates social ties that drive retention.

---

## User & Situation (Q3)

**Persona:** Fediverse Tired (Medium-High priority)

**Situation:** They're on Lemmy for community discussions, constantly switching apps. They open Bytescape's Forums tab and find communities organized by topic hierarchy — Fediverse > Mastodon, Friendica, Piefed, etc. — with posts from multiple instances combined under the same topic. They search for a specific topic, find a thread, reply. No app-switching needed. They may also click on a post from a community they subscribed to via a linked Lemmy account.

---

## Driving Forces (Q4)

**Hope:** That community discussion actually works in one place — they can browse by topic, find communities organically, and participate without switching apps. The hierarchy feels natural, like forums they remember.

**Worry:** That it's another fragmented experience — communities are siloed by instance, the hierarchy is confusing, or they can't find anything because the fediverse is too spread out.

---

## Device & Starting Point (Q5 + Q6)

**Device:** Mobile-first — forum browsing and thread participation happen on the phone during downtime

**Entry:** Already on Bytescape, browsing their unified feed. They tap the Forums tab, or click on a post from a community they subscribed to via a linked Lemmy account.

---

## Best Outcome (Q7)

**User Success:**
They find a community they care about in under 30 seconds — by browsing the hierarchy or searching. They read a thread, post a reply, and it federates back to Lemmy. They didn't have to switch apps.

**Project Success:**
Forum activity creates social ties that drive retention. Users who participate in forums have higher return rates.

---

## Shortest Path (Q8)

1. **Forums tab** — Open the Forums tab. See hierarchical directory of topics with search bar at the top.
2. **Forum hierarchy** — Browse by topic: Technology > Programming > Rust. Or search "rust" in the search bar.
3. **Community** — View a community page. Subscribe for more content in their feed, or jump directly into a thread.
4. **Thread detail** — Read a thread. See replies from multiple instances. Post a reply. It federates back. ✓

---

## Trigger Map Connections

**Persona:** Fediverse Tired (Medium-High priority)

**Driving Forces Addressed:**
- ✅ **Want:** One timeline, one identity — communities in one place, no app-switching
- ✅ **Want:** Community belonging without fragmentation
- ❌ **Fear:** Fragmentation exhaustion — hierarchical directory and global pool solve discovery
- ❌ **Fear:** Community apathy — topic-based hierarchy spreads users across communities naturally

**Project Goal:** Cross-platform engagement, Federation health

---

## Forum Directory Design

- **Default view:** Old-school hierarchical forum with search bar — not a sortable table
- **Advanced view:** Sortable stats table (active users, posts, comments, last activity, creation date) available in advanced settings, not primary view
- **No local/all distinction:** Communities are a global pool across all instances. fediverse@lemmy.social and fediverse@piefed.social both appear under the same Fediverse topic section
- **Topic hierarchy:** Child communities organized by topic — e.g., Fediverse > Mastodon, Friendica, Piefed
- **Goal:** Spread users across communities based on interests and curiosities, not concentrate them in super-communities

---

## Scenario Steps

| Step | Folder | Purpose | Exit Action |
|------|--------|---------|-------------|
| 07.1 | `07.1-forums-tab/` | Open Forums tab, see hierarchical directory with search | Browses hierarchy or searches |
| 07.2 | `07.2-forum-hierarchy/` | Browse by topic or search for a specific community | Selects a community |
| 07.3 | `07.3-community-page/` | View community page, subscribe for feed content, or enter a thread | Subscribes or enters thread |
| 07.4 | `07.4-thread-detail/` | Read thread, post reply, see federated replies | Posts reply (federates back) |