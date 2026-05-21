## Phase 4: Federation, Rich Sharing & Profile Platform 📤🌐🎨
**Goal:** Three parallel tracks building the full social platform simultaneously — federation with the fediverse, a rich media sharing engine, and the profile/lens/community system. Designed for independent agents working each track in parallel.

> **Track interdependencies:** Track A (Federation) unlocks several items in B and C marked with *(unlocked by Track A)*. Those items should be stubbed/prepared but not completed until their Track A prerequisite is merged. All other items within each track can proceed in listed order without cross-track blocking.

> **Unsupported content syndication policy:** Some content types (polls, long-form articles, events, etc.) won't be supported on every target network. Until `bytescape.social` is live with public profile links, unsupported content is simply **not syndicated** to that network. Once hosting is live, unsupported content syndicates as a simple HTTP link back to the Bytescape profile where it can be viewed natively.

### Already Complete (from earlier phases)
- [x] **Syndication Backend**: `syndicate_vault_item` command posts to Bluesky via `createRecord`.
- [x] **Syndication History & Rollback**: `share_history` event log with `active` flags, background `verify_syndications` rollback on upstream deletion.
- [x] **Syndication Vault Dedup**: Timeline importers skip re-importing already syndicated items to prevent ghost duplicates.
- [x] **Archive Sorting**: Archive feed uses `effective_timestamp` to bump recently syndicated items to the top of the feed.
- [x] **Connector: Instagram**: `connectors/instagram.rs` — Separate parser for Instagram data export ZIP.

### Security Hardening 🔒
*Cross-cutting audit findings addressed across all tracks. Technical Debt Audit (2026-04-02) surfaced additional HIGH-severity items marked with 🛡️.*

- [x] **CRIT-4 P2P Rate Limiting**: `PeerRateLimiter` on `BytescapeProtocol` — max 3 concurrent connections per peer, 60 req/min sliding window, 64KB payload enforcement, stale entry eviction.
- [x] **CRIT-5 CORS Restriction**: Warp media server restricted to `tauri://localhost`, `https://tauri.localhost`, `http://localhost:1420` (no more `allow_any_origin`).
- [x] **CRIT-6 BLAKE3 Escrow Integrity**: Replaced MD5 with BLAKE3 for identity escrow bundle integrity hashes.
- [x] **HIGH-3 XSS Sanitization**: DOMPurify-based `sanitizeHtml()` (safe tags only) and `stripHtml()` utilities. Applied in `FeedEntryCard`, `QuoteRepostModal`. Codebase audited for `dangerouslySetInnerHTML` — none found.
- [x] **HIGH-5 Blob Hash Centralization**: `blob_hash.rs` with `parse_blob_hash()` and `normalize_blob_ref()`. Replaced all inline hash parsing across 5 files. 19 unit tests.
- [x] **MED-4 Input Length Validation**: ComposeBox hardened — 10K char limit (8K warning), 20 attachment cap, 100MB file size limit (50MB warning), color-coded counters, Post button disabled when over limits.
- [x] **MED-5 MIME Detection Expansion**: `infer` crate (0.16) replacing hand-rolled `mime_from_magic_bytes()` — 100+ file types. Extended `mime_from_path_hint()` with AVIF, SVG, ICO, audio formats.
- [x] 🛡️ **SEC-1 Master Key Plaintext File** 🔥 *(Audit 3.3)*: Keychain file permissions restricted to `0o600` on Unix — prevents other user-level processes from reading the master key. *(Backend — Track A, Sprint v13. Commit: `7ba4c4a`)*
- [x] 🛡️ **SEC-2 Hardcoded Recovery Code** 🔥 *(Audit 3.2)*: Replaced `"bytescape-auto-init"` with random 24-char alphanumeric recovery code generated on identity creation. *(Backend — Track A, Sprint v13. Commit: `7ba4c4a`)*
- [x] 🛡️ **SEC-3 Secrets Never Zeroized** *(Audit 3.4)*: Added `zeroize` crate; `master_password` now uses `Zeroizing<String>` for automatic zeroization on drop. *(Backend — Track A, Sprint v13. Commit: `7ba4c4a`)*
- [x] 🛡️ **SEC-4 SSRF via JWT `aud` Claim** 🔥 *(Audit 4.3)*: PDS URL validation added — rejects private/loopback IPs (127.0.0.0/8, 10.0.0.0/8, 172.16.0.0/12, 192.168.0.0/16, 169.254.0.0/16). *(Backend — Track A, Sprint v13. Commit: `7ba4c4a`)*
- [x] 🛡️ **SEC-5 HTTP Instance URLs Accepted** *(Audit 4.6)*: HTTPS enforcement for Mastodon instances — `http://` URLs auto-upgraded to `https://`. *(Backend — Track A, Sprint v13. Commit: `7ba4c4a`)*
- [x] 🛡️ **SEC-6 XSS in OAuth Error Page** *(Audit 3.11)*: `html_escape()` utility applied to all interpolated values in OAuth error HTML. *(Backend — Track A, Sprint v13. Commit: `7ba4c4a`)*
- [x] 🛡️ **SEC-7 Non-Atomic Keychain Writes** *(Audit 3.7)*: Atomic write-then-rename pattern implemented for keychain persistence. *(Backend — Track A, Sprint v13. Commit: `7ba4c4a`)*
- [ ] 🛡️ **SEC-8 SSRF in AP Inbox** 🔥 *(Audit 6.2)*: `fetch_actor_public_key` fetches arbitrary URLs from untrusted `keyId` field. No private-IP check or timeout. **Fix:** Add private-IP blocklist + request timeout. *(Backend — Track A, Sprint v14)*
- [ ] 🛡️ **SEC-9 No AP Digest Verification** *(Audit 6.3)*: Inbox receives `digest_header` but never verifies it against body hash — body substitution attack possible. **Fix:** Verify SHA-256 digest matches body. *(Backend — Track A, Sprint v14)*
- [ ] 🛡️ **SEC-10 Hand-Rolled SHA-256** *(Audit 6.4)*: 120+ lines of custom SHA-256 instead of `sha2` crate. **Fix:** Replace with `sha2::Sha256`. *(Backend — Track A, Sprint v14)*
- [x] 🛡️ **SEC-11 AP Private Key Leak Risk** *(Audit 6.1)*: `secret_key_hex` field marked `#[serde(skip_serializing)]` on `ApActor`. *(Backend — Track A, Sprint v13. Commit: `7ba4c4a`)*
- [ ] 🛡️ **SEC-12 SSRF in Link Unfurl** *(Audit 7.39)*: `unfurl_link` fetches user-provided URLs with no private IP / localhost check. **Fix:** Add private-IP blocklist. *(Backend — Track A, Sprint v14)*
- [x] 🛡️ **SEC-13 JWT Refresh Race Condition** *(Audit 3.1)*: Double-checked Mutex guard around session refresh cycle prevents concurrent refresh races. *(Backend — Track A, Sprint v13. Commit: `7ba4c4a`)*

---

### Track A — Federation & Connectors 🌐
*Agent focus: Rust backend, protocol implementation, data import/export. AP is the critical path — it unblocks items across all three tracks.*

#### A0. Bluesky OAuth
- [x] **A0.1 OAuth Login Flow (PKCE + DPoP + PAR)**: Full Bluesky OAuth implementation replacing app-password auth. Pushed Authorization Requests, DPoP proof generation with `p256` ECDSA, PKCE `S256` code challenge, localhost callback server with auto-shutdown. `atrium-oauth` v0.1 integration with `OAuthSession` managing token lifecycle. *(Commits: `538034a`, `abc92fa`)*
- [x] **A0.2 DPoP-Authenticated Timeline**: OAuth sessions use user's PDS URL (resolved via `OAuthSession::base_uri()`) for authenticated API calls instead of `bsky.social/xrpc`. *(Commit: `3b01559`)*
- [x] **A0.3 Identity Hijack Prevention**: Fixed auto-generated local identity overwriting OAuth login identity during `check_auth_status`. Local identity creation now requires explicit `local_username` flag. *(Commit: `a45a8d5`)*
- [x] **A0.4 Public API Migration**: Migrated unauthenticated reads from `bsky.social/xrpc` (now requires auth for all endpoints) to `public.api.bsky.app/xrpc`. Split into `PUBLIC_XRPC` (unauthenticated) and `AUTH_XRPC` (Bearer-auth) constants. *(Commit: `2d970df`)*

#### A1. ActivityPub Core
Federation with the wider fediverse. Protocol implementation informed by [Streams](https://codeberg.org/streams/streams) / [Forte](https://codeberg.org/fortified/forte).

- [x] **A1.1 AP Actor & Inbox/Outbox**: Create Bytescape AP actor at `bytescape.social/@{username}`. Implement HTTP signature verification, inbox POST handler, outbox GET endpoint. Add `ActivityPub` variant to `Source` enum. *(8 files, 1,636 lines, 22 tests. Commits: `7c58c40`, `a4e4062`, `28a6b8c`)*
- [x] **A1.2 Basic Mastodon/Lemmy Support**: Feed reading, posting, DMs via custom AP C2S/S2S client. Follow/Accept/Reject activities. *(Sprint v7 — `05d6d4b`)* ⚠️ *Sprint v8 Post-Mortem: Mastodon connector uses fake `mastodon:instance:id` identifiers in `did` fields (13 locations in `connectors/mastodon.rs`). Identity linking is implicit only. See A1.2b for remediation.*
- [x] **A1.2b Identity Architecture Remediation** 🔥: *(Partially complete — Sprint v8, completed Sprint v11)* Sprint v8 added `LinkedAccount` data structure, `master_did` root identity, formal identity linking in keychain, Settings screen identity UI with disconnect buttons + Mastodon connect. Sprint v10 added platform selector and Bytescape identity branding. **Sprint v11 (commit `baf72a4`):** (1) ✅ Removed `generate_platform_plc()` + `base32_lower_encode()` — Mastodon accounts now use `acct:user@instance` as canonical identifier. Startup migration converts existing fabricated `did:plc` entries. 8 new Rust tests. (2) ✅ AP actor DID derivation already fixed in Sprint v8 — verified `did_key_from_ed25519_bytes()` used consistently. (3) ✅ Simplified `get_owner_did()` from 5-level to 3-level hierarchy (`did:web` → `did:plc` real Bluesky only → `did:key`).
- [ ] **A1.3 Data Integrity Proofs (FEP-8b32)**: Sign all outbound AP activities with ed25519 (`eddsa-jcs-2022`) using Iroh node keys + `json-canonicalization` crate.
- [ ] **A1.4 Actor Metadata (FEP-fb2a)**: Map Bytescape profile fields to/from `attachment` array on AP actor records.
- [ ] **A1.5 Site Actor Discovery (FEP-d556)**: Fetch domain root as ActivityStreams `Service` actor for server-level metadata.
- [ ] **A1.6 Multibox Delivery (FEP-0499)**: Batch deliveries to multiple inboxes on the same server.

#### A2. AP Rich Features
- [ ] **A2.0 Threadiverse Account Linking & Subscription Sync (Priority 1)**: Link Lemmy, PieFed, and mbin identities; ingest joined/subscribed communities; expose normalized community feed endpoints for Groups tab and Forum browser. Delivery gate: close `SEC-8`, `SEC-9`, `SEC-10`, and `SEC-12` before broad rollout.
- [ ] **A2.1 Direct Message Routing (`nomad:directMessage`)**: Route inbound `directMessage: true` notes to ChatScreen, others to feed.
- [ ] **A2.2 Conversation Containers (FEP-171b / FEP-400e / FEP-7888)**: Thread creator owns a `Collection` object; replies `Add`ed by owner after moderation.
- [ ] **A2.3 Comment Permissions (`canReply` + `endDate`)**: Emit `canReply` and optional `endDate` on outbound posts.
- [ ] **A2.4 Expiring Content (`expires`)**: Add `expires_at` field to `BytescapeItem`. Background task auto-deletes expired items and emits federated `Delete`.
- [ ] **A2.5 Quote Posts (FEP-e232)**: Structured quote-post support via `tag` with `type: Link`. Add `quote_uri` field to `BytescapeItem`.
- [ ] **A2.6 Federated Search (`canSearch`)**: Discover `searchContent`/`searchTags` endpoints from AP actor records.
- [ ] **A2.7 Groups (AP `Group` Actor)**: Federate local groups as AP `Group` actors (FEP-1b12 / Lemmy-compatible). Three visibility modes: Public (auto-join), Closed (mod approval), Private (invite-only). `Follow` → `Accept` for joining; posts sent as `Create/Page` to Group inbox; Group wraps in `Announce` and distributes to followers. Bidirectional federation with Lemmy/PieFed communities. See B4 for the full data model and topic hierarchy.
- [ ] **A2.8 Private Media (Bearcaps/OCAP)**: Generate capability URIs for private media syndication.

#### A3. AP Identity & Auth
- [ ] **A3.1 Nomadic Identity Federation (FEP-ef61 / FEP-c390)**: Emit `copiedTo` in AP actor record listing all device endpoints, handle `Sync` activity to mirror profile changes. Identity Proofs (FEP-c390) link `did:key` to AP actor.
- [ ] **A3.2 OpenWebAuth (FEP-61cf)**: Federated SSO — authenticate to remote fediverse servers via home endpoint to access permission-gated content.

#### A4. Remaining Connectors
- [ ] **A4.1 Connector: Threads**: `connectors/threads.rs` — Threads data export ZIP parser. Threads uses AP internally, so live feed reading may fall out of A1.2 with Threads-specific profile resolution. Add `Threads` variant to `Source` enum.
- [ ] **A4.2 Connector: RSS/Atom**: Add `feed-rs` crate, create `connectors/rss.rs` for blog/newsletter subscriptions. Add `Rss` variant to `Source` enum.
- [ ] **A4.3 Connector: Article Extraction**: Add `readability` crate for sanitized HTML from arbitrary URLs → stored as `BytescapeType::Article`.

#### A5. Platform Integrity & Anti-Bot 🛡️
*Bytescape is 100% user-generated content. No AI bots, no spam accounts, no automated posting. These measures apply to Bytescape-native accounts and to federated content ingested from external protocols.*

> **Philosophy**: We can't control what happens on Bluesky or Mastodon, but we can control what Bytescape amplifies. Federated content from external sources passes through the same detection pipeline — flagged content is demoted or hidden, not displayed alongside human posts.

- [ ] **A5.1 Identity Verification Gate**: New Bytescape identities (local or hosted on `bytescape.social`) must pass a proof-of-humanity step during registration. Options (implement at least two, configurable):
  1. **Interactive CAPTCHA**: Locally-rendered challenge (no third-party CAPTCHA service — keep it privacy-respecting). E.g., image-based puzzle, drag-to-solve, or audio challenge. Rendered in the app UI, verified by the Rust backend.
  2. **Invite-only onboarding**: New accounts require an invite code from an existing user. Each user gets N invite codes (configurable, default 5). Invite tree is tracked for abuse tracing.
  3. **Email verification** *(for hosted accounts)*: When `bytescape.social` is live, require email confirmation. Rate-limit registrations per email domain. Block known disposable email providers.
  4. **Vouching system**: Existing users can vouch for new accounts. Unvouched accounts have limited posting visibility until vouched by ≥2 peers.
  *(Backend — Track A)*
- [ ] **A5.2 Rate Limiting & Behavioral Analysis**: Detect and throttle bot-like posting patterns on Bytescape-native accounts:
  1. **Posting rate limits**: Max posts per hour/day (configurable, default 30/hr, 200/day). Burst detection — flag accounts that post >5 times in 60 seconds.
  2. **Content similarity detection**: BLAKE3-hash the text content of each post. If an account posts >3 near-identical items within 24 hours, flag for review. Use Levenshtein distance or n-gram similarity for fuzzy matching.
  3. **Engagement ratio monitoring**: Accounts that post heavily but never interact (no likes, replies, or DMs) get flagged. Pure broadcast accounts are suspicious.
  4. **New account probation**: Fresh accounts (first 7 days) have reduced posting limits (10/hr, 50/day) and cannot DM non-contacts.
  *(Backend — Track A)*
- [ ] **A5.3 Federated Content Filtering**: Apply bot/spam detection to content ingested from Bluesky, AP, and other federated sources:
  1. **AT Protocol labeler integration**: Subscribe to community bot-detection labelers on Bluesky. Content labeled as bot-generated is hidden by default (user can override in settings).
  2. **AP actor heuristics**: Check inbound AP actors for bot signals — missing `summary`/bio, default avatar, account age <24h with >100 posts, `bot: true` flag in actor metadata (Mastodon sets this).
  3. **Content-level signals**: Detect AI slop patterns — repetitive phrasing, excessive hashtag stuffing (>10 per post), URL-only posts from unknown domains, identical text posted to multiple targets.
  4. **User-level block/report**: Users can flag accounts as bots. Aggregated reports (≥3 unique reporters) auto-hide the account's content platform-wide pending review.
  *(Backend — Track A, builds on A1.1 and A0)*
- [ ] **A5.4 AI Scraping Prevention (Hosted)** *(unlocked by A1.1 + hosting)*: Protect Bytescape user content from AI training data harvesting when served via `bytescape.social`:
  1. **`robots.txt`**: Block all known AI crawlers — GPTBot, CCBot, Google-Extended, anthropic-ai, Bytespider, etc. Maintain an updatable blocklist.
  2. **`X-Robots-Tag` headers**: Serve `noai, noimageai` on all user content pages.
  3. **`ai.txt`** *(emerging spec)*: Publish machine-readable AI usage policy at `bytescape.social/ai.txt`.
  4. **Rate limiting**: Aggressive rate limiting on `bytescape.social` — max 60 req/min per IP, CAPTCHA challenge on sustained high-frequency access patterns.
  5. **Hotlink protection**: Prevent direct embedding/scraping of user media. Serve images via signed, time-limited URLs when accessed from non-Bytescape referrers.
  *(Backend — Track A, hosted infrastructure)*
- [ ] **A5.5 Content Provenance & Attestation** *(stretch)*: Cryptographic proof that content was created by a human using the Bytescape app:
  1. **Signed posts**: Every `BytescapeItem` created locally is signed with the user's Iroh ed25519 key. The signature covers the content hash + timestamp. Federated recipients can verify the signature against the user's published `did:key`.
  2. **Device attestation** *(research)*: Investigate platform-specific attestation (Android SafetyNet/Play Integrity, Apple DeviceCheck) to prove content originated from a real device, not a script. Privacy implications need careful evaluation.
  3. **C2PA metadata** *(stretch)*: For photos/videos, embed C2PA (Content Credentials) provenance data proving the media was captured on a real camera and not AI-generated. Requires integration with the C2PA Rust SDK.
  *(Backend — Track A, research phase)*

---

### Track B — Profile, Lenses & Communities 🎨
*Agent focus: Frontend React components, UI screens, CSS, map integration. No AP dependency for most items — build against local data and P2P peers.*

#### UF. User Feedback — Critical UX Overhaul (2026-03-14) 🔥
*Direct user feedback. These take priority over new feature development. Items marked ⚡ are bugs in "completed" features that need immediate fixing. Items marked 🔄 are design philosophy changes that require rethinking existing implementations.*

> **Philosophy shift — Filters, not Lenses:** The Gallery/Reader "lens" concept is being replaced with **feed content-type filters**. Instead of switching to entirely different views, users filter the main feed by content type (images, videos, articles, short text, etc.) and the feed adapts its card layout to optimize for that type. The feed stays the feed — it just shows different slices.

- [ ] ⚡ **UF.1 Layout & Spacing Overhaul**: Default to fullscreen on launch. Sidebars, content area, and panels should fill available width. Feed tabs and filters align with the edges of the content section. All panels and content adapt fluidly to window resize. Currently the app wastes horizontal space — fix CSS grid/flex to be full-width responsive. *(Frontend — Track B)* ⚠️ *Sprint v5 Update (2026-03-19): Window maximized on launch FIXED (`5213f01`). Remaining: full-width CSS grid/flex responsive layout for sidebars, panels, content area.*
- [x] ⚡ **UF.2 Feed Post Card Sizing**: Posts are too narrow in height. Post cards should be more symmetrical (closer to square), and images/video previews should show the full media rather than cropping aggressively. Adjust `FeedEntryCard` aspect ratios and image container styling. *(Commit: `f08b001`. Aspect ratio changed to 4/3.)*
- [ ] ⚡ **UF.3 Friends List Shows Only Chatted Users**: The friends/contacts list in the Social tab only shows users you've chatted with, not all connected contacts. It should show **all** contacts (Bluesky follows, P2P peers, imported contacts) with a chat initiation button next to each. *(Frontend + Backend — Track B + A)* ⚠️ *Sprint v6 Update: Chat initiation now fully functional — `get_or_create_bsky_convo` backend command (`bc5fcf6`) + frontend wiring (`4a02200`, `748d181`) enables clicking any Bluesky contact to start a new DM. Remaining: archive-imported contacts (Facebook friends, Instagram follows) not yet merged into unified contact list.*
- [x] ⚡ **UF.4 Feed Friends Panel — Missing Chat + Profile Actions**: No chat button next to user names on the feed sidebar friends list. Clicking a profile does nothing. Fix: chat icon → opens DM, profile click → navigates to user's profile (Bluesky profile, AP actor page, or Bytescape peer profile). *(Commit: `f08b001`. Chat handler + DID wiring in FriendsPanel.)*
- [x] 🔄 **UF.5 Following/Subscribed Tab Dedup**: "My Contacts" section on the Following view is a worse version of the friends tab. "Subscribed" is a copy of "All" sidebar. Redesign: merge contacts into the Social tab (its home), collapse subscribed into All with subscription-source filters instead of a separate tab. *(Frontend — Track B)* ✅ *Sprint v4 Audit: Subscribed tab now has a DISTINCT purpose — fetches only custom feeds (`list_saved_feeds`) + followed hashtags, properly wired to `get_unified_feed`. 4-tab system: All (firehose), Following (social graph), Subscribed (curated feeds/hashtags), Saved (bookmarks). Commit: `277c3a0`.*
- [x] 🔄 **UF.6 Feed Content-Type Filters (Replaces Lenses)**: Replace the Gallery/Reader lens toggle with **content-type filter chips** on the feed toolbar. Filters: 📝 Text · 📸 Images · 🎬 Video · 📰 Articles · 🔗 Links. Each filter adjusts the feed query to only show items of that type and optimizes the card layout (image filter → larger thumbnails in a grid; article filter → headline + excerpt + reading time; video filter → video player cards). Add a 🌐 Source filter (Bluesky / ActivityPub / Local / Archives / All). Filters are combinable. This replaces B1.1, B1.2, and B1.3. *(Frontend — Track B, Backend content-type tagging — Track A)* ✅ *Sprint v4 Audit: Implemented as 6 media lens toggle buttons (All / Images / Video / Short / Long / Articles) on FeedScreen. Source filter also present as a platform dropdown. Not exactly "filter chips" visually, but functionally equivalent. Commits: `69aa92f`, `a031b09`.*
- [x] ⚡ **UF.7 Article Filter — Content Quality**: The article/reader view shows YouTube videos, GIFs, and links that aren't articles. The article filter must only show: blog posts, news articles, long-form text posts (>500 chars), and `BytescapeType::Article` items. Exclude: video embeds, GIF-only posts, short link shares, image-only posts. Backend needs a `content_classification` field or heuristic to tag items. *(Content — Track C, Backend — Track A)* ✅ *Sprint v4 Audit: `classify_feed_entry` restored in `feed_aggregation.rs` (line 85). Items now properly classified as Status/Gallery/Article/Link/Video based on content heuristics. Commit: `77702d9`.*
- [x] ⚡ **UF.8 Profile Builder Broken**: "Customize" on the profile shows a blank screen that says "Body" on hover. GrapesJS is not initializing properly. Fix: ensure GrapesJS editor loads with interactive toolbars, add-block buttons, drag-and-drop panels, and configuration dropdowns for size/shape/color. The builder must be usable by a non-technical user. *(Commit: `f08b001`. Removed `panels: { defaults: [] }` override, restored default toolbars + style manager.)*
- [ ] 🔄 **UF.9 Profile Page Rework**: Profile posts are too wide — make them narrow cards. Split profile feed into two tabs: **Wall** (posts by/to the user — pinnable, guestbook-like) and **Posts** (user's posts on the wider web). Both tabs have the same filter chips as the main feed (UF.6). Remove the stats bar (media count, vault files, storage). Move network/source display into a filter box on the Posts tab. Add verified account badges for linked external accounts. *(Frontend — Track B)* ✅ **Sprint v13 partial delivery (commit `4d6b175`):** Three-column profile bio layout implemented — Left (About, Now Playing, Links), Center (Guestbook), Right (Connections). Photos section removed. Profile content area widened from 560px to 960px. Responsive collapse on mobile/tablet. ⚠️ **Remaining:** Profile image previews still broken (small box with X). Wall/Posts tab split, stats bar removal, account badges not yet done.
- [ ] 🔄 **UF.10 Social Module Redesign**: The Social tab is the weakest module. Current "Browse Profiles" opens a redundant second browser bar below the main Omnibar — remove it. Redesign the Social tab to focus on: ① managing followers/following across all platforms, ② webring membership and discovery, ③ friend search and discovery, ④ cross-platform contact management. The sidebar icons (browse, search, add/remove) are closer to the right UX — expand on that pattern rather than the current profile browser approach. *(Frontend — Track B)*
- [ ] 🔄 **UF.11 Settings Consolidation**: Merge "Account" and "Connected Accounts" into one section — Bytescape identity as parent, linked accounts below with "Link New Account" button. Add sections: default search settings (search engine, scope), privacy settings (global search visibility, friend request policy), browser customization (ad blocker toggle, privacy level). Move "Bluesky Feeds" management out of Settings and into the Feeds screen directly. Evaluate whether "Device Sync" is still needed (P2P node pairing covers this) — if redundant, remove. *(Frontend — Track B)* ✅ **Sprint v13 delivery (commit `35fe96a`):** Unified green "Connect Account" button with platform picker dropdown implemented in SettingsScreen. Selecting a platform shows the auth form for that specific platform. ⚠️ **Remaining:** Search/privacy/browser settings sections NOT added. P2P Connections section still present. "Bluesky Feeds" not moved to Feeds screen.
- [ ] ⚡ **UF.12 Import Screen UX Fix**: ① Content is crushed to upper-left — center it. ② Remove redundant "View Feed" button. ③ Change "Shred Surveillance & Save Memories" → "Import Archive". ④ Change "Exorcism Complete" → "Import Complete". ⑤ Classify and define discovered trackers with categories and descriptions rather than just a count. *(Frontend — Track B)* ✅ *Sprint v4 Audit: AuditScreen fully rewritten. Commits: `d642229`, `4aec883`.* ✅ **Sprint v13 delivery (commit `a12346a`):** Retro ASCII terminal animation with macOS-style title bar, scrolling log lines, animated sliding progress bar, blinking cursor. Auto-redirect to profile posts after 5s countdown on completion. ⚠️ **Remaining:** ⑧ Uncertain classification review process not implemented. User also requests import button should be "big and green" so it stands out.
- [x] ⚡ ~~**UF.13 Facebook Import Quality**~~: Facebook import glitches the import screen and shows random activity instead of actual posts and media. Major rework needed in `connectors/facebook.rs` — prioritize posts with text/photos/videos, filter out low-value activity logs (likes, reactions, login events, ad interactions). *(Backend — Track A)* ✅ *Sprint v6 Verified: Parser verified against workspace archive (`facebook-rabiezaater-2025-01-12-TwiR2QHB`). HTML format correctly detected, CSS selectors match perfectly, `posts/your_posts` path matching covers all post files, noise filter handles lifecycle events/friend requests/empty posts/ad interactions (50+ exclusions). 125 media files extracted. Quality: GOOD. Only operational issue: archive on disk must be a ZIP (not pre-extracted folder). Instagram connector (507 lines) still needs testing. See Open Issues for detail.*
- [x] 🔄 **UF.14 Theme Customization Enhancement**: Users should be able to click any color swatch in a theme and change it individually (custom color picker per CSS variable). Support importing images/GIFs as backgrounds. Provide default animated background options. Themes become fully user-customizable, not just preset switching. *(Content — Track C)* ✅ *Sprint v4 Audit: ThemeCustomizer.tsx (658 lines) — per-color picker for 21 CSS variables across 4 groups (Backgrounds, Accents, Text, Links). 7 background presets (Aurora, Sunset, Ocean, Warm Mesh, Matrix, Retro Grid). File upload (4MB limit) + custom URL input. Tile/cover mode toggle. 20 tests. Commits: `ce5e130`, `e0606a1`.*
- [ ] 🔄 **UF.15 Export Manager & Account Deletion**: Add "Export" option before "Clear Vault" — detailed export manager to export whole or partial vault + profile data as a ZIP file in JSON format. Rename "Clear Vault" to "Delete Account" — permanently wipes all data, unlinks all connected accounts, removes identity from the platform. *(Frontend + Backend — Track B + A)* ⚠️ *Sprint v5 Update: Export wired — frontend button invokes `export_vault_data` with save dialog (`aab39db`). Remaining: account deletion (wipe all data, unlink accounts, remove identity).*
- [x] ⚡ **UF.16 Feed Refresh Performance**: Feed takes tens of seconds to refresh, appearing stalled. Investigate: timeline fetch timeout, redundant API calls, missing pagination, heavy deserialization. Add visible loading indicators and progressive rendering (show cached items immediately, update when fresh data arrives). *(Backend — Track A)* ✅ *Sprint v5 (2026-03-19): Resolved. Root causes: (1) OAuth Mutex held across network calls → changed to `RwLock<Option<Arc<>>>` (commit `fd3ebd1`). (2) Serial custom feed fetches → `futures::future::join_all` for parallel. Feed load: 29s→~2s. Batch blob resolution (`623d3c6`) + parallel IPC in frontend. Progressive video poster display (`1e0386e`).*
- [x] 🔄 **UF.17 Profile Icon → Account Switcher Dropdown** *(User feedback 2026-03-28)*: AccountSwitcher component created in TabBar right side. Profile avatar + dropdown showing current identity, connected accounts, and "Connect New" action. "Profile" added to hamburger navigation menu. Connected accounts fetched from `list_vault_sources` on dropdown open. *(Frontend — Track B, Sprint v13. Commit: `32c5332`)*
- [x] 🔄 **UF.18 Vowel-less Platform Abbreviations** *(User feedback 2026-03-28)*: `src/utils/platform.ts` created with `platformAbbrev()` and `platformEmoji()` utilities. Convention applied to 6 files: FriendsPanel, ProfileScreen, FeedScreen, FeedRightPanel, GalleryLens, ReaderLens — all filter dropdowns and source buttons use centralized abbreviation map. *(Frontend — Track B, Sprint v13. Commit: `6be4569`)*
- [ ] ⚡ **UF.22 Data Import Username Suggestion Bug** *(User feedback 2026-04-03)*: Initial data import username suggestion concatenates full handle + domain name together (e.g., `@usernamedomainnamesuffix`). Should cut off any characters after the first period, only capturing the username portion as the default suggestion. *(Frontend — Track B)*
- [ ] ⚡ **UF.23 Instagram Images Not Loading on Feed** *(User feedback 2026-04-03)*: Instagram images do not load on the feed (just broken/empty placeholders). They load fine in the vault. Likely a blob URL resolution issue specific to Instagram source items in the feed context vs. vault context. *(Frontend + Backend — Track B + A)*
- [ ] 🔄 **UF.19 Auto-Login to Linked Platforms** *(User feedback 2026-03-28)*: When visiting a profile on a platform (e.g., Bluesky) and the user has a linked account for that platform, they should be **automatically logged in** and able to interact. If the user has NO linked account on that platform: show a Bytescape placeholder profile with Bytescape interaction options (DM via P2P, follow via Bytescape), plus a toggle in the upper-left to view the original platform profile (read-only, logged out). *(Frontend + Backend — Track B + A, depends on B10.7 External Web Browsing)*
- [ ] 🔄 **UF.20 Feed Stability Overhaul** *(User feedback 2026-03-28)*: The feed rendering is fundamentally unstable — images blink, posts resize unpredictably, gaps appear between items, virtualization causes visual jitter. This needs a ground-up re-architecture of the feed rendering pipeline: stable content measurement before display, image pre-loading with placeholder dimensions, CSS containment (`contain: content`), debounced scroll handlers, and possibly switching from dynamic-height virtualization to fixed-height chunked rendering. This is a high-effort overhaul that touches VirtualizedFeedList, FeedEntryCard, BlobImage, and the overall feed layout. *(Frontend — Track B, High effort)*
- [ ] 🔄 **UF.21 Desktop PDS Hosting & Federation** *(User feedback 2026-03-28)*: User wants to host data on a desktop server instance/PDS and federate with the larger fediverse. This is already scoped in Phase 4.5 (Server Foundation) — confirms user priority alignment with the server deployment roadmap. Key deliverables: Tranquil PDS deployment, custom AP server, Iroh relay, identity resolution. *(Cross-track — Phase 4.5)*

#### B1. ~~Lenses & Content Views~~ → Feed Content Filters *(reworked per UF.6)*
- [x] ~~**B1.1 Lens: Gallery**~~: *(Implemented but user feedback: "worst possible version of Instagram." Replaced by UF.6 Image content filter with optimized grid layout.)*
- [x] ~~**B1.2 Lens: Reader**~~: *(Implemented but user feedback: "totally busted — shows YouTube videos, GIFs, links." Replaced by UF.6 Article content filter with UF.7 quality filtering.)*
- [x] ~~**B1.3 Item-Type Rendering**~~: *(Implemented but user feedback: lens paradigm is wrong — should be feed filters, not separate views. Replaced by UF.6.)*

#### B2. Profile Builder & Theming
- [x] **B2.1 GrapesJS Integration**: Embed GrapesJS drag-and-drop module builder in `ProfileBuilderScreen`. Outputs clean HTML/CSS stored locally in user's Willow store. Requires `grapesjs` npm package. ⚠️ *User feedback: shows blank screen — see UF.8 for required fixes.*
- [x] **B2.2 Raw HTML Override**: Upload custom HTML/CSS/JS directly to Willow store. Rendered in a sandboxed `<iframe>` to prevent XSS.
- [x] **B2.3 DID Meta Tags**: Emit `<meta name="bytescape:did">` and cross-platform subscription link tags for client-side DID resolution.
- [x] **B2.4 Widget System**: Away message, music player, friends list, guestbook, visitor counter, post feed, media grid — live React widget hydration from GrapesJS blocks, with persistent configuration via Tauri commands and redb storage.
- [x] **B2.5 Theme Engine**: Three built-in themes — **Cozy Mode** (GeoCities default), **Desktop Mode** (Win98 silver/teal, sharper bevels, system font, no stars), **Midnight Mode** (deep blues, soft purples, rounded corners). `ThemeId` type, `useThemeStore` (Zustand + localStorage persistence), `useTheme()` hook applies `data-theme` attribute on `<html>`. `ThemePicker` component in SettingsScreen Appearance card with swatch previews and instant switching. Ghost CSS variables (`--accent-purple`, `--bg-primary`, etc.) defined with defaults. 5 ThemePicker tests. ⚠️ *User feedback: needs per-color customization + animated backgrounds — see UF.14.*
- [x] **B2.5b Hacker Theme**: `[data-theme="hacker"]` — off-black (#0a0a0a), bright green (#00ff41), Courier New monospace, no border radius, full CSS variable set. Selectable via ThemePicker. *(Sprint v3 delivery)*
- [x] **B2.5c ThemeCustomizer**: Per-color picker for 21 CSS variables (4 groups: Backgrounds, Accents, Text, Links), 7 background gradient presets, image/GIF upload (4MB limit) + custom URL, tile/cover mode toggle, reset controls. 20 tests. *(Content agent, commits: `ce5e130`, `e0606a1`)*
- [ ] **B2.6 Dual-Format Serving** *(unlocked by Track A — A1.1)*: Profile URL serves HTML to browsers and Atom/Lexicon to aggregators simultaneously via `<link rel="alternate">`.
- [ ] **B2.7 "Memory" Post Type** *(tentative, low priority)*: Vault item resurfacing with "On This Day" semantics and optional syndication as a nostalgia post. Details TBD when we get to it.

#### B3. ~~Peer Profile Browser~~ → Social Module *(reworked per UF.10)*
- [x] ~~**B3.1 Profile Browser Tab**~~: *(Implemented but user feedback: opens redundant second browser bar, Social module is weakest — needs redesign. See UF.10.)*
- [x] ~~**B3.2 Sandboxed iframe Renderer**~~: *(Implemented. Renderer code may be reused in the redesigned Social module.)*
- [ ] **B3.3 Swarm Caching**: Temporarily cache visited profile data locally (Iroh blobs, signed by owner's key) to distribute load from high-traffic profiles.
- [ ] **B3.4 Pub Node Support**: Allow users to configure a dedicated Pub pinning node for 24/7 profile availability without full self-hosting.

#### B4. Groups, Topics & Location

Three-layer community system: **Topics** (hierarchical categories, like PieFed/old-style forums) → **Groups** (communities nested under topics) → **Posts** (BytescapeItems tagged to groups). Designed for bidirectional federation with Lemmy/PieFed communities via AP `Group` actor (see A2.7). Topic hierarchy is local-only (PieFed model — not federated); groups federate as AP `Group` actors.

**Priority note:** This is the first post-v25 feature wave. Deliver in order: account linking + subscription ingest → real forum/community browsing → unified groups feed population.

##### B4a. Topic Hierarchy (local-only organizational tree)
- [x] **B4.1 Topic Data Model**: `Topic` record in redb — `id`, `name`, `slug`, `parent_id` (nullable → root), `description`, `icon`, `sort_order`, `created_by`, `created_at`. Adjacency-list tree structure. ✅ *Sprint v12 — `models/groups.rs` (133 lines, 10 types), commit `c431990`.*
- [x] **B4.2 Topic Tree Commands**: `create_topic`, `update_topic`, `delete_topic` (only if no groups assigned), `get_topic_tree` (returns full `Vec<TopicNode>` with nested children + group summaries + subscription state). ✅ *Sprint v12 — 7 Tauri commands in `commands/groups.rs`, commit `c431990`.*
- [x] **B4.3 Topic Subscriptions**: `subscribe_topic` / `unsubscribe_topic`. Subscribing to a topic includes all its sub-topics and groups in the Groups feed. `TopicSubscription` table in redb. ✅ *Sprint v12 — commit `c431990`.*
- [x] **B4.4 Default Seed Topics**: On first run, seed the topic tree with: Fediverse > {Bytescape > {Announcements, Feature Requests, Bug Reports, Groups (meta-topic for suggesting new topics)}, Lemmy, Mastodon, PieFed}, Technology > {Programming, Linux & FOSS, Security}, Health & Wellness, Art & Creative, Gaming, Science, News & Politics. ✅ *Sprint v12 — 18 seeded topics, `seed_default_topics()`, commit `c431990`.*

##### B4b. Groups (communities under topics)
- [x] **B4.5 Group Data Model**: `LocalGroup` record in redb — `group_id`, `name`, `slug`, `description`, `visibility` (Public/Closed/Private), `topic_id` (FK to Topic), `owner_did`, `icon_blob`, `banner_blob`, `rules` (markdown), `posting_restricted_to_mods`, `member_count`, `created_at`, `updated_at`. Three visibility modes: ✅ *Sprint v12 — commit `c431990`.*
  - 🔓 **Public** — searchable globally, auto-join on request
  - 🔒 **Closed** — searchable globally, join requires moderator approval
  - 🔐 **Private** — invite-only, not listed in search results
- [x] **B4.6 Group CRUD Commands**: `create_group`, `update_group`, `delete_group`, `get_group`, `list_groups_by_topic`, `search_groups` (full-text on name/description, excludes Private groups from non-members). ✅ *Sprint v12 — 6 Tauri commands, commit `c431990`.*
- [x] **B4.7 Group Membership**: `GroupMember` table — `group_id`, `member_did`, `role` (Owner/Moderator/Member), `status` (Active/Pending/Invited/Banned), `joined_at`. Commands: `join_group` (auto-Active for Public, Pending for Closed), `leave_group`, `approve_member`, `reject_member`, `invite_member`, `ban_member`, `set_member_role`, `get_group_members`. ✅ *Sprint v12 — core ops done (join/leave/members/memberships), approve/invite/ban deferred to v13, commit `c431990`.*
- [x] **B4.8 Group Feed**: `GroupPost` table links `BytescapeItem` entries to groups — `group_id`, `item_id`, `pinned`, `shared_by` (nullable DID for cross-posts), `posted_at`. Commands: `post_to_group`, `get_group_feed`, `get_groups_feed` (aggregated feed from all subscribed topics + joined groups), `pin_group_post`. ✅ *Sprint v12 — core feed ops done (post/share/get_group_feed/get_groups_feed), pin deferred to v13, commit `c431990`.*
- [x] **B4.9 Cross-Posting / Sharing**: `share_to_group` command — share any `BytescapeItem` to another group (creates a `GroupPost` with `shared_by` set). Share to timeline or DM handled by existing syndication/chat mechanisms. ✅ *Sprint v12 — commit `c431990`.*
- [ ] **B4.10 Group Moderation**: Group owner can pin posts, remove content, and delegate moderator roles. Closed groups have a pending-member approval queue. Ban list prevents re-joining.

##### B4c. Forum UI
- [x] **B4.11 ForumScreen**: Old-style forum landing page with collapsible topic hierarchy. Each topic row shows expand/collapse toggle, icon, name, [Subscribe] button. Groups listed under their parent topic with member count and visibility badge. [+ Create Group] button at bottom. ✅ *Sprint v12 — `ForumScreen.tsx` (217 lines) + `ForumScreen.css` (293 lines) + `useGroupsData.ts` (417 lines), commit `c431990`.* ⚠️ **User-observed (2026-03-27)**: Forum tab is visible and navigable, but displays only hardcoded mock data from `useGroupsData.ts` (`USE_MOCK = true`). No `invoke()` calls to Rust backend — the 21 groups commands are unreachable from the UI. Sprint v13 frontend P1/P5 must wire real data.
- [x] **B4.12 GroupScreen**: Individual group view with banner, visibility badge, member count, Join/Leave button, three tabs (Posts, About, Members). Posts tab reuses FeedEntryCard components. "New Post" button for members. ✅ *Sprint v12 — `GroupScreen.tsx` (173 lines) + `GroupScreen.css` (291 lines), commit `c431990`.*
- [x] **B4.13 Group Creation Modal**: Form with name, slug (auto-generated), description, visibility radio, topic picker, rules, icon/banner upload. Markdown preview for description and rules. ✅ *Sprint v12 — `CreateGroupModal.tsx` (183 lines) + `CreateGroupModal.css` (217 lines), commit `c431990`.*
- [ ] **B4.14 Groups Feed Tab**: "Groups" tab on FeedScreen aggregating posts from subscribed topics + joined groups. Group badge on each card links to GroupScreen. ⚠️ *Sprint v12 — type/label/empty-state scaffolded but tab button not rendered in FeedScreen tab bar; `get_groups_feed` not wired; share-to-group UI and group badges on cards not built.* ⚠️ **User-observed (2026-03-27)**: Entire forums/groups UI is non-functional — mock data only, no content from backend. This is the top priority for sprint v13 frontend.
- [ ] **B4.14a Threadiverse Account Linking UI (Priority 1)**: Add explicit Lemmy/PieFed/mbin account linking surface with connection status and subscribed community counts.
- [ ] **B4.14b Subscribed Community Feed Population (Priority 1)**: Fill Groups tab and community timelines from linked Threadiverse subscriptions, not only local group records.
- [ ] **B4.14c Forum Browser Completion (Priority 1)**: Remove mock-default path and fully wire browse/search/join flows across local + federated threadiverse communities.

##### B4d. Location Features (geo-tagging, separate from group hierarchy)
- [ ] **B4.15 Geolocation Field on `BytescapeItem`**: Add optional `geo: Option<GeoPoint>` (lat/lng + approximate geohash) to the universal item schema. Inspired by [Habitat](https://github.com/carlnewton/habitat).
- [ ] **B4.16 Location Picker UI**: Map-based coordinate picker in the compose flow. Privacy-first: coarsen to ~1 km geohash by default. Requires `leaflet` or `maplibre-gl` npm package.
- [ ] **B4.17 "Pin to Map" Action**: Existing vault items can be retroactively geotagged via a context-menu action.

#### B5. Spatial Map View
- [ ] **B5.1 MapScreen**: New top-level screen rendering a Leaflet/Maplibre map with clustered `BytescapeItem` markers.
- [ ] **B5.2 Heatmap Layer**: Toggle overlay showing content density by geohash tile.
- [ ] **B5.3 "Around Me" Mode**: Uses device location (with permission) to center map and auto-load nearby groups + posts. Radius slider (500 m → 50 km).
- [ ] **B5.4 Map Embed in Group Feed**: Inline mini-map at the top of each group feed.

#### B6. Local Marketplace (Priority 3 — after Events)
- [ ] **B6.0 Federated Classifieds Adapter Selection**: Evaluate flohmarkt-compatible integration path (or closest ActivityPub marketplace schema), choose adapter contract, and map it into `BytescapeItem` + marketplace metadata fields.
- [ ] **B6.1 Marketplace Category**: Special group category type `ForSale` / `Wanted` with structured fields: price, condition, pickup location.
- [ ] **B6.2 Marketplace Browse View**: Grid layout with thumbnail, price badge, distance indicator.
- [ ] **B6.3 Listing Detail**: Full item view with media carousel, seller profile link, "Message Seller" button (routes to P2P chat).
- [ ] **B6.4 Sold/Expired State**: Seller marks listing as sold; item grays out in feed but remains in vault history.

#### B7. P2P Group Sync
- [ ] **B7.1 Gossip-Based Group Discovery**: Leverage `iroh-gossip` to propagate group metadata across peers in the same topic/group namespace.
- [ ] **B7.2 Iroh Doc Per Group**: Each group backed by an Iroh doc namespace for CRDT-based P2P replication of group posts among members.
- [ ] **B7.3 Federated Group Relay**: When AP federation is active (A2.7), bridge local Iroh group sync with federated `Announce` distribution to remote Lemmy/PieFed instances.
- [ ] **B7.4 Geohash Routing** *(optional, depends on B4d)*: Community Stations (Phase 5) index geo-tagged groups by geohash prefix for spatial queries.

#### B8. Events & Calendar (Priority 2 — after Threadiverse baseline)
- [ ] **B8.0 Fediverse Events Interop Baseline**: Implement remote event discovery/following + RSVP sync using ActivityPub Event objects (quokk.au-style workflow target).
- [ ] **B8.1 `Event` BytescapeType**: Add `Event` as a fourth variant to `BytescapeType` in `db.rs` with structured fields: `start_time`, `end_time`, `timezone`, `location`, `rsvp_status`, `rsvp_collection`.
- [ ] **B8.2 Event Creation UI**: Date/time picker, location picker, description, optional recurrence.
- [ ] **B8.3 Calendar View**: New lens/view rendering `Event`-type `BytescapeItem` entries in a calendar layout.
- [ ] **B8.4 Map Integration**: Events with `location` coordinates appear as pins on MapScreen.
- [ ] **B8.5 AP Event Federation** *(unlocked by Track A — A1.2)*: Emits `Invite(Event)` when syndicated via AP. RSVP Flow: Accept/Reject/Tentative. `Update(Event)` and `Delete(Event)` propagate via federation.

#### B9. Federated Features (unlocked by Track A)
- [ ] **B9.1 AP-Federated Group Threading** *(unlocked by Track A — A2.2)*: `ConversationContainer` record type with owner moderation (`Add`/`Remove` replies).
- [ ] **B9.2 Webrings & Forums**: `com.platform.webring.member` AT Protocol Lexicon, `publish_webring_membership` command, AppView Indexer subscribing to firehose, webring UI with prev/next navigation.
- [ ] **B9.3 WASM Web Portal** *(unlocked by Track A — A1.1 + hosting)*: Public profiles serve blurred preview to scrapers; full content via WebAssembly Iroh node in browser.

#### B10. Browser Chrome & Navigation 🌐
*Every Bytescape page is addressable by URL — whether served locally on desktop or mirrored on a relay. The app shell leans into a browser-within-a-browser aesthetic: omnibar, back/forward, reload.*

> **URL Scheme Design:** Locally, pages use path-based addresses like `byte://feed/following` or `byte://profile/@alice.bsky.social`. When a user mirrors content via a relay (Phase 5 Station or `bytescape.social`), the same paths resolve at `https://lovingisliving.bytescape.social/feed/following` (subdomain per user). The omnibar shows whichever form is canonical — `byte://` by default, the public HTTPS URL when the user's relay mirror is active. Peer profiles visited over P2P use `byte://peer/{nodeId}/profile`.

- [x] **B10.1 Internal URL Scheme**: Define and register internal URL addressing for all Bytescape screens. Mapping: `/feed`, `/feed/following`, `/feed/feeds/{feedUri}`, `/feed/hashtags/{tag}`, `/chat/bsky/{convoId}`, `/chat/p2p/{nodeId}`, `/vault`, `/vault/{blobHash}`, `/profile`, `/profile/@{handle}`, `/profile-builder`, `/import`, `/settings`, `/article/{itemId}`, `/map`. Create a `useLocation()` hook (Zustand) that exposes `currentUrl` and `navigate(url)`. All screen transitions go through this hook so the URL always reflects the visible page. *(useLocation.ts — resolveUrl/buildUrl + useLocationStore with syncFromNavStore bridge, 45 tests)*
- [x] **B10.2 Navigation History Stack**: Browser-style forward/backward navigation. `useNavigationHistory` Zustand store maintaining a stack of visited URLs with a cursor index. `goBack()`, `goForward()`, `canGoBack`, `canGoForward` exposed to the UI. Max depth ~50 entries. Each `navigate()` call pushes onto the stack. *(Integrated into useLocationStore — history array + cursor, back/forward with trim-on-branch, max 50 depth)*
- [x] **B10.3 Omnibar UI**: Evolve the existing `TopBar` search bar into a browser-style omnibar. Shows the current page URL (from B10.1 scheme) in a styled address bar. Editable — user can type a URL to navigate directly, or type text to search. Auto-completes known routes and recent URLs. Flanked by ◀ Back / ▶ Forward buttons. Shows a 🏠 local / 🌐 relay / 🔗 peer icon indicating content origin. The bar has the classic beveled-inset browser field look consistent with the GeoCities aesthetic. *(Omnibar.tsx \u2014 replaces TopBar search bar, wired to useLocationStore)*
- [ ] **B10.4 Reload / Refresh**: Reload button next to the omnibar triggers a full re-fetch of the current screen's data sources. Each screen exports a `refresh()` callback (or listens for a `byte://reload` event). Feed screens re-fetch timeline, vault re-queries blob list, profile re-fetches actor data, chat re-polls conversations. *(Frontend agent — Track B)*
- [ ] **B10.5 URL Deep Linking** *(unlocked by Track A — A1.1 + hosting)*: When `bytescape.social` is live, the internal URL scheme maps to public HTTP URLs. `byte://profile/@alice` → `https://alice.bytescape.social`. The omnibar shows the public HTTPS URL when the user's relay mirror is active. Clicking "Copy Link" copies the public URL. Incoming links from external browsers resolve via the WASM portal (B9.3) or redirect to the app via `byte://` protocol handler (registered via Tauri deep-link plugin). *(Cross-track — A + B)*
- [x] **B10.6 URL Bar for Peer Browsing**: When visiting a peer's profile (B3.1), the omnibar shows `byte://peer/{nodeId}/profile`. Users can type a peer's node ID or `did:key` into the omnibar to navigate directly to their profile. Integrates with the Peer Profile Browser — omnibar becomes the primary navigation surface for traversing the peer graph. *(ProfileBrowserScreen navigateTo/goHome sync to useLocationStore, Omnibar detects hex node IDs)*
- [x] **B10.6b Multi-Tab System**: Browser-style tab management with `NavStore` (Zustand) — `openTab`, `closeTab`, `switchTab`, `navigateInTab`, `updateTabLabel`. `TabBar` component renders horizontal tab strip with close buttons, active tab highlighting. All tabs render simultaneously with `display: none` on inactive tabs (preserves React state for instant switching, no re-fetch). Supports 13 screen types including WebView tabs with URL metadata. *(Commits: `b9a007a`, `6e4f4d1`, `ca8846c`)*
- [x] **B10.6c Feed Performance Infrastructure**: Multi-layer caching: `CachedResponse<T>` generic + `FeedCache` on AppState (timeline 30s TTL, saved feeds 5min TTL), `SHARED_CLIENT` LazyLock with connection pooling (replaced 12 `Client::new()` calls), vault `header_cache` on DbManager with write-invalidation. Frontend `useUnifiedFeed` hook has stale-while-revalidate + 45s auto-refresh for live tabs. *(Backend commit: `822223d`)*
- [x] **B10.6d HLS Video Fix**: Tiered A→B→C FFmpeg strategy: (A) stream copy with `+genpts+igndts`, (B) audio re-encode, (C) full re-encode as last resort. All strategies include `-analyzeduration 10M -probesize 10M`. Strict ffprobe validation (stderr-clean, video stream present, duration > 0.5s). Cache hit validation auto-reconverts old broken MP4s. *(Backend commits: `18783bb`, `f7f3dda`, `a24e11c`, `b017091`, `6be698b`)*
- [x] **B10.6e Export Vault Command**: `export_vault_data` Tauri command (183 lines, `commands/export.rs`). Exports vault items, contacts, messages as JSON in ZIP. Media inclusion optional. Registered in `lib.rs`. Frontend wired via save dialog. *(Backend commit: `77702d9`, Frontend commit: `aab39db`)*
- [ ] **B10.7 External Web Browsing (Desktop Only)**: On desktop, the content area uses a **secondary Tauri `Webview`** (created via `WebviewBuilder::new()` with **no IPC access**) that can load arbitrary `http://`/`https://` URLs. The React shell (omnibar, sidebar) stays in the primary webview and controls the content webview via Tauri commands (`webview.navigate(url)`, `webview.go_back()`, `webview.go_forward()`). Content webview navigation events bubble up to update the omnibar URL display and history stack (B10.2). When viewing a `byte://` internal route, the content webview is hidden and the React screen renders directly; when navigating to an external URL, the React screen is hidden and the content webview is shown. **iframe fallback**: For niche cases like embedded profile widgets or whitelisted embeds, sandboxed `<iframe>` elements remain available within React components (e.g., embedding a Bandcamp player or a peer's profile widget). **Mobile**: External links open via the platform's in-app browser (SFSafariViewController / Chrome Custom Tabs via `tauri-plugin-opener`) — mobile stays focused on the social platform experience, not general browsing. *(Frontend + Backend — Track B)* ⚠️ *Sprint v6 Update: Backend added explicit `"label": "main"` to `tauri.conf.json` + diagnostic logging in `browser_create` (`7b3acf8`). Frontend enabled in-app browser (`748d181`). Needs runtime verification — if URLs still don't load, terminal diagnostic output will pinpoint the failure.*
- [ ] **B10.8 Unified Search (Omnibar)**: The omnibar doubles as a federated search surface. When the user types text that isn't a URL or `byte://` route, it triggers a **tiered search** across multiple sources, prioritized in this order:
  1. **Bytescape Network** (default, highest priority): Search local vault items, contacts, P2P peers, and (when hosting is live) the Bytescape directory. Results include profiles, pages, articles, vault items.
  2. **Fediverse** (AT Protocol + ActivityPub): Search public content across all subscribed protocols — Bluesky actor search (`app.bsky.actor.searchActors`), AP WebFinger lookups, hashtag federation. Returns profiles, posts, communities.
  3. **Web** (lowest priority): Falls back to a configurable search engine (default: DuckDuckGo) for general web results. Results open in the content webview (B10.7 on desktop) or in-app browser (mobile).
  Results render in a unified dropdown below the omnibar, grouped by source with clear section headers (🏠 Bytescape · 🌐 Fediverse · 🔍 Web). **Filters**: User can prefix queries to constrain scope — `@linkinpark` (people only), `#rockmusic` (hashtags only), `site:bandcamp.com linkin park` (specific site via web search), or toggle filter chips: "Bytescape only", "Fediverse only", "Web only". **Example**: Searching "Linkin Park" → ① Linkin Park's Bytescape profile → ② Linkin Park fan page on Bytescape → ③ Linkin Park Bluesky/AP profiles → ④ linkinpark.com (web result). *(Cross-track — A + B + C)*
- [ ] **B10.9 Built-in Ad Blocker (Desktop)**: Bytescape is ad-free by philosophy — this extends to external web content viewed in the content webview (B10.7). Implement content filtering on the Rust side by intercepting the webview's resource requests (WebKitGTK `WebView::resource-load-started` / WebView2 `add_WebResourceRequested`) and blocking requests matching known ad/tracker domains. Ship a bundled filter list (EasyList subset or similar — curated for size). Block ad iframes, tracking pixels, and video pre-rolls where possible. **Scope**: Desktop only (mobile uses platform in-app browsers which have their own ad handling). **Research items**: Evaluate WebKitGTK vs WebView2 interception APIs for feasibility, determine filter list update mechanism (bundled vs. periodic fetch), assess performance impact of request-level filtering. *(Backend — Track B, research phase)*
- [ ] **B10.10 Privacy Shield (Desktop)**: Comprehensive anti-tracking for the content webview, layered on top of the ad blocker (B10.9). Bytescape protects user privacy even when browsing external sites:
  1. **Third-party cookie blocking**: Configure the webview cookie policy to reject all third-party cookies (WebKitGTK `WEBKIT_COOKIE_POLICY_ACCEPT_NO_THIRD_PARTY` / WebView2 equivalent). First-party cookies preserved so logins work.
  2. **Tracker filter list**: Extend B10.9 filter lists with EasyPrivacy or Disconnect.me tracker list — blocks known analytics endpoints (Google Analytics, Meta Pixel, etc.), tracking pixels (1×1 images with query-string IDs), and beacon requests.
  3. **Referrer stripping**: Set `Referrer-Policy: no-referrer` on the content webview so external sites can't see where the user came from.
  4. **URL hygiene**: Before navigating, strip known tracking parameters from URLs — `utm_source`, `utm_medium`, `utm_campaign`, `utm_content`, `utm_term`, `fbclid`, `gclid`, `mc_eid`, `igshid`, `twclid`. Implement as a URL-cleaning pass in the Rust navigate handler.
  5. **Fingerprint resistance** *(research)*: Investigate spoofing or randomizing canvas fingerprint, WebGL renderer strings, `AudioContext` output, and `navigator.hardwareConcurrency` in the content webview. This is cat-and-mouse territory — start with canvas noise injection via JS injection on page load. Evaluate impact on site functionality.
  6. **DNS-over-HTTPS** *(stretch)*: Route content webview DNS through a DoH resolver (Cloudflare `1.1.1.1` or NextDNS) to prevent ISP-level tracking. Requires system-level or webview-level DNS override — feasibility varies by platform.
  **Scope**: Desktop content webview only. Internal `byte://` screens don't load external resources, so they're inherently tracking-free. *(Backend — Track B, builds on B10.9)*

#### B11. Network & Interaction Polish
- [ ] **B11.1 Network State Feed**: `NetworkStateEntry` event type (profile updated, webring joined, import completed, group created). Feed injection with distinct visual treatment.
- [ ] **B11.2 Friend Zoom**: Per-connection closeness slider that filters feed by relationship strength.
- [ ] **B11.3 Haptics & Audio**: "Mechanical" (crisp clicks) and "Organic" (wood taps, paper) sound profiles via `tauri-plugin-haptics`.

---

### Track C — Rich Sharing Engine 📝
*Agent focus: ComposeBox enhancement, new content types, rich text processing, media pipeline. The goal is a full-featured posting system that rivals mainstream platforms for expressiveness while syndication targets remain Bluesky, AP, and local vault.*

#### C1. Rich Text & Facets
- [x] **C1.1 Rich Text Facet Parsing — Backend**: `richtext.rs` — `detect_facets()`, `parse_facets_for_bluesky()`, `parse_facets_local()` with UTF-8 byte offset calculation. 23 unit tests. Wired into `posting.rs` (publish_post_v2) and `syndicate.rs` (syndicate_vault_item) — facets auto-generated on Bluesky publish.
- [x] **C1.1b Rich Text Facet Rendering — Frontend**: `RichText` component renders facets as clickable @mentions, #hashtags, and hyperlinks in `FeedEntryCard` and thread replies. Facet TypeScript types added to `types/index.ts`. *(Commit: `38cf4c2`)*
- [x] **C1.2 Mention Autocomplete — Backend**: `search_mentions` Tauri command registered — searches local contacts by handle prefix, returns `MentionSuggestion { handle, did, avatar_url }`.
- [x] **C1.2b Mention Autocomplete — Frontend**: `AutocompleteDropdown` UI in ComposeBox triggered by `@` — calls `search_mentions`, inserts selected handle. *(Commit: `38cf4c2`)*
- [x] **C1.3 Hashtag Autocomplete — Backend**: `search_hashtags_autocomplete` Tauri command registered — searches followed hashtags by prefix.
- [x] **C1.3b Hashtag Autocomplete — Frontend**: Dropdown UI in ComposeBox triggered by `#` — calls `search_hashtags_autocomplete`, inserts selected tag. *(Commit: `38cf4c2`)*
- [x] **C1.4 Character Count & Limits**: Per-target live counter in ComposeBox. Bluesky: 300 graphemes (via `Intl.Segmenter`). AP: configurable per-server (default 500). Show which targets will truncate. *(Commit: `23c7bbe`. 121-line hook, 28 tests.)*

#### C2. Link & Embed System
- [x] **C2.1 Link Card Embeds**: URL detection in compose text → fetch Open Graph / Twitter Card metadata → render preview card. Emit `app.bsky.embed.external` for Bluesky, `attachment` with `Link` type for AP. *(Commits: `9123e0b`, `93fde71`. unfurl.rs 166 lines, LinkPreviewCard 144 lines.)*
- [ ] **C2.2 GIF Picker**: Integrate Tenor or Giphy API for searchable GIF selection. Embed as image attachment with `image/gif` MIME type.
- [ ] **C2.3 Emoji Picker**: Full Unicode emoji grid with search, skin tone selector, recently-used section. Insert into compose text as Unicode characters.
- [ ] **C2.4 Custom Emoji** *(unlocked by Track A — A1.2)*: AP servers expose custom emoji via actor metadata. Render `:shortcode:` syntax with remote images. Local custom emoji uploaded to vault.

#### C3. Rich Content Types
- [ ] **C3.1 Polls**: Poll creation UI in ComposeBox — multiple choice, single/multi-select, expiration timer. Use AP `Question` type for fediverse syndication (compatible with Threads/Mastodon poll UX). Bluesky: not syndicated until platform supports polls natively or hosting is live (then syndicate as link).
- [x] **C3.2 Long-Form Articles**: `ArticleEditor` component using **Tiptap** StarterKit with Placeholder. Full toolbar (Bold, Italic, H1–H3, Lists, Blockquote, Code Block, HR). Title field, word count, reading time estimate. Markdown import/export via `utils/markdown.ts`. `ArticleReader` component with scroll progress bar, sanitized HTML rendering. Article mode toggle in ComposeBox — switches between Status/Article `item_type`. Backend `publish_post_v2` accepts `item_type` and `title` overrides. Tiptap collaboration extensions installed for C6. 34 tests.
- [ ] **C3.3 `Event` Post Type**: Quick-create an event from ComposeBox (date/time/location fields). Creates a `BytescapeType::Event` item. *(Complements B8 — B8 builds the calendar view and full CRUD; C3.3 adds the compose shortcut.)*

#### C4. Media Pipeline
- [ ] **C4.1 Drag-and-Drop Media**: Drop images/videos directly onto ComposeBox. Currently only file picker dialog is supported.
- [ ] **C4.2 Video Upload**: Implement video blob uploading to Bluesky PDS (`app.bsky.embed.video`), AP servers (as `attachment`), and local vault. Thumbnail generation for preview.
- [ ] **C4.3 Multi-Image Layout**: Support 1–4 image grid layouts in feed cards. Aspect ratio detection for optimal tiling.
- [ ] **C4.4 External Source Upload**: Pull media from Google Drive, Dropbox, or personal cloud storage into ComposeBox attachments.
- [ ] **C4.5 Audio Attachments**: Record or upload audio clips. Stored as vault blobs, syndicated with `audio/*` MIME type. Inline playback in feed.

#### C5. Posting Flows
- [ ] **C5.1 "Post to Wall" UX**: Vault items get a "Syndicate" button → opens ComposeBox pre-populated with item content + media. Posting to wall does not duplicate items in the vault.
- [ ] **C5.2 Multi-Destination Publishing**: ComposeBox target selector (local / Bluesky / AP / all) already exists in UI. Wire up AP destination once Track A delivers A1.2. Unsupported content types gracefully skip networks that can't render them (no syndication until hosting provides link fallback).
- [ ] **C5.3 Background Syndication Job**: Rate-limited processing of `PendingSyndication` items. Retry logic with exponential backoff. Status dashboard in SettingsScreen.
- [ ] **C5.4 Scheduled Posts**: Compose now, publish later. `scheduled_at` field on `BytescapeItem`, background job checks and publishes at target time.
- [ ] **C5.5 Syndication Safety Controls**: Explicit rate limits and confirmation prompts to prevent spamming external networks with old/bulk posts.

#### C6. Collaborative Editing 🤝
*Real-time Google Docs-level co-editing for Articles. Built as an additive layer — zero changes to existing `BytescapeItem` pipeline. Uses [Yjs](https://yjs.dev/) CRDTs (per-character conflict-free merging) with Iroh as the P2P transport.*

> **Architecture:** Yjs Doc ←→ `y-tiptap` (frontend) ←→ `iroh-gossip` (broadcast) ←→ `iroh-blobs` (persist snapshots) ←→ redb `COLLAB_DOCS` table (local state). The `BytescapeItem.content` field is periodically snapshot-updated from the Yjs doc so non-collaborative views work with zero changes.

> **Why not Willow?** Willow uses last-writer-wins per Entry — concurrent edits silently overwrite each other. Yjs merges at the character level with causal ordering, which is what "real-time collaborative editing" actually requires.

- [x] **C6.1 CRDT Storage Layer** *(prerequisite: C3.2 ships with Tiptap)*: `yrs` crate in backend, `collab.rs` with Yjs doc CRUD + state vector management + update encoding. `COLLAB_DOCS` redb table. `collab_doc_id: Option<String>` on `BytescapeItem`. Tauri commands: `create_collab_doc`, `apply_collab_update`, `get_collab_state`, `snapshot_collab_to_item` (accepts `content: &str` — frontend renders via Tiptap, Rust stores CRDT state + snapshots). *(Backend: GAP-4 commit `9c60417` + Content: `16a9c69`)*
- [x] **C6.2 Frontend Yjs Integration**: `useCollabDoc` hook (216 lines) manages Y.Doc lifecycle, debounced persistence (300ms batched via `Y.mergeUpdates()`), and snapshot function. `ArticleEditor` enhanced with `collaborative`/`collabDocId`/`itemId` props + `@tiptap/extension-collaboration`. 18 tests. Delivered within C6.1 scope. *(Commit: `16a9c69`)*
- [ ] **C6.3 P2P Real-Time Sync via Gossip** *(prerequisite: working iroh-gossip from existing P2P chat)*: New gossip topic type `CollabUpdate` — Yjs update vectors broadcast to all peers with the doc open. Implement awareness protocol over gossip for cursor positions, selection highlights, and user presence indicators. Frontend shows colored cursors with peer names. **Disruption: adds a gossip topic variant, no breaking changes to existing chat gossip.**
- [ ] **C6.4 Offline & Async Merge**: When a peer reconnects after editing offline, exchange Yjs state vectors and compute minimal sync updates. Yjs handles conflict resolution automatically (no user-facing merge conflicts). Persist pending updates in redb for crash recovery.
- [ ] **C6.5 Station Relay for Always-On Collaboration** *(unlocked by Phase 5 — Station Protocol)*: Community Station acts as Yjs awareness relay + document update cache. Peer A edits → gossip update → Station buffers → Peer B comes online → Station forwards. Enables async collaboration without simultaneous presence. **This is what delivers true Google Docs parity.**
- [ ] **C6.6 Access Control & Permissions**: Per-document permission model — Owner (full control), Editor (read/write), Viewer (read-only). Permissions stored in Iroh doc metadata, enforced in `collab.rs` before applying updates. Invite flow via DID-based sharing links.

---

### Phase 4 Convergence — Identity & Hosting
*These items require all three tracks to be substantially complete. They sit at the end of Phase 4. Server hosting is now fully scoped in Phase 4.5.*

#### Identity Consolidation & Recovery
*Identity linking is the critical foundation. Must be solid before building recovery flows on top.*

- [x] **Umbrella DID Model** *(Sprint v8)*: `master_did` (did:key:z6Mk... from Iroh Ed25519 keypair) is the universal root identity. Platform accounts (Bluesky `did:plc:`, Mastodon `acct:`, AP actor URLs) are formally linked children stored as `Vec<LinkedAccount>` in the encrypted keychain. Content ownership uses `master_did` for local content, platform-native identifiers for external content. See `identity-architecture-audit.md`.
- [ ] **2FA / Email Recovery**: Replace the paste-a-JSON-bundle flow with a user-friendly recovery method — email-based one-time code, TOTP authenticator app, or SMS fallback. The escrow bundle is stored server-side keyed by email; user proves ownership to retrieve it. *(Requires Phase 4.5 server infrastructure.)*
- [ ] **Multi-Device Identity Sync**: Same identity across phone + desktop via Iroh doc replication of the identity keychain. Requires secure key exchange protocol (QR pairing or one-time code). *(Requires Phase 4.5 Iroh relay.)*

> **🖥️ Hosting → Phase 4.5 (Server Foundation)**
>
> Server hosting has been expanded from the original "lightweight relay" concept into a full unified server deployment at `bytescape.social`. See **Phase 4.5** below for the complete server foundation scope: AT Protocol PDS, ActivityPub instance, Iroh relay, Sync Bridge, identity resolver, and Docker Compose packaging. The full architecture is documented in `.github/agents/prompts/systems-dual-engine-architecture-2026-03-25.md`.

---
