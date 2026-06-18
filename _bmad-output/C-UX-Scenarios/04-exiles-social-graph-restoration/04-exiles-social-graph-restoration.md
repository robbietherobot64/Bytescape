# 04: Exile's Social Graph Restoration

**Project:** Bytescape
**Created:** 2026-06-14
**Method:** Whiteport Design Studio (WDS)

---

## Transaction (Q1)

**What this scenario covers:**
A user who has already onboarded adds another import or linked account and sees their connections mapped to live accounts on the fediverse, plus RSS feeds for people not yet on the fediverse. The social graph is reconstructed as a patchwork — each source adds another layer of connections.

---

## Project Goal (Q2)

**Goal:** Import success — social graph mapping is what makes import meaningful. If connections are restored, the user's social graph becomes a living network.
**Objective:** Also serves Account linking rate — each mapped connection is a reason to stay.

---

## User & Situation (Q3)

**Persona:** Digital Exile (High priority)

**Situation:** They've already onboarded and imported one archive. Now they're adding another — maybe Facebook first, now Instagram. Or they linked Bluesky and want to see if their follows are on Bytescape. They're methodically building out their social graph, piece by piece, like a patchwork. Each import adds another layer.

---

## Driving Forces (Q4)

**Hope:** That each new import adds real connections — people they can follow right now, not just names on a list. That their social graph grows visibly with each piece of the patchwork.

**Worry:** That after all the effort of multiple imports, they'll end up with a fragmented collection of dead usernames and no real way to reconnect with the people behind them.

---

## Device & Starting Point (Q5 + Q6)

**Device:** Mobile-first — adding to your social graph should be just as easy on mobile as desktop. Desktop is the differentiator only for profile customization.

**Entry:** Already logged in, already onboarded. Navigate to Settings → Linked Accounts → "Add account" or "Import another archive." This isn't onboarding — it's building out.

---

## Best Outcome (Q7)

**User Success:**
Each import reveals new connections — "12 on the fediverse, 38 via RSS, 150 not yet reachable" — and they can follow them all with one click. Their social graph grows visibly with each piece of the patchwork. Even people still inside walled gardens are visible via RSS.

**Project Success:**
Users who add a second import/link have 3x higher retention than single-import users. Average connections per user grows with each linked account.

---

## Shortest Path (Q8)

1. **Import upload (settings)** — From Linked Accounts, select platform, upload ZIP or connect account. Mobile-friendly, streamlined.
2. **Import processing (background)** — Processing happens in background. Push notification when done.
3. **Import results (compact)** — Notification: "847 posts, 12 new connections found. View details →"
4. **Import history** — Review all imports. Connections mapped across sources: ActivityPub follows, Bluesky connections, AND RSS feeds for people not on the fediverse. "12 on the fediverse · 38 via RSS · 150 not yet reachable"
5. **Following list** — Patchwork of connections from every source in one place. Live ActivityPub follows, Bluesky connections, RSS subscriptions showing public posts. The graph grows with each piece. ✓

---

## Trigger Map Connections

**Persona:** Digital Exile (High priority)

**Driving Forces Addressed:**
- ✅ **Want:** Reclaim identity and data — connections restored across all sources
- ✅ **Want:** Rebuild social graph quickly — patchwork approach, each source adds layers
- ❌ **Fear:** Social isolation — RSS feeds mean even people inside walled gardens are visible
- ❌ **Fear:** Fragmented dead usernames — deterministic matching via platform linking

**Project Goal:** Import success (social graph mapping), Account linking rate

---

## RSS Considerations

RSS feeds create an odd dichotomy — users on the outside of walled gardens, viewing content from inside through a crack in the wall. Limitations to explore:
- No interaction with RSS-sourced content (like, comment not possible)
- Only public posts are visible
- Some platforms block RSS entirely (Facebook, Instagram)
- RSS-Bridge or similar tools may be needed for platforms without native RSS
- Feed freshness depends on polling interval

Even with limitations, RSS is valuable: it means losing a connection entirely is the exception, not the default.

---

## Scenario Steps

| Step | Folder | Purpose | Exit Action |
|------|--------|---------|-------------|
| 04.1 | `04.1-import-upload-settings/` | Add another import or link from settings | Starts import |
| 04.2 | `04.2-import-processing-background/` | Processing runs in background, notification when done | Taps notification |
| 04.3 | `04.3-import-results-compact/` | Compact results with connection summary | Taps "View details" |
| 04.4 | `04.4-import-history/` | Review all imports, see connections across sources | Reviews or follows suggested connections |
| 04.5 | `04.5-following-list/` | See patchwork of connections from every source ✓ | Scenario success |