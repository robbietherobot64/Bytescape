# 03: Explorer's Quick Look

**Project:** Bytescape
**Created:** 2026-06-14
**Method:** Whiteport Design Studio (WDS)

---

## Transaction (Q1)

**What this scenario covers:**
A user who isn't ready to import anything can still find interesting content within 60 seconds — by picking interests that populate their feed with live posts from the fediverse. This proves value without commitment.

---

## Project Goal (Q2)

**Goal:** Return rate (≥30% within 7 days) — low-commitment path proves value before import
**Objective:** Also serves Feed utility — interest picker populates a functional feed within seconds

---

## User & Situation (Q3)

**Persona:** Curious Explorer (Highest priority)

**Situation:** They just signed up and chose "Pick interests" or tried to skip all onboarding. They're on their phone, thinking "here we go again, another empty fediverse platform." The interest picker appears and they can't skip without picking at least 3 interests. They select a few topics and custom terms, and suddenly the feed has content. Not their content, but content they care about.

---

## Driving Forces (Q4)

**Hope:** That within 60 seconds they can see something worth staying for — topics they care about, posts from real people, proof this platform isn't another ghost town.

**Worry:** That the interest-based content will feel generic or irrelevant, like "trending on Twitter" rather than something tailored to them. And that they'll be forced to do setup work before seeing anything.

---

## Device & Starting Point (Q5 + Q6)

**Device:** Mobile — quick-check scenario, phone in hand, 60 seconds to prove value

**Entry:** Just completed sign up, chose "Pick interests" on the Welcome page. Or tried to skip onboarding, hit the 3-interest minimum gate.

---

## Best Outcome (Q7)

**User Success:**
Within 60 seconds of signing up, they see a feed with posts about topics they actually care about. Not generic trending — their interests, including custom terms. They find at least one post worth engaging with.

**Project Success:**
≥90% of new users complete the interest picker. Users who complete it have higher 7-day return rate than those who don't.

---

## Shortest Path (Q8)

1. **Interest picker** — Select from preset categories or type custom interests. Minimum 3 required. Custom terms search hashtags or semantically match posts across the fediverse.
2. **Populated feed (first view)** — Feed shows posts matching their interests. Not empty, not generic. Content they care about. ✓

---

## Trigger Map Connections

**Persona:** Curious Explorer (Highest priority)

**Driving Forces Addressed:**
- ✅ **Want:** Quick proof of value — feed populated within 60 seconds
- ✅ **Want:** Discover content without building a network from scratch
- ❌ **Fear:** Empty feed anxiety — 3-interest minimum prevents empty feeds
- ❌ **Fear:** False promise fatigue — custom interests make it feel personal, not generic

**Project Goal:** Return rate (≥30% within 7 days), Feed utility

---

## Scenario Steps

| Step | Folder | Purpose | Exit Action |
|------|--------|---------|-------------|
| 03.1 | `03.1-interest-picker/` | Select interests (preset or custom), minimum 3 | Confirms selections |
| 03.2 | `03.2-populated-feed-quick-look/` | Feed shows posts matching interests — proof of value ✓ | Scenario success |