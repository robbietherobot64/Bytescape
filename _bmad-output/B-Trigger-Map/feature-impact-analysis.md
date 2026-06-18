# Feature Impact Analysis: Bytescape

## Scoring

**Primary Persona (⭐ Curious Explorer):** High = 5 pts | Medium = 3 pts | Low = 1 pt
**Digital Exile:** High = 3 pts | Medium = 1 pt | Low = 0 pts
**Fediverse Tired:** High = 3 pts | Medium = 1 pt | Low = 0 pts
**Fediverse Pioneer:** High = 3 pts | Medium = 1 pt | Low = 0 pts

**Max Possible Score:** 12 (4 personas)
**Must Have Threshold:** 8+ or Primary High (5)

---

## Prioritized Features

| Rank | Feature | Explorer ⭐ | Exile | Tired | Pioneer | Score | Decision |
|------|---------|------------|-------|-------|---------|-------|----------|
| 1 | GDPR/social archive import with social graph reconstruction | H (5) | H (3) | L (0) | M (1) | 9 | Must Have |
| 2 | Deterministic contact matching (platform username linking) | H (5) | H (3) | M (1) | L (0) | 9 | Must Have |
| 3 | First-session guided discovery (import walkthrough) | H (5) | M (1) | L (0) | L (0) | 6 | Must Have |
| 4 | Unified feed (all sources in one timeline) | M (3) | M (1) | H (3) | M (1) | 8 | Must Have |
| 5 | Account linking (Bluesky, Mastodon, Lemmy) | L (1) | M (1) | H (3) | H (3) | 8 | Must Have |
| 6 | Imported post interaction (like, comment, reshare) | H (5) | H (3) | L (0) | M (1) | 9 | Must Have |
| 7 | Source indicators on posts (from Bluesky, from Instagram, etc.) | M (3) | M (1) | M (1) | L (0) | 5 | Consider |
| 8 | Cross-platform posting (compose → Bluesky + Mastodon) | L (1) | L (0) | H (3) | H (3) | 7 | Consider |
| 9 | Profile with widget grid and themes | L (1) | M (1) | L (0) | H (3) | 5 | Consider |
| 10 | Privacy circles (close friends, coworkers, etc.) | L (1) | M (1) | M (1) | H (3) | 6 | Consider |
| 11 | Interest-based subscription bootstrapping | H (5) | M (1) | M (1) | L (0) | 7 | Consider |
| 12 | Discovery feed (trending/popular across platforms) | H (5) | L (0) | M (1) | M (1) | 7 | Consider |
| 13 | Post composer (text, media, visibility, mood) | M (3) | M (1) | M (1) | M (1) | 6 | Consider |
| 14 | Reaction system (emoji, like, boost) | M (3) | M (1) | H (3) | M (1) | 8 | Must Have |
| 15 | Events (discover, create, RSVP) | L (1) | L (0) | L (0) | H (3) | 4 | Defer |
| 16 | Forums (communities, topics, threaded replies) | L (1) | L (0) | M (1) | H (3) | 5 | Consider |
| 17 | Exchange marketplace (listings, messaging) | L (1) | L (0) | L (0) | H (3) | 4 | Defer |
| 18 | Chat/DMs (E2EE, Bluesky bridge) | M (3) | M (1) | M (1) | M (1) | 6 | Consider |
| 19 | Media vault (upload, gallery, lightbox) | L (1) | H (3) | L (0) | M (1) | 5 | Consider |
| 20 | Federated search (people, posts, hashtags) | M (3) | M (1) | H (3) | M (1) | 8 | Must Have |
| 21 | RSS feed subscriptions with auto-polling | L (1) | H (3) | M (1) | M (1) | 6 | Consider |
| 22 | Locked accounts with follow approval | L (1) | H (3) | M (1) | M (1) | 6 | Consider |
| 23 | OAuth registration (Bluesky, Mastodon, Google) | H (5) | M (1) | M (1) | L (0) | 7 | Consider |
| 24 | Email verification on registration | L (1) | L (0) | L (0) | L (0) | 1 | Defer |
| 25 | Account deletion with cascade | M (3) | H (3) | L (0) | L (0) | 6 | Consider |

---

## Decisions

**Must Have MVP (Primary High OR Score 8+):**

- GDPR/social archive import with social graph reconstruction (9)
- Deterministic contact matching via platform linking (9)
- Imported post interaction — like, comment, reshare archive posts (9)
- Unified feed from all sources (8)
- Account linking — Bluesky, Mastodon, Lemmy (8)
- Reaction system — emoji, like, boost across platforms (8)
- Federated search (8)
- First-session guided discovery (6 — Primary High overrides threshold)

**Consider for MVP:**

- Source indicators on posts (5)
- Cross-platform posting (7)
- Profile widget grid and themes (5)
- Privacy circles (6)
- Interest-based subscription bootstrapping (7)
- Discovery feed (7)
- Post composer (6)
- Forums (5)
- Chat/DMs (6)
- Media vault (5)
- RSS feed subscriptions (6)
- Locked accounts (6)
- OAuth registration (7)
- Account deletion (6)

**Defer (Nice-to-Have or Low Strategic Value):**

- Events (4)
- Exchange marketplace (4)
- Email verification on registration (1)

---

## Strategic Implications

1. **Import is the top priority.** The three highest-scoring features (import with graph reconstruction, contact matching, imported post interaction) all serve the conversion moment. These must work flawlessly before anything else.

2. **First-session experience is critical.** The guided discovery feature scored below threshold by raw points but is Primary High for the #1 persona (Curious Explorer). This justifies MVP inclusion despite the 6-point score.

3. **Events and Exchange can wait.** They serve the Pioneer persona almost exclusively and score 4. These are differentiation features, not conversion features.

4. **The current sprint backlog is inverted.** Sprints 1-44 focused on profiles, events, forums, exchange, chat, and widget grids — all "Consider" or "Defer" features. The Must Have features (import meaning, contact matching, first-session conversion) are largely unstarted or underspecified.

_Generated with Whiteport Design Studio framework_
_Strategic input for Phase 3: UX Scenarios and Phase 4: UX Design_