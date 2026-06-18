# Trigger Map — Bytescape

## Vision Statement

**Bytescape is a federated social network where your digital history travels with you.** The single biggest barrier to leaving walled gardens is losing years of posts, photos, and connections. Bytescape eliminates that barrier — import your archive, reconstruct your social graph, and pick up where you left off. No algorithm, no starting over, no hostage-taking.

## Strategic Objectives

| # | Objective | SMART Target |
|---|-----------|-------------|
| 1 | **Import success** — Users can seamlessly import archives from multiple platforms with full post reconstruction and social graph mapping | ≥70% import completion rate; support Facebook, Instagram, Mastodon, Bluesky, Reddit, YouTube; follows/friends reconstructed where API supports it, RSS feeds generated where it doesn't |
| 2 | **Account linking rate** — New users connect at least one external account immediately | ≥60% link an account within first session |
| 3 | **Return rate** — Users come back after first visit | ≥30% return within 7 days |
| 4 | **Feed utility** — The unified feed delivers relevant content fast | ≤2 seconds load time (p95) |
| 5 | **Profile personalization** — Users make the space theirs | ≥40% customize profile within 14 days |
| 6 | **Cross-platform engagement** — Users interact across fediverse boundaries | ≥20% of posts cross-posted to external platforms |
| 7 | **Federation health** — Bytescape users can two-way interact with 3+ ActivityPub implementations | Verified with Mastodon, Lemmy, Pixelfed by public beta |

## Target Groups (Prioritized)

### 1. The Curious Explorer (Priority: Highest)

*Heard the fediverse might be an option, but hasn't decided to leave yet*

- **Context:** Followed a link from a "leaving social media" article, or heard about Bytescape from a friend. Creating an account to see what this is about, but not committed.
- **Goal:** Quick proof of value — "Can I see my stuff here? Are there real people and conversations?"
- **Frustration:** Every fediverse platform gives them an empty feed and says "follow these 10 people." The onboarding doesn't demonstrate *why* they'd stay.
- **Fear:** That this is yet another ghost town requiring effort they don't want to invest — or worse, another platform that makes promises it can't keep.

**Positive Drivers:**
- See proof that a better alternative exists — quickly, without commitment
- Discover interesting content and people without building a network from scratch
- Try the fediverse without burning bridges

**Negative Drivers:**
- Empty feed anxiety — "I signed up and there's nothing here"
- Effort overwhelm — "I have to follow 10 people and configure my feed? That's work"
- Social ghost town — "Nobody's here, why should I stay?"
- False promise fatigue — "Another 'Facebook alternative' that doesn't deliver"

### 2. The Digital Exile (Priority: High)

*Leaving is non-negotiable, but starting over feels impossible*

- **Context:** Just downloaded their GDPR archive, or about to. Emotionally ready to leave but practically stuck.
- **Goal:** Land somewhere with their history intact, not starting from zero.
- **Frustration:** Every fediverse platform asks them to abandon their past. The data is *right there* in a ZIP file but no tool makes it useful.
- **Fear:** That they'll lose their identity, their memories, their proof of having been somewhere.

**Positive Drivers:**
- Reclaim years of posts, photos, and connections from walled gardens
- Have their digital history travel with them — not start from zero
- Rebuild their social graph quickly by mapping follows/friends from imports
- Own their data rather than renting it from a platform

**Negative Drivers:**
- Loss of identity — "I've been on Facebook for 15 years, that's *me*"
- Wasted effort — "If I leave, all those posts I wrote disappear"
- Social isolation — "Everyone I know is still on Facebook, I'd be alone on Mastodon"
- Decision regret — "What if I leave and the alternative isn't worth it?"

### 3. The Fediverse Tired (Priority: Medium-High)

*Tired of juggling accounts across three apps to talk to three communities*

- **Context:** Opens Mastodon, sees 3 tabs in their browser, checks Bluesky separately, misses community threads on Lemmy. The fragmentation is exhausting.
- **Goal:** One timeline, one identity, all their communities — without losing access to any platform.
- **Frustration:** Switching between apps/platforms to see different conversations. Having separate follow lists on each service.
- **Fear:** That consolidation means compromise — losing features or reach by choosing one platform over another.

**Positive Drivers:**
- One timeline, one identity, all their communities — no app-switching
- Unified social graph across platforms — sees every follow in one sidebar
- Interact natively across platforms from one place

**Negative Drivers:**
- Fragmentation exhaustion — "I check three apps every morning and still miss things"
- Identity splintering — "Which account do I use? Which followers see which posts?"
- Missing out — "I saw that thread on Lemmy but I was on Mastodon and couldn't reply"
- Platform lock-in anxiety — "What if my Mastodon instance shuts down? I lose everything"

### 4. The Fediverse Pioneer (Priority: Medium)

*Looking for what the fediverse can become, not just what it is today*

- **Context:** Saw a link about "import your Facebook archive into the fediverse" or "a social network with built-in marketplace and forums." Technically curious and drawn to innovation.
- **Goal:** Experience what's next — features that prove the fediverse can do more than replicate centralized platforms.
- **Frustration:** Mastodon is just Twitter-but-federated. Lemmy is just Reddit-but-federated. Nothing pushes boundaries.
- **Fear:** That the fediverse stays stuck in "replicate, but decentralized" and never innovates beyond microblogging.

**Positive Drivers:**
- Experience features that prove the fediverse can do more than microblogging
- Be first to try import, marketplace, privacy circles — cutting-edge fediverse tech
- Tell others about something genuinely new

**Negative Drivers:**
- Stagnation frustration — "The fediverse is just Twitter-but-decentralized. Nothing moves forward."
- Innovation envy — "Centralized platforms get new features; fediverse gets bug fixes"
- Community apathy — "Nobody's building what's next, just replicating what exists"
- Wasted potential — "Federation could enable so much more than microblogging"

## Driving Forces (Prioritized)

| # | Driver | Type | Serves |
|---|--------|------|--------|
| 1 | **"I don't have to start over"** — Loss of history is the #1 barrier to leaving | Negative | Explorer, Exile |
| 2 | **Empty feed anxiety** — New platform = ghost town, not worth the effort | Negative | Explorer |
| 3 | **Reclaim identity and data** — My posts, my photos, my connections, on my terms | Positive | Exile |
| 4 | **Fragmentation exhaustion** — 3 apps to see 3 communities is unsustainable | Negative | Tired |
| 5 | **False promise fatigue** — "Another alternative that doesn't deliver" | Negative | Explorer |
| 6 | **Quick proof of value** — Show me it works in 30 seconds or I'm gone | Positive | Explorer |
| 7 | **One timeline, one identity** — Stop switching, start seeing everything | Positive | Tired |
| 8 | **Innovation stagnation** — Fediverse is stuck replicating, not innovating | Negative | Pioneer |

## Design Focus Statement

**Design Bytescape around the moment of conversion:** when a Curious Explorer or Digital Exile first experiences their imported history becoming a living social graph — not a museum of old posts, but a functional framework that connects them to real people posting *today*. Import succeeds when the user sees their archive become scaffolding for a new platform: subscriptions mapped, live feeds populated, interactions enabled. Every other feature must prove its value within that first session, or the user bounces.

The largest design challenge is making import **meaningful, not just a neat trick**. It's trivial to format GDPR posts into a unified timeline. It's another thing entirely to:
- Reconstruct social graph data into real, live subscriptions
- Allow users to interact with archive posts (like, comment, reshare)
- Make imports a functional framework for going forward confidently — not nostalgia, but foundation

## Import Meaning Decisions

Four strategic product decisions that define what "meaningful import" means:

### Decision 1: Imported posts are fully interactive
Previous engagement (likes, comments) from the original platform is preserved and displayed. New engagement on Bytescape stacks on top. An Instagram post with 10K likes shows "10K likes on Instagram · 5 likes on Bytescape." Imported posts can be liked, commented on, and reshared by any user viewing the profile — they are living content, not a museum.

### Decision 2: Deterministic matching via platform linking (not fuzzy search)
When a user imports from Instagram as @xxlovingislivingxx, that username is linked to their Bytescape account. When someone else imports and that person was in their connections, they see "this person is on Bytescape" and can instantly restore the follow connection. No fuzzy name matching — only exact platform username matches. This creates a network effect: the more people import from a platform, the better the matching gets.

### Decision 3: Subtle source indicator (consistent with existing badges)
Imported posts show "from Instagram" or "from Facebook" just like live posts show "from Bluesky" — consistent, transparent, no shame. Import is just another source.

### Decision 4: Guided discovery on first import
Interactive walkthrough for first-time imports: "Import complete! Here's what we found. Review suggested follows. See your posts in context." With skip and "don't show again" options. This is the conversion moment — the Curious Explorer needs to see immediate, tangible value.