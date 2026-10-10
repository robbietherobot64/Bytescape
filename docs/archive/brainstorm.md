# Bytescape — Project Brief & Decision Record

**Purpose of this document:** A standalone briefing for an agent or collaborator with no prior context on this project. It captures what Bytescape is, every decision made so far, every open question, and the reasoning behind the sequencing. Everything below was settled in prior working sessions and should be treated as current unless explicitly marked open.

---

## 1. What Bytescape Is

A social platform built on **AT Protocol** (the protocol underlying Bluesky). It differentiates on three axes:

1. **Migration** — importing social history from other platforms (Instagram, Facebook, Mastodon, etc.) via GDPR archive parsing, including reconstruction of the social graph through two-way matching.
2. **Identity portability** — users sign up with an existing AT Protocol account and use their existing PDS. No new account required.
3. **User-controlled feeds** — no black-box algorithm. Users compose their own feed from subscribed sources, with transparent provenance.

It is **explicitly not designed to be addictive.** The goal is a useful, durable place for people to land after leaving Facebook/Instagram/X — not a competitor on engagement metrics.

**Structure:** Three top-level sections — **Profile**, **Feed**, **Community** — mapping to *be / consume / participate*.

---

## 2. Why This Exists (Context for Prioritization)

Bluesky's daily active users declined ~40% YoY by late 2025, with weak retention relative to X and Threads. Mastodon lost ~70% of active users post-peak. Farcaster and Lens never achieved viral growth. The consistent failure pattern: **decentralization alone doesn't retain users.**

Known causes:
- Cold-start / "empty room" problem — no network to migrate into.
- Culture shock — norms and content mix differ from origin platforms.
- No revenue model → user uncertainty about longevity.
- Fragmented feed UX (Bluesky's tab model) that fragments attention and requires manual curation.

Bytescape's answer:
- **Migration importer** attacks cold-start directly. (Strongest differentiator.)
- **User-composed blended feed** attacks feed fragmentation.
- **Profile customization** attacks the "why stay" problem via expressive ownership.
- **Revenue model** must not require mass scale — see §9.

---

## 3. Core Architecture Decisions

| Decision | Detail |
|---|---|
| Built on AT Protocol | Full use of protocol, including custom lexicons where needed |
| Signup via existing AT Protocol account | Users bring their own PDS; no new identity required |
| Three sections | Profile / Feed / Community |
| Community is a hub, not a stream | Four top-level types: **Classifieds, Events, Groups, Local** (Local may be a lens rather than a type — see §10) |
| Tags are the connective tissue | Every record type supports tags. An "interest" = bundle of tag-based subscriptions across all content types |
| Dual surfaces | Every Community record is browsable in Community and consumable in Feed. Same record, not duplicated |
| On AT Protocol, moderation = labeling | Records cannot be deleted from others' repos; moderation works via labels + presentation-layer filtering (see §7) |

---

## 4. Feed Design

**Core principle: blend by default, filter on demand.**

| Decision | Detail |
|---|---|
| One blended **Home** feed by default | Chronological, all formats, all subscribed sources |
| No persistent tab bar by default | Bluesky's tabs fragment attention and accumulate into chaos |
| **Stars, not sliders** | Starred sources skip the queue. Binary, legible. Sliders deferred as power-user feature |
| Source chips show **subscribed sources only** | Not all global feeds a post appears in — not computable and not useful. Multiple chips with "+N" when applicable |
| Chip order by specificity | Niche feed → hashtag → "Following" |
| Tapping a chip opens an **ephemeral tab** | Shows all content types matching that tag, not just the type tapped |
| Two lens types | **Ephemeral** (single source, quick look, no persistence) and **Saved** (multi-source, persistent, shareable) |
| Pin affordance bridges them | Tap pin inside ephemeral view → becomes saved lens. No separate "create lens" flow |
| Two entry points to single-feed views | (a) Source chip on any post; (b) followed-feeds list reachable in one tap from Home |
| Feed discovery is **associative** | Follow a feed → system suggests related feeds via co-following and overlapping content |
| Per-source caps in initial feed | Prevent one prolific source dominating before user curates |
| Deduplication | A post matching multiple sources appears once with combined chips |

**Three tiers of tabs** (keeps the tab bar short):
1. **Home** — always first, always present.
2. **Saved lenses** — persistent, deliberate, shareable.
3. **Ephemeral tabs** — transient, visually lighter, auto-closing.

**Why stars over sliders:** Sliders ask users to reason about continuous weighting — abstract, unpredictable, distrusted. Stars are binary with an obvious consequence ("these sources skip the queue").

**Known tension (unresolved):** Starring a high-frequency source can flood Home (the "bulk reposter" problem on Bluesky). A soft cap or ratio is likely needed — see §10.

**Terminology:** Must be locked to **two words maximum**. Suggested: "feed" for single sources, "lens" for saved compositions, "tab" as UI affordance only. Not yet finalized — see §10.

---

## 5. Onboarding & Interests

| Decision | Detail |
|---|---|
| **Purpose questionnaire, not migration questionnaire** | Ask "What are you here for?" not "Where are you coming from?" |
| Three questions max | (1) What brings you here? (2) What did you use most on prior platform? (3) How should the feed feel? |
| Interest selector: **two tiers** | 8–12 top-level categories, 6–10 sub-interests each. No third level |
| Interests are **bundles**, not single sources | Each interest = tags + feeds + suggested accounts + Community categories + optional location modifier |
| Show **example content per interest** | Highest-leverage optimization. Lets users calibrate before committing |
| Skippable and re-editable | Not a one-time commitment |
| **Suggest users, don't auto-follow** | Auto-subscribing to feeds/tags is fine; auto-following people is invasive |
| No priority asked during onboarding | Stars come after user has seen the feed |
| Adaptive refinement later | After ~1–2 weeks, surface gentle nudges based on actual engagement |

**Full onboarding flow:**
1. Archive uploads; existing subscriptions load in background.
2. User picks interests from selector.
3. Interest bundles auto-subscribe to feeds, hashtags, Community categories.
4. Combined chronological feed populates (all formats).
5. User taps a source chip → ephemeral tab.
6. User pins the tab → saved lens; can combine with other sources.

**Why purpose questionnaire over migration questionnaire:** Asking "where are you coming from" frames the platform by what it isn't. Purpose framing captures the same signal without pigeonholing. Also: 81% of surveyed users want "what are you here for?" asked upfront.

---

## 6. Migration & Importer

| Decision | Detail |
|---|---|
| Migration is **the cold-start wedge** | Most differentiated feature; strongest retention hook |
| Focus on **one source first** | Instagram makes most sense if going image/video route. Others later |
| Two-way archive matching | Both users upload → mutual notification → suggested friends |
| Framed as a **ritual**, not a feature | "I found you here!" is the emotional anchor |
| Migration importer is your wedge against BlueSky's cold-start failure | Reconnects people with people they already know, not strangers from starter packs |

**Known BlueSky lesson:** Starter packs accounted for up to 43% of follows at peak, giving recipients 85% more followers. Two-way archive matching is a strictly stronger version — you're reconnecting with actual known people, not curated strangers.

**Unresolved (see §10):** source order after Instagram; media pipeline details; two-way matching privacy (opt-out); orphan matches; GDPR compliance scoping for imported data.

---

## 7. Community

**Structure:** Hub with four top-level types — **Classifieds, Events, Groups, Local** (Local may be a lens, see §10).

Everything else is a **category within** one of those. Band finder is a category within Classifieds. Open jam session is a category within Events. Portland indie musicians is a Group.

This prevents the "junk drawer" failure mode of Facebook's accumulated tabs.

### Classifieds

| Decision | Detail |
|---|---|
| **"Classifieds," not "Marketplace"** | Avoids implying transactions; "post and respond" register |
| Categories are **structurally distinct** | Different forms, expirations, visibility defaults, moderation queues |
| Category examples | For-sale, wanted, services, band/crew finder, housing, gigs |
| **Dating stays out of Bytescape** | Separate app on same protocol (see §8) |
| Meetup/activity-partner posts are fine | Low-stakes, interest-based, collaborative |
| **Comments are category-dependent** | Band finder / gigs: on. For-sale / housing: off. Services: reviews instead |
| "Is this available?" → **status button** | Eliminates majority of classified comment noise without removing the affordance |
| Comments on expired listings → **read-only** | Prevents zombie threads |
| Sellers can hide replies from their view, **not delete** | AT Protocol constraint — records live in the commenter's repo |

### Band Finder (first Classifieds category)

| Decision | Detail |
|---|---|
| Category within Classifieds | Not a standalone feature or app |
| Custom lexicon subtype | `app.bytescape.classified.bandfinder` (or similar) — subtype of a general classified record |
| Doubles as feed source | "Musicians near me" = filtered view of band-finder classifieds |
| Fields | Instruments, genres, skill level, collaboration intent, location, availability, audio/video samples |
| Callouts as a record type | `app.bytescape.musician.callout` — with expiration |
| Trust via verifiable activity history | Post history, feed subscriptions, engagement patterns visible on profile |
| **Cold-start seeding** | Start with ONE city + ONE genre community. Portland / Austin / Nashville suggested, not chosen |
| Existing competition | BandMix, Vampr, JamFan, OpenMic, Jam Nation — all fail on trust or density. None leverage existing identity |

### Events

| Decision | Detail |
|---|---|
| Read existing events now | `community.lexicon.calendar.event` is a shared lexicon already in use |
| RSVPs | `community.lexicon.calendar.rsvp` |
| Consumption paths | (a) Firehose/Jetstream filter by `$type`; (b) existing AppViews (Aktivi, Smoke Signal, eventsl.ink); (c) `community.lexicon.calendar.getEvent` for single-event fetch |
| Known gaps | No media block yet (under discussion); recurring events not natively supported |

### Groups

| Decision | Detail |
|---|---|
| **Groups are last** | Hardest moderation problem *and* blocked on Spaces maturity |
| Blocked on AT Protocol Spaces | Alpha as of Aug 2026; breaking changes expected; not production-ready |
| Alternative | Build off-protocol private groups → breaks portability. Both options are bad |

---

## 8. Dating / Friend-Finding (Separate App)

**Decision: this is a separate app on the same protocol, NOT a Bytescape feature.**

Rationale:
- **Audience mismatch** — Bytescape users want control over what they have; dating users want discovery.
- **Emotional register differs** — utility/expressive vs. high-stakes emotional.
- **Business model conflict** — Bytescape can sustain on subscriptions/premium features; dating needs different economics (event-based, experience-based, or subscription that doesn't punish matching).
- **Moderation burden differs** — harassment, verification, safety infrastructure are a different engineering problem.

**AT Protocol's structural advantage:** verifiable activity history. A dating profile built from actual post history, feed subscriptions, and engagement patterns can't be performed the way a filled-out form can.

**Known failure patterns in the space:**
- Match Group Q2 2025: 5% drop in paying users; response was to monetize remaining base harder. Business model structurally at war with user success.
- 69% of dating app installs deleted within a month; 78% of users report burnout (80% for women).
- Ramle (2026, Ukraine): friend-finder without dating mechanics, shut down for lack of profitability and retention.
- Les Amis: $70/month, targets women/LGBTQ+, reached $1M ARR by selling **experiences**, not matches. This is the model to study.

**Recommended shape:** Interest-based social discovery app that *permits* dating rather than centering it. Match on verifiable signals, monetize experiences, let users set their own intent (romance / friendship / activity partners).

---

## 9. Moderation, Legal & Liability

### Moderation Principles

| Decision | Detail |
|---|---|
| **Moderation layer before commerce** | Prerequisite, not parallel workstream |
| Validate on **tagged Community posts first** | Simplest surface — then classifieds, then events, then groups |
| **Groups are hardest** | Norms-based, contested, unbounded, requires delegation, needs private data |
| **Classifieds are enumerable & bounded** | Denylist-shaped, structured records, self-expiring |
| On AT Protocol, moderation = **labeling** | Records can't be deleted from others' repos; moderation works via labels + your client's presentation layer |
| **Labeler strategy is open** | Own client only vs. publish labels for the network — see §10 |
| Section 230 is the core shield | Including (c)(2) Good Samaritan protection for proactive moderation |
| Position as **mere facilitator** | No taking title, setting prices, handling fulfillment, or guaranteeing transactions |
| **"Neutral party" is the wrong framing** | Neutrality is not the legal test. Correct framing: facilitate, don't sell; moderate proactively; have notice-based processes for DMCA/CSAM |

### Why Groups Are Harder Than Classifieds

| Dimension | Classifieds | Groups |
|---|---|---|
| Rule type | Enumerable (illegal goods, scams) | Norms-based (harassment, off-topic) |
| Unit of moderation | A record | A relationship over time |
| Lifespan | Bounded (expires) | Persistent |
| Who moderates | Platform, centrally | Delegated to group mods |
| Report signal | High (one scam, one report) | Low (contradictory reports) |
| Visibility | Public by design | Often private (unsolved on AT Proto) |
| Failure mode | Fraud | Radicalization, harassment, real-world harm |
| Tooling surface | Small | Large |
| Steady state? | Yes | Never |

### Legal Considerations

**Core shield: Section 230**
- Protects you from publisher liability for user content.
- (c)(2) explicitly protects **good-faith moderation** — proactive filtering is protected, not penalized.
- Doesn't cover your own statements or promises. If ToS says you verify sellers, and you don't, that's your liability.

**Marketplace facilitator tax laws**
- If you process payments, you may become a marketplace facilitator.
- **45 states + DC require large marketplaces to collect/remit sales tax** on behalf of third-party sellers.
- Thresholds vary (~$100k in sales or 200 transactions).
- Implications: build tax logic into payment flow from start, or don't process payments at all.

**Required legal documents:**
- Terms of Service (facilitator role, conduct rules, limitation of liability)
- Vendor/Seller Agreements
- Privacy Policy (GDPR, CCPA)
- Payment Processing Terms (if applicable)

**Expanding liability risks:**
- Product liability (if deemed "seller" or "distributor")
- IP/trademark (mere facilitator generally protected)
- Illegal goods (Section 230 generally shields, but must have clear policy + takedown system)

**Practical rules:**
- Structure as mere facilitator — avoid title, pricing, fulfillment.
- Invest in internet-law counsel early.
- Build Trust & Safety from day one — reputational damage kills even legally-protected platforms.

### AT Protocol Spaces

**Current status:** Alpha as of August 2026. Team explicitly warns "there will be breaking changes, and you absolutely should not run production code against it."

**Implication:** Classifieds, Events, and public Community features do NOT need Spaces. Groups DO. This reinforces Groups-last sequencing.

---

## 10. Sequencing (Corrected)

**Earlier proposal ("build groups first to train moderation") was rejected.** Rationale: groups are the *hardest* moderation surface, not the easiest. Classifieds are structured, enumerable, and self-expiring. Tagged Community posts are the correct proving ground.

**Corrected sequence:**

1. **Migration loop** — importer + two-way matching. *(Working prototype built.)*
2. **Home feed** — chronological, all formats, Following + matched friends. *(Generic Bluesky-style feed built; needs refocus toward "where migrated life and matched friends converge.")*
3. **Auto-generated profile** from import. *(Semi-working drag-and-drop prototype built.)*
4. **Moderation layer** — reports, labelers, queues, appeals, taxonomy. Validated on tagged Community posts.
5. **Classifieds infrastructure** — structured records, category subtypes, lifecycle, location, status.
6. **Band finder** as first Classifieds category.
7. **Events.**
8. **Groups** — last, when Spaces is stable.

---

## 11. Open Questions

### Blocking — Resolve Before Dependent Phase

**Before Classifieds:**
- **Payments:** process them or not? Yes → marketplace facilitator tax, seller-role liability, payment infra. No → simpler, caps revenue model.
- **Comment persistence:** custom lexicon (archived, non-portable) vs. standard post records (portable, orphaned on expiry)?
- **Category taxonomy:** band finder is one. What are the others at launch?
- **Per-category moderation taxonomies** (prohibited items, services, scam patterns).
- **Status and expiration defaults** per category.

**Before Events:**
- Use `community.lexicon.calendar.event` (interoperable, evolving) or define your own?
- Indexer strategy: run your own, or rely on existing AppViews?
- Recurring events not natively supported — solve or accept limitation?

**Before Groups:**
- Spaces maturity assessment — wait, or build off-protocol with portability tradeoff?
- Delegation model — authority for group mods vs. platform escalation.

**Before any user content goes live:**
- Legal counsel engaged (ToS, privacy policy, DMCA agent, CSAM reporting).
- Moderation layer design finalized.

**Before media import:**
- Media pipeline (transcoding, PDS blob limits, CDN costs, NSFW filtering, copyright).
- GDPR compliance scoping for imported data.

### Undecided Forks — Change the Shape of the Product

- **Direct messaging:** protocol DMs, off-protocol, or external contact? Affects classifieds UX and moderation surface.
- **Labeler strategy:** own client only vs. publish labels for network. Changes what "we moderate" means and what obligations you take on.
- **Revenue model:** subscriptions, premium customization, expanded import, creator revenue share, protocol grants — none chosen. Constrains growth and feature priorities.
- **Mobile vs. web first:** affects widget interaction, feed performance, everything.

### Detail Questions — Directionally Settled, Execution Undefined

**Feed:**
- How stars interact with ephemeral tabs — does starring inside an ephemeral view visibly change Home?
- Volume control on starred sources — soft cap or ratio needed; numbers unchosen.
- Empty ephemeral tab fallback behavior.
- **Terminology lock-in** — "feed" / "lens" / "tab" — pick two words max.
- Whether format filtering is ever built.

**Interest Selector:**
- Actual taxonomy list (the shape is defined; the content isn't).
- **Interest-to-source mapping:** curated seed set vs. derived from co-following data. Behavioral data won't exist at launch.
- Where related-interest suggestions come from at launch.
- Whether location is captured at onboarding or inferred later.

**Migration:**
- Source order after Instagram.
- **Two-way matching privacy:** opt-out for people in someone's archive who don't want to be discoverable.
- **Orphan matches:** what to show when matched with someone who hasn't joined yet.

**Profiles:**
- Custom lexicon schema for layout and widgets.
- **Widget sandboxing:** security model for user-authored or third-party widgets.
- Minimum viable widget set at launch.
- **Layout portability:** does a Bytescape profile layout render in other AT Protocol clients? If not, how does that square with the portability promise?

**Community:**
- Whether "Local" is a top-level type or a lens across the other three.
- Review/rating system for services — mentioned, never designed.
- Whether Groups get their own internal lexicon or reuse existing ones.

### Unexplored — Not Yet Discussed

- **Notifications:** frequency, grouping, batching, opt-out. (Batching for classifieds interest noted but not designed.)
- **Search:** across content types, tags, users.
- **NSFW content policy:** raised in passing, never resolved.
- **Accessibility:** drag-and-drop builders and chip-based feeds both have significant a11y implications.
- **Internationalization:** affects taxonomy, location, moderation.
- **Account deletion and data export:** some trivial on protocol, some hard. Not scoped.
- **Human vs. bot verification:** matters for classifieds trust and moderation signal.
- **Success metrics:** what does retention look like for a platform explicitly not trying to be addictive?
- **Cold-start specifics:** which city, community, genre for band finder seeding. Portland/Austin/Nashville suggested, not chosen.

---

## 12. Explicitly Rejected or Deferred

| Idea | Disposition | Reason |
|---|---|---|
| Separate app for musician finding | Rejected | Cold-start problem; build as Classifieds category |
| "Scenes" branding | Rejected | "Community" is clearer |
| Dating as a Bytescape feature | Rejected | Separate app on same protocol |
| Groups first (to train moderation) | Rejected | Inverted — groups are hardest, not easiest |
| Sliders for source priority | Deferred | Stars now; sliders later for power users |
| Image/video-only feed | Rejected | Polymorphic feed, text as first-class |
| Preset default lenses (Visual/Text-forward/Everything) | Rejected | Grounded lenses based on real subscriptions instead |
| Questionnaire asking migration origin | Rejected | Purpose questionnaire instead |
| Auto-following suggested users | Rejected | Suggest, don't auto-follow |
| "Marketplace" framing | Rejected | "Classifieds" |
| Persistent tab bar for feeds by default | Rejected | Fragments attention; Bluesky's failure mode |
| Showing all global feeds a post appears in | Rejected | Not computable, not useful |
| Deleting others' comments on your records | Rejected | AT Protocol constraint — records live in commenter's repo |
| Payments at launch | Undecided | Leaning toward not processing initially |

---

## 13. Immediate Next Actions

1. **Terminology lock-in** — pick two words for feed constructs ("feed" + "lens" recommended).
2. **Interest taxonomy** — author top-level and sub-interest lists.
3. **Engage legal counsel** — ToS, privacy policy, DMCA agent, CSAM process, marketplace facilitator analysis.
4. **Moderation layer design** — reports, labels, queues, appeals, audit logs.
5. **Migration media pipeline scoping** — transcoding, storage, cost model.
6. **Resolve the three big forks** — payments, DMs, labeler strategy.
7. **Refocus feed prototype** — from "better Bluesky feed" to "where migrated life and matched friends converge."
8. **Pick band-finder seed city + genre.**

---

## 14. Key Reference Points

**AT Protocol primitives in use:**
- Custom lexicons for all new record types.
- `community.lexicon.calendar.event` / `community.lexicon.calendar.rsvp` for Events.
- `community.lexicon.location.address` / `community.lexicon.location.geo` for location.
- Firehose (`com.atproto.sync.subscribeRepos`) or Jetstream for real-time consumption.
- AT Protocol **Spaces** (alpha) — required for private Groups, not for Classifieds/Events.

**Competitive references:**
- Bluesky — protocol layer, feed tab model (to differentiate against), moderation labeler model.
- Reddit / Discord — group structure and moderation delegation models (to study, not copy).
- Craigslist — classifieds model without payment processing.
- Les Amis — dating/experience model that works.
- BandMix / Vampr / JamFan — musician-finder failures (pay-to-message, wrong focus, density problem).
- Tapestry — multi-feed app with default-feed-before-customization pattern.

**Design principles to hold:**
- Chronological default = trust-building and ethical.
- Transparency about *why* content appears (source chips).
- Legibility over cleverness.
- User-defined algorithms, not corporate ones.
- Utility over habit.
- Community over scale.

---

*End of brief. This document is self-contained. Any agent working from it should treat landed decisions as fixed unless explicitly told they've been reopened.*
