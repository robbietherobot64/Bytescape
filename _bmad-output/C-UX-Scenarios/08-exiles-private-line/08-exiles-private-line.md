# 08: Exile's Private Line

**Project:** Bytescape
**Created:** 2026-06-14
**Method:** Whiteport Design Studio (WDS)

---

## Transaction (Q1)

**What this scenario covers:**
A user sends and receives E2EE direct messages within Bytescape — private conversations that only they and the recipient can read. Private communication within their rebuilt social graph.

---

## Project Goal (Q2)

**Goal:** Cross-platform engagement — E2EE DMs give users a reason to stay
**Objective:** Trust and data ownership reinforce Bytescape's positioning as the platform where your data is truly yours

---

## User & Situation (Q3)

**Persona:** Digital Exile (High priority)

**Situation:** They've rebuilt their social graph. Now they want private conversations with people they trust — the same people they just reconnected with via import. They're on mobile, sending a quick DM to a friend they just followed.

---

## Driving Forces (Q4)

**Hope:** That private messages are truly private — no one, not even Bytescape, can read them. E2EE that works as simply as Signal.

**Worry:** That E2EE is clunky, requires key exchange ceremony, or doesn't work reliably. Or that it's not actually end-to-end.

---

## Device & Starting Point (Q5 + Q6)

**Device:** Mobile-first — DMs are quick, personal, on-the-go

**Entry:** From another user's profile (tap "Message") or from a notification that someone sent them a DM.

---

## Best Outcome (Q7)

**User Success:**
They open a DM conversation and send a message as easily as texting. No key exchange ceremony, no setup. It just works, and it's end-to-end encrypted.

**Project Success:**
E2EE DMs work reliably across devices. Users who send DMs have higher retention than those who don't.

---

## Shortest Path (Q8)

1. **Direct messages** — Open DM list. See existing conversations and new message notification.
2. **DM conversation** — Open a conversation. Read messages, type a reply. Send. E2EE, no setup required. ✓

---

## Trigger Map Connections

**Persona:** Digital Exile (High priority)

**Driving Forces Addressed:**
- ✅ **Want:** Reclaim identity — private communication within rebuilt social graph
- ✅ **Want:** Trust that data is truly theirs — E2EE means even the platform can't read messages
- ❌ **Fear:** Clunky E2EE that requires setup — must be as simple as texting

**Project Goal:** Cross-platform engagement, Trust/Data ownership

---

## Implementation Note

E2EE library is TBD. Vodozemac (Matrix's Olm+Megolm) is the current research choice, but may change if a more widely accepted fediverse standard emerges. Implementation details come later.

---

## Scenario Steps

| Step | Folder | Purpose | Exit Action |
|------|--------|---------|-------------|
| 08.1 | `08.1-direct-messages/` | Open DM list, see conversations and notifications | Opens a conversation |
| 08.2 | `08.2-dm-conversation/` | Read messages, type reply, send E2EE ✓ | Sends message |