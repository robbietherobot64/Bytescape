# Research: Privacy Circles Across ActivityPub Federation

## 1. How ActivityPub Addressing Actually Works (On the Wire)

### Delivery mechanics

Per the W3C ActivityPub spec (Section 7.1), the **sending server** is responsible for expanding `to`/`cc`/`bto`/`bcc`/`audience` into individual inbox URIs, then POSTing the activity to each inbox. The spec says:

> "An activity is addressed to... the values of `to`, `cc`, `bto`, `bcc`, and `audience`"

The process:

1. **Client posts** an object/activity to their outbox with `to: ["https://bytescape.example/users/alice/circles/close-friends"]`
2. **Sending server resolves** each URI in `to`/`cc`/`bto`/`bcc`:
   - If the URI is the `followers` collection → expand to all follower inbox URIs
   - If the URI is `https://www.w3.org/ns/activitystreams#Public` → do NOT deliver to Public (it's not a real endpoint), but DO include it in the JSON for other servers to read
   - If the URI is an individual actor → deliver to that actor's inbox
   - **If the URI is a custom Collection (like a circle)** → the spec has NO guidance on what to do
3. **`bto`/`bcc` are stripped** from the JSON before delivery, but the sending server used them to determine delivery targets
4. The activity is POSTed to each resolved inbox

### What a circle-addressed activity looks like on the wire

```json
{
  "@context": "https://www.w3.org/ns/activitystreams",
  "type": "Create",
  "id": "https://bytescape.example/users/alice/posts/123",
  "actor": "https://bytescape.example/users/alice",
  "to": ["https://bytescape.example/users/alice/circles/close-friends"],
  "cc": [],
  "object": {
    "type": "Note",
    "id": "https://bytescape.example/users/alice/posts/456",
    "attributedTo": "https://bytescape.example/users/alice",
    "to": ["https://bytescape.example/users/alice/circles/close-friends"],
    "content": "Only my close friends can see this"
  }
}
```

**Critical question**: When Mastodon receives this POST to a user's inbox, what happens?

---

## 2. How Major Servers Handle Unknown Audience Targeting

### Mastodon

**Source**: `app/lib/activitypub/parser/status_parser.rb:101-111`

Mastodon determines visibility from the addressing fields with this exact logic:

```ruby
def visibility
  if audience_to.any? { |to| ActivityPub::TagManager.instance.public_collection?(to) }
    :public
  elsif audience_cc.any? { |cc| ActivityPub::TagManager.instance.public_collection?(cc) }
    :unlisted
  elsif audience_to.include?(@options[:followers_collection])
    :private
  else
    :direct
  end
end
```

**Translation**: When Mastodon receives a post with an unknown Collection URI in `to` (like a circle URI):

| Check | Result for circle URI |
|-------|----------------------|
| `as:Public` in `to`? | No |
| `as:Public` in `cc`? | No |
| Author's followers collection in `to`? | No (it's a *circle* URI, not followers) |
| **Fall through** | **`:direct` (DM)** |

**Mastodon treats circle-addressed posts as DMs.** This means:
- The post will only appear in the DM/conversation view for the recipient
- It will NOT appear in their home timeline
- It will NOT appear in their notifications (unless they're @mentioned)
- The recipient has no way to know this was meant for a "Close Friends" circle

Mastodon also has a `:limited` visibility (value 4 in the enum) added for its own nascent "circle" support, but this is **not federated** — it's for local-only list-based audience filtering. From `app/models/concerns/status/visibility.rb`:

```ruby
enum :visibility,
  { public: 0, unlisted: 1, private: 2, direct: 3, limited: 4 }
```

In `process_audience` (Create handler), Mastodon creates **silent mentions** for accounts in the audience that don't already have explicit mentions. If at least one silent mention exists, visibility is upgraded from `:direct` to `:limited`. But this only works for accounts **Mastodon already knows about locally** — it does NOT resolve the circle Collection URI.

### Friendica

**Source**: `src/Protocol/ActivityPub/Receiver.php:1184-1330`

Friendica has the most sophisticated ACL system in the fediverse. It processes ALL addressing fields:

```php
foreach (['as:to', 'as:cc', 'as:bto', 'as:bcc', 'as:audience'] as $element) {
    $receiver_list = JsonLD::fetchElementArray($activity, $element, '@id');
```

For each receiver URI, Friendica tries to:
1. Match against `Public` collection → mark as global (`TARGET_GLOBAL`)
2. Match against the actor's `followers` collection → add all local followers
3. Match against the parent author's followers collection (for replies)
4. Look up the URI as a local contact (individual actor)

**For unknown Collection URIs (like a circle)**: Friendica tries `DBA::selectFirst('contact', ['uid', 'contact-type'], $condition)` where `nurl = normalizeLink(receiver)`. A circle Collection URI will NOT match any contact, so it's **silently skipped**. The post will have no receivers and be logged as:

> "Post has got no receivers"

Friendica also stores ACL metadata locally via `allow_cid`, `allow_gid`, `deny_cid`, `deny_gid` columns (from `src/Model/Item.php`):

```
'allow_cid', 'allow_gid', 'deny_cid', 'deny_gid'
```

These are Friendica-internal permission sets. `allow_gid` stores which Friendica "circles" (private groups) can see the post. But this metadata **does not federate** — it's only meaningful within a single Friendica instance.

### GoToSocial

GoToSocial has a `mutuals_only` visibility level — posts visible only to accounts that both follow you AND you follow back. However:

- **Outgoing federation**: Mutuals-only posts are sent like followers-only (addressed to the `followers` collection in `to`). The mutuals filtering is enforced **locally** by GoToSocial when deciding which followers to deliver to.
- **Incoming federation**: GoToSocial does NOT understand circle/mutuals concepts from other servers. If it receives a post with an unknown Collection URI, it falls back to standard visibility heuristics (similar to Mastodon).
- **Key limitation**: The mutuals-only visibility works because GoToSocial **already has both sides of the follow relationship** for local recipients, so it can check mutuality at delivery time without needing any protocol extension.

### Misskey / Firefish

No circle support. Unknown Collection URIs in `to`/`cc` are ignored. Posts with non-standard addressing are typically treated as followers-only or DMs depending on whether the sender's followers collection is in the addressing.

### Smithereen

**The only implementation that has actually solved this problem.** Smithereen implements FEP-db0e (actor tokens) for non-public group access. See section 4 below.

### Lemmy

Supports `Group` actors and communities, but no private circles. All community posts are public. Unknown addressing is ignored.

---

## 3. The Specific Technical Gaps (All of the Above)

### Gap A: No way to express circle membership to remote servers

ActivityPub has two relevant mechanisms:
1. **Addressing** (`to`/`cc`/`bto`/`bcc`/`audience`) — tells the *sending* server where to deliver
2. **Collections** — can represent groups of actors

The problem: A circle is a **private** Collection. You could put a circle URI in `to`, but:
- The remote server cannot resolve the circle URI to determine its members (and shouldn't be able to for privacy reasons)
- Even if it could resolve the URI, the remote server's own enforcement depends on its visibility logic, which doesn't have a "circle" concept

### Gap B: Remote servers receive the post but can't enforce who sees it

When Bytescape delivers a circle post to Mastodon user `@bob@mastodon.social`:
1. Bytescape's server correctly identifies bob is in the "Close Friends" circle
2. Bytescape delivers the activity to Bob's inbox
3. Mastodon receives it, sees an unknown URI in `to`, treats it as a **DM**
4. Bob sees it in his DMs, not his timeline — wrong UX
5. Other Mastodon users who are NOT in the circle but follow Alice might never see it (correct), but Bob also can't tell it was meant for a circle (wrong)

Additionally: **if the post is cached on the remote server, any admin with database access can view it**. There is no cryptographic enforcement at the storage layer.

### Gap C: Collection URIs can't be resolved by remote servers

If Mastodon tries to GET `https://bytescape.example/users/alice/circles/close-friends`:
- It should return 403 or 404 (the circle membership is private)
- Even if Bytescape returned the Collection with members listed, Mastodon wouldn't know what to do with it — it has no "circle" concept in its visibility model
- Returning circle membership to any requesting server is a **privacy leak**

### Gap D: bto/bcc hide the circle but lose the semantics

You could put the circle URI in `bcc` and list individual recipients in `to`. But then:
- The recipient sees `to: [their own URI]` and interprets it as a DM
- The circle semantics (this was addressed to my "Close Friends") are lost
- There's no way for the recipient to know other people were addressed

---

## 4. Approaches for Cross-Server Circles

### Approach A: FEP-db0e Actor Tokens (Smithereen's Approach — PROVEN)

**FEP-db0e** (draft, authored by Gregory Klyushnikov / Smithereen) defines "actor tokens" — cryptographically signed temporary proofs of group membership.

**How it works**:

1. The Group (circle) actor exposes a `sm:actorToken` endpoint
2. When a remote server needs to fetch content from the circle's host, it requests an actor token
3. The token is a signed JSON document: `{issuer, actor, issuedAt, validUntil, signatures[{algorithm: rsa-sha256, keyId, signature}]}`
4. The token is attached as `Authorization: ActivityPubActorToken {...}` header on subsequent requests
5. The receiving server verifies: (a) HTTP signature matches the actor, (b) the token was issued by the group, (c) the token hasn't expired, (d) the object is owned by the issuer

**Strengths**:
- Actually implemented and shipping in Smithereen
- No need to expose circle membership lists
- Tokens are time-limited (30 min recommended, 2 hr max) — handles membership changes
- Works for Groups (FEP-400e compatible)

**Weaknesses**:
- Only Smithereen implements it — zero adoption elsewhere
- Designed for Group actors, not personal circles
- Requires both servers to understand the actor token protocol
- Doesn't solve the inbox delivery problem (the activity still needs to be delivered to the right inboxes somehow)
- Requires HTTP signature verification on every content fetch

**Relevance to Bytescape**: We could implement FEP-db0e, but it would only give us private circle access with other FEP-db0e implementations (currently: just Smithereen). For Mastodon/Friendica/GtS users, it provides no benefit.

### Approach B: Individual Inbox Delivery + Semantic Hint

**How it works**:
1. Bytescape expands the circle to individual member inbox URIs (it already knows who's in the circle)
2. Delivers to each member's inbox individually
3. In the `to` field, includes BOTH:
   - The circle URI (for semantic meaning: "this was posted to my Close Friends circle")
   - Individual actor URIs (so remote servers can resolve recipients)

Example:
```json
{
  "to": [
    "https://bytescape.example/users/alice/circles/close-friends",
    "https://mastodon.social/users/bob",
    "https://gotosocial.example/users/carol"
  ],
  "cc": []
}
```

**What happens on each server**:

| Server | Behavior |
|---------|----------|
| Mastodon | Treats as DM/falls through to `:direct`, then upgrades to `:limited` for silent mentions it can resolve. Still wrong UX. |
| Friendica | Resolves individual URIs in `to` as `TARGET_TO` receivers. The circle URI is silently skipped. Users get the post, but no circle semantics. |
| GoToSocial | Similar to Mastodon — individual recipients get the post, treated as direct/mention. |
| Bytescape | Recognizes the circle URI, enforces circle membership, shows in circle feed. |

**Strengths**: No protocol changes needed. Users DO receive the post.
**Weaknesses**: No circle semantics preserved on remote servers. Post appears as DM/mention, not "circle post". Remote server cannot enforce circle-only visibility (any of the user's followers with DB access could see it).

### Approach C: Federation of Circle Definitions

**How it works**:
1. Bytescape exposes circle definitions at well-known URIs (e.g., `/.well-known/bytescape/circles/alice/close-friends`)
2. The circle definition includes membership list (or at least membership verification endpoints)
3. Remote servers that understand the protocol can resolve and enforce circle membership

**Weaknesses**:
- **Privacy leak**: Circle membership must be exposed to remote servers
- **Sync problem**: Circle membership changes must propagate to all relevant servers
- **No adoption path**: Requires every target server to implement Bytescape-specific protocol
- **Revocation latency**: If someone is removed from a circle, all remote servers need to be notified before the next post

**Verdict**: Not recommended. The privacy costs outweigh the benefits.

### Approach D: A "Circle Federation Protocol" Extension

Define a new FEP-style protocol where:
1. Servers advertise support via a well-known capability (e.g., `capabilities: ["https://w3id.org/fep/circle-access"]`)
2. Circle authors expose per-circle membership verification endpoints (not the full list)
3. When a server receives an activity addressed to a circle URI, it queries the origin server to verify whether a specific local user is a member
4. Post delivery uses individual inbox targeting (circle URI in `to` for semantics)

This is essentially a generalized version of FEP-db0e but for personal circles instead of Groups.

**Strengths**: Clean separation of concerns. Privacy-preserving (verification, not enumeration).
**Weaknesses**: No existing implementations. Chicken-and-egg adoption problem.

### Approach E: Trusted Server-to-Server Circle Verification

Similar to D but with a trust model:
1. Bytescape servers trust each other for circle verification
2. A "circle membership proof" is delivered alongside the activity (like a capability URL)
3. Only Bytescape servers can verify these proofs; other servers get fallback (individual delivery)

**Strengths**: Works within the Bytescape network. Graceful degradation for non-Bytescape servers.
**Weaknesses**: Only works for Bytescape-to-Bytescape circles. Doesn't help remote users.

---

## 5. Bytescape-Only Circles Implementation

If we only enforce circles between Bytescape accounts (same server), the architecture is:

### What works
- **Local circles**: Alice creates a "Close Friends" circle, adds Bob and Carol (all on `bytescape.example`). Bob and Carol see the post in their "Close Friends from Alice" feed.
- **Local enforcement**: The Bytescape server can enforce visibility: only circle members see the post in timelines, search, and API responses.
- **Local replies**: Replies from circle members stay within the circle.
- **Circle management**: Add/remove members, rename circles, all local.

### What happens with remote users in the circle
- **Delivery**: Bytescape correctly delivers to each remote member's inbox.
- **Mastodon recipient**: Sees it as a DM (from Mastodon's `:direct` fallthrough). No circle UX.
- **Friendica recipient**: Sees it as a personal mention (`TARGET_TO`). No circle UX.
- **GoToSocial recipient**: Sees it as a direct/mention. No circle UX.
- **Privacy enforcement**: NONE. The remote server stores the post and shows it however it wants. A Mastodon instance admin could see the post in the database even if not in the circle.

### Boundaries
1. **Local-only enforcement**: Circle visibility is guaranteed ONLY on the Bytescape server.
2. **Remote users**: Get the content but not the circle context. Treats as DM/mention.
3. **Forwarding/reblog**: Remote servers that receive a circle post can Announce (boost) it. Bytescape cannot prevent this. Mitigation: use `bcc` to hide the circle URI, but then remote recipients lose all circle semantics.
4. **Reply visibility**: If a remote user replies to a circle post, the reply is addressed to Alice. By default, it would be public or followers-only (per the remote server's default visibility), NOT limited to the circle. Bytescape can enforce that replies from non-circle members are not shown in the circle thread locally, but the reply itself is still visible on the remote server.
5. **Edit/delete**: Edits and deletes federate normally. If Alice edits a circle post, the edit propagates to all recipients. If Alice deletes, the deletion propagates too.
6. **Search**: Remote servers may index the post in search. Bytescape cannot prevent this.

---

## 6. GoToSocial Mutuals-Only Visibility

### How it works

GoToSocial has a `mutuals_only` visibility level. The logic:

1. Alice posts with `mutuals_only` visibility
2. GoToSocial checks: which followers does Alice also follow back?
3. The activity is delivered ONLY to the inboxes of mutual followers
4. On the wire, the activity is addressed `to: [alice's followers collection]` — indistinguishable from a followers-only post
5. **Enforcement happens at delivery time on GoToSocial's side**: only mutual followers' inboxes receive the post

### Key differences from circles

| Feature | GoToSocial Mutuals | Bytescape Circles (proposed) |
|---------|-------------------|------------------------------|
| Membership criterion | Bidirectional follow | Manual group assignment |
| Number of groups | 1 (mutuals) | N (user-defined circles) |
| Expressiveness | Low (only mutuals) | High (arbitrary groups) |
| Federation | Looks like followers-only | No standard mapping |
| On-wire addressing | `to: followers` | `to: circle-URI` (no standard) |
| Remote server understanding | Works (followers-only) | Breaks (unknown URI → DM) |

### Why mutuals work but circles don't

GoToSocial's mutuals-only works because it **reduces to an existing concept** (followers-only) on the wire. The "mutuals" filtering is done at delivery time by the **sending** server, not enforced by the receiving server. This is a key insight: **visibility that reduces to existing addressing concepts federates cleanly; visibility that requires new concepts doesn't.**

---

## 7. Friendica's ACL/Permission System

### How it works

Friendica has the most mature permission system in the fediverse, built on four columns in the `item` table:

```
allow_cid  — allowed contact IDs (allowlist)
allow_gid  — allowed group IDs (circle allowlist)
deny_cid   — denied contact IDs (blocklist)
deny_gid   — denied group IDs (circle blocklist)
```

These form a **permission set** stored via `DI::permissionSet()->selectOrCreate(...)`. A post's `psid` (permission set ID) determines who can see it.

### Federation behavior

1. **Friendica-to-Friendica**: ACL metadata is preserved in a proprietary way. Two Friendica instances can share circle/ACL definitions and enforce them.

2. **Friendica-to-Mastodon**: Friendica maps the ACL to ActivityPub addressing. Individual users in `allow_cid` get listed in `to`. If the post is for a Friendica circle (`allow_gid`), Friendica expands the circle members and delivers to their inboxes individually.

3. **Incoming from other servers**: Friendica processes `to`/`cc`/`bto`/`bcc`/`audience`. Unknown URIs are skipped. No circle semantics are preserved from non-Friendica servers.

### Limitations

- **No cross-implementation circles**: Friendica circles only work between Friendica instances
- **Privacy model is trust-based**: A remote Friendica instance trusts the sending instance's ACL declarations. A Mastodon instance receiving the same post would NOT enforce the ACL.
- **No FEP**: Friendica's ACL system is not standardized; it's a proprietary extension

---

## Summary Matrix: Cross-Server Circle Interoperability

| Server | Receives circle URI in `to` | Receives individual delivery | Enforces circle visibility | Shows circle UX |
|--------|---------------------------|---------------------------|---------------------------|-----------------|
| Mastodon | DM (`:direct`) | DM → `:limited` if silent mention | No | No |
| Friendica | Skips URI, resolves individuals | `TARGET_TO` recipients | No (stores globally) | No |
| GoToSocial | DM/fallback | DM/mention | No | No |
| Misskey | Skips URI | DM/mention | No | No |
| Smithereen | **Resolves via FEP-db0e** | **Yes (with actor tokens)** | **Yes (for Groups)** | **Yes (for Groups)** |
| Bytescape | **Recognizes circle URI** | **Yes** | **Yes (locally)** | **Yes** |

---

## Recommendation for Bytescape

### Phase 1: Local circles (ship first)
- Implement circles for same-server Bytescape accounts
- For remote users in a circle: use individual inbox delivery + circle URI in `to`
- Accept that remote users see it as a DM — this is the least-bad option
- Add `bcc` delivery option where circle URI is only in `bcc` (hidden from recipients) for users who prioritize privacy over semantics

### Phase 2: Semantic degradation layer
- When a remote user receives a circle post, include a `summary` or `contentMap` hint like "[Posted to Close Friends circle]" in the post metadata
- Use a custom property (e.g., `bs:circle: "Close Friends"`) that Bytescape clients can render but other servers ignore gracefully

### Phase 3: FEP-db0e for cross-Bytescape circles
- Implement FEP-db0e actor tokens for Bytescape-to-Bytescape circle content access
- This provides cryptographic enforcement when both servers understand it
- Advertise via `sm:actorToken` endpoint on circle Collections

### Phase 4: Propose a circle federation FEP
- Draft a FEP generalizing FEP-db0e for personal circles (not just Groups)
- Include membership verification endpoint (not enumeration)
- Include semantic addressing (circle name/URI in `to` for display)
- Target: get buy-in from GoToSocial and Friendica developers at FOSDEM/SocialHub

---

## Sources

- W3C ActivityPub Spec: https://www.w3.org/TR/activitypub/ (Sections 5.6, 6.1, 7.1, B.11)
- FEP-db0e "Authentication mechanism for non-public groups": https://codeberg.org/fediverse/fep/src/branch/main/fep/db0e/fep-db0e.md
- FEP-400e "Publicly-appendable ActivityPub collections" (referenced by FEP-db0e)
- Mastodon source: `app/lib/activitypub/parser/status_parser.rb:101-111` (visibility determination)
- Mastodon source: `app/models/concerns/status/visibility.rb` (5 visibility levels)
- Mastodon source: `app/lib/activitypub/activity/create.rb:process_audience` (audience processing)
- Mastodon source: `app/services/fan_out_on_write_service.rb` (local delivery)
- Friendica source: `src/Protocol/ActivityPub/Receiver.php:1184-1330` (getReceivers)
- Friendica source: `src/Model/Item.php:allow_cid/allow_gid/deny_cid/deny_gid` (ACL)
- Smithereen: https://github.com/grishka/Smithereen (FEP-db0e implementation)
- GoToSocial: mutuals_only visibility (local enforcement, federates as followers-only)