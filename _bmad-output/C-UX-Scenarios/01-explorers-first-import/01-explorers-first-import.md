# 01: Explorer's First Import

**Project:** Bytescape
**Created:** 2026-06-14
**Method:** Whiteport Design Studio (WDS)

---

## Transaction (Q1)

**What this scenario covers:**
A new user imports their social media archive and sees their history become a living social graph — posts in the feed, connections mapped, suggested follows ready — proving they don't have to start from zero.

---

## Project Goal (Q2)

**Goal:** Near-100% import completion — if the process is quick and painless, nearly everyone who starts should finish
**Objective:** Import success (primary), Return rate (secondary)

---

## User & Situation (Q3)

**Persona:** Curious Explorer (Highest priority)

**Situation:** They just heard about Bytescape — "you can import your Facebook archive" caught their attention. They're on their phone, cautiously optimistic but ready to bounce. They've tried the fediverse before and left because it felt empty and impersonal. What they're looking for isn't just "my data somewhere else" — it's a space that feels like *theirs*, shaped by their interests and connections, not preconceived by the platform.

---

## Driving Forces (Q4)

**Hope:** That their history, connections, and personality can all come with them — and that this space can become whatever they want it to be, not just another cookie-cutter feed.

**Worry:** That the import process will be clunky or confusing, and that after the novelty wears off they'll be left staring at another empty, impersonal platform where nothing feels like theirs.

---

## Device & Starting Point (Q5 + Q6)

**Device:** Mobile (critical path: import, onboarding, feed). Desktop fully supported for profile/layout customization.

**Entry:** Types bytescape.social into phone browser after seeing it mentioned — either a friend's link, an activist call-to-action on Reddit ("take back your data"), or a search for "leave Facebook alternative."

---

## Best Outcome (Q7)

**User Success:**
They import their archive in under 3 minutes, see their posts appear in a populated feed with suggested follows already lined up, and feel like this space is *theirs* — not empty, not cookie-cutter, but shaped by their history and ready to customize.

**Project Success:**
Near-100% import completion, ≥60% link an account in the first session, and the user returns within 7 days because their feed already has content they care about.

---

## Shortest Path (Q8)

1. **Landing page** — "Your history travels with you." Two options: Sign Up or Sign In. Clean, not overwhelming.
2. **Sign up** — Create account with email or OAuth. Fast, minimal. Proceed to Welcome.
3. **Welcome / First-session** — Three commitment levels: Import your archive, Link an account, or Pick interests. No wrong answer.
4. **Import upload (onboarding)** — Select platform, upload ZIP. "This usually takes 2-3 minutes."
5. **Import processing (onboarding)** — Real-time progress: "Found 847 posts... Mapping 200 connections... 47 friends on the fediverse!"
6. **Import results (onboarding)** — The conversion moment. "847 posts, 200 connections. Follow 47 people?"
7. **Interest picker** — Select topics to further populate the feed. Optional but recommended. Skip available.
8. **Populated feed (first view)** — Imported posts + live posts from new follows + interest-based content. This space is theirs. ✓

---

## Trigger Map Connections

**Persona:** Curious Explorer (Highest priority)

**Driving Forces Addressed:**
- ✅ **Want:** "I don't have to start over" — history, connections, and personality all travel with them
- ✅ **Want:** Quick proof of value — populated feed within minutes
- ❌ **Fear:** Empty feed anxiety — feed is populated by import + interests + suggested follows
- ❌ **Fear:** Clunky/confusing process — streamlined 3-minute import with real-time progress
- ❌ **Fear:** False promise fatigue — this platform delivers (their posts are HERE)

**Project Goal:** Import success (near-100% completion), Return rate (≥30% within 7 days)

---

## Onboarding Paths

This scenario follows the **high-commitment path** (Import). Two other paths exist for different personas:

- **Medium commitment:** Link Account → Interest picker → Populated feed (Tired/Pioneer)
- **Low commitment:** Interest picker → Populated feed (Curious — skip import)

All three paths converge on a populated feed. No one gets an empty experience.

---

## Scenario Steps

| Step | Folder | Purpose | Exit Action |
|------|--------|---------|-------------|
| 01.1 | `01.1-landing-page/` | See value proposition, choose sign up | Clicks "Sign Up" |
| 01.2 | `01.2-sign-up/` | Create account quickly | Completes registration |
| 01.3 | `01.3-welcome-first-session/` | Choose commitment level (Import / Link / Interests) | Selects "Import your archive" |
| 01.4 | `01.4-import-upload-onboarding/` | Select platform, upload ZIP | Starts import |
| 01.5 | `01.5-import-processing-onboarding/` | Watch progress with excitement-building updates | Import completes |
| 01.6 | `01.6-import-results-onboarding/` | The conversion moment — review results, follow suggested people | Clicks "Follow all" or reviews individually |
| 01.7 | `01.7-interest-picker/` | Select topics to further populate feed | Selects interests or skips |
| 01.8 | `01.8-populated-feed-first-view/` | First view of populated feed — this space is theirs ✓ | Scenario success |

---

_Note: When a new user imports an archive and their connections match existing Bytescape users (via platform username linking), existing users should be notified that a friend from their archive has joined. This creates a network effect reinforcing confidence in the social graph. See architecture decisions for details._