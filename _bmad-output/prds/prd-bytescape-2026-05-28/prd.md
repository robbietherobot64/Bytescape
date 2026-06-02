---
title: Bytescape
created: 2026-05-28
updated: 2026-05-28
status: final
---

# PRD: Bytescape

## 0. Document Purpose

This PRD defines the full product scope for Bytescape, a federated social network. It is written for the PM, stakeholders, and downstream workflow owners (architecture, UX, sprint planning). The document uses Glossary-anchored vocabulary (§3); all terms are defined once and used consistently throughout. Features are grouped with globally numbered Functional Requirements (FR-1 through FR-43) for stable cross-referencing by epics and stories.

Existing inputs that informed this PRD: the ARCHITECTURE.md at project root, the /docs documentation suite, ROADMAP.md, and the Decentralized Social Media Architecture Research document (hybrid P2P/federated feasibility analysis). Those documents are the source of truth for current implementation details and Phase 2 vision; this PRD captures product intent.

## 1. Vision

**Bytescape is a federated social network where imported digital history becomes part of your living presence on the web.** It unifies content from across the Social Web into a single feed you control — and gives you tools to reclaim what big tech platforms hold hostage: your data, your identity, and your connections. No engagement-driven algorithms, just your own subscriptions, your friends, and your communities.

### The problem

Social media is fragmented and predatory. People's histories — posts, photos, conversations, connections — are locked inside platforms that treat them as captive assets. When someone leaves Facebook or X, they leave behind years of their digital life. Meanwhile, fediverse alternatives exist but are fragmented: Mastodon for microblogging, Lemmy for forums, Mobilizon for events, each requiring separate accounts with no unified experience. Even within the fediverse, migrating your posts between Mastodon instances isn't possible, and finding a Bluesky PDS that isn't bsky.social is nearly impossible. Data lock-in is everywhere.

### The opportunity

Since late 2024, searches for "Facebook alternatives" have exploded. People want out, but no single platform offers what they need: a place that preserves their history, reconnects them with scattered friends, and gives them real control over their feeds. The fediverse has the infrastructure but not the UX. Bluesky has the reach but not the data liberation.

### What Bytescape does

Bytescape fills that gap. It's a single account that:

- **Imports your history** — RSS feeds based on GDPR exports from walled garden platforms, cross-platform content, and data imports all flow into a unified timeline
- **Unifies the fediverse** — follow and interact with people across Bluesky, Mastodon, Lemmy, Pixelfed, PeerTube, Mobilizon, and more from one place — comment, react, and reshare natively
- **Restores your identity** — your profile lives at a permanent URL (`bytescape.social/@username`), anchored by a `did:web` DID that links your identities across platforms; no single host owns your social graph
- **Encrypts your conversations** — end-to-end encrypted DMs via a Matrix-compatible chat layer, a feature still rare across the fediverse
- **Extends beyond microblogging** — events with RSVP, a marketplace (Exchange), forums, and a media vault

When it's ready, a fediverse user sees Bytescape as the "unified inbox" the fediverse has been waiting for. A big tech refugee sees it as the off-ramp that doesn't require burning their past.

### Phase 2 vision

The current web-hosted architecture is Phase 1. Phase 2 envisions a local-first hybrid: an Iroh-based P2P data layer where your device holds the authoritative copy of your data and posts, with the server acting as an always-on replica that bridges to the wider fediverse. This "Hyper-Federated" model — P2P for storage, federated protocols for discovery — eliminates the dependency on any single host while maintaining the usability expectations of modern social media.

## 2. Target User

### 2.1 Jobs To Be Done

**Fediverse Power User**
- "I want to follow people across Mastodon, Bluesky, and Lemmy without juggling three accounts and three apps"
- "I want events, forums, and marketplace features without joining yet another standalone instance"
- "I want my identity to be mine — not controlled by whichever instance admin happens to host me"
- "I want to leave my current Mastodon instance without losing my posts — Mastodon can't migrate them, and finding an alternative PDS for Bluesky is nearly impossible"

**Big Tech Refugee**
- "I want to leave Facebook/Instagram/X but I don't want to lose years of my history"
- "I want to find where my friends went after they scattered across Bluesky and Mastodon"
- "I want a feed that shows me what I subscribed to, not what an algorithm thinks will keep me scrolling"

**Both share:**
- "I want encrypted private messages that the platform can't read"
- "I want to interact (comment, like, reshare) with people on other instances as if we're on the same platform"

### 2.2 Non-Users (v1)
- Instance administrators looking for self-hosting software (Bytescape is open source, but we're not optimizing the product experience for self-hosters in Phase 1)
- Users who only want a single-platform experience (e.g., pure Mastodon microblogging with no cross-platform features)

*Note: Users who prefer algorithmic discovery are not excluded — Bytescape offers a discover feed and popular/trending sorting from federated platforms. The distinction is that algorithms are opt-in, not forced: you choose your subscriptions, your friends, your communities, and optionally augment with discovery.*

### 2.3 Key User Journeys

**UJ-1. Marcus finally leaves Facebook.**
Marcus has been on Facebook for 15 years. He signs up for Bytescape, links his Mastodon account, connects his Bluesky handle via OAuth, finds 12 mutual friends already across both platforms, and imports his RSS-subscribed channels. His years of posts and photos — preserved through GDPR data exports — flow into his Bytescape timeline as living history, not a dead archive. Within an hour his feed shows content from all three — no algorithm, just people and topics he chose.

**UJ-2. Aisha unifies her fediverse presence.**
Aisha runs accounts on three Mastodon instances, a Lemmy community, and a Pixelfed gallery. She links all of them to Bytescape, sees every follow across every platform in one sidebar, and can comment on a Lemmy thread or a Mastodon post from the same interface. Her years of fediverse history — posts, replies, photos — are unified and preserved in one timeline under her canonical `@aisha@bytescape.social` identity, safe from instance shutdowns or migration failures.

**UJ-3. Dani discovers events, forums, and a marketplace — all in one place.**
Dani wants to find a local event this weekend, sell a used bike, and catch up on a forum thread about urban gardening — but those live on Mobilizon, a classifieds site, and a Lemmy community she hasn't joined. On Bytescape, she browses upcoming events with RSVP, posts a listing in the Exchange, and replies to the forum thread — all from her single `@dani@bytescape.social` account. No new signups, no separate apps, one identity for everything.

## 3. Glossary

- **Bytescape** — The federated social network product described in this PRD.
- **Account** — A local Bytescape user record (UUID, credentials, profile fields). Distinct from a Linked Account.
- **Linked Account** — An external platform credential (Bluesky, Mastodon, Lemmy, etc.) bound to a Bytescape Account. Enables importing content from that platform and performing actions *as* that external identity. Additive — not required for basic federation interaction.
- **Actor** — An ActivityPub actor identity (`@username@bytescape.social`), backed by an Ed25519 keypair and a `did:web` DID. Every Account has exactly one Actor. This is the user's first-class fediverse identity — capable of following, liking, commenting, and posting without a Linked Account.
- **DID** — Decentralized Identifier. Bytescape uses `did:web` to anchor user identity to a domain-verifiable keypair, decoupling identity from hosting.
- **Feed** — The aggregated, chronologically ordered stream of posts from all subscribed sources (linked accounts, ActivityPub follows, RSS, subscriptions).
- **Subscription** — A user-chosen content source: a followed user/hashtag/feed on a linked platform, an RSS URL, a Lemmy community, or an ActivityPub follow. Displayed in the Category Sidebar.
- **Post** — A unit of content (microblog, article, event) from any source, normalized into a common structure for feed display.
- **Reaction** — A user's interaction with a Post: like, emoji, reshare, or boost. Sent under the user's Bytescape Actor identity via ActivityPub. When a Linked Account exists for the post's source platform, the Reaction is additionally forwarded *as* that linked identity.
- **Widget** — A configurable UI block on a user's Profile (banner, avatar, about, stats, posts, friends, wall, etc.). Arranged on a drag-and-drop grid with per-widget theming.
- **Profile** — A user's public-facing page at `bytescape.social/@username`, composed of Widgets on a grid layout, plus profile fields (bio, avatar, interests, etc.).
- **Event** — A calendar item (from Mobilizon, ActivityPub inbox, or user-created) with RSVP (going/maybe/not going), comments, and reactions.
- **Exchange** — The marketplace feature. Users create Listings (offer/want) with categories, tags, pricing, and images. In-app messaging between buyer and seller.
- **Forum** — Threaded discussion spaces organized into Communities (analogous to Lemmy communities or Reddit subreddits). Topics and nested Replies.
- **Vault** — Media storage for uploaded photos, videos, and files. Gallery view with lightbox and metadata.
- **Chat** — Private messaging via a Matrix-compatible C-S API layer. Supports E2EE and bridges to Bluesky DMs.
- **Circle** — A user-defined group of followers/friends used for post visibility. Enables "Close Friends," "Coworkers," etc. Posts can target specific circles.
- **PDS** — Personal Data Server. In Phase 1, the Bytescape server acts as the PDS. In Phase 2, the user's device (via Iroh P2P) holds the authoritative data and the server becomes an always-on replica and federation bridge. *See Open Question 1 regarding AT Protocol PDS operation.*
- **Iroh** — The P2P data substrate planned for Phase 2. Append-only logs with sparse replication, replacing the Phase 1 server-side PostgreSQL storage for local-first operation.
- **Phase 1** — The current web-hosted architecture: Rust/axum server + PostgreSQL + React SPA, with ActivityPub federation and multi-platform linking.
- **Phase 2** — The planned local-first hybrid architecture: Iroh P2P data layer + federated bridge, where the user's device is authoritative and the server is a replica.

## 4. Features

### 4.1 Identity & Authentication

**Description:** Every Bytescape user gets a first-class fediverse identity at signup — an Ed25519 keypair, a `did:web` DID, and an ActivityPub actor. No linked accounts required to exist on the network. OAuth providers (Bluesky, Mastodon, Google) speed onboarding but are never the identity anchor. Realizes UJ-1, UJ-2.

#### FR-1: Account Registration

A visitor can create a Bytescape account with email + password. Upon creation, the system generates an Ed25519 keypair, creates a `did:web` DID document, and provisions an ActivityPub actor at `@{username}@bytescape.social`.

**Consequences:**
- Registration returns a JWT access token (short-lived) and a refresh token
- The DID document resolves at `/.well-known/webfinger?resource=acct:{username}@bytescape.social`
- The actor document resolves at `https://bytescape.social/@{username}`
- Duplicate username or email returns 409 with clear error
- Bot-resistant registration mechanism (see OQ 4)

**Out of Scope:** Invitation codes (planned for beta phases, see 6.2).

#### FR-1b: OAuth-Only Registration

A visitor can create an account using only an OAuth provider (Bluesky, Mastodon, Google) without providing an email or password. The system generates a Bytescape identity (keypair, DID, actor) and links the provider.

**Consequences:**
- OAuth-only accounts have no password; login is always via the OAuth provider
- Email can be added later in account settings for recovery and password login
- Bot-resistant registration required (see OQ 4)

#### FR-2: OAuth Login

A returning user can log in using an OAuth provider (Bluesky, Mastodon, Google) or email + password. On OAuth login, the system returns a JWT access token and refresh token.

**Consequences:**
- OAuth callback succeeds within 5 seconds
- First-time OAuth login returns `is_new_user: true`
- Returning OAuth login returns `is_new_user: false`
- OAuth failure (expired token, revoked access) shows a clear error, never a blank screen

#### FR-3: Session Management

An authenticated user can maintain a session across browser refreshes. Access tokens are short-lived; refresh tokens handle renewal without requiring re-login.

**Consequences:**
- Access token is stored in memory; refresh token in localStorage
- Expired access tokens are transparently refreshed via the refresh token
- Account deletion invalidates all tokens for the user

#### FR-4: Account Deletion

An authenticated user can permanently delete their account. Deletion cascades: removes user, actor, posts, follows, followers, linked accounts, subscriptions, wall posts, events, RSVPs, reactions, media, and delivery queue entries.

**Consequences:**
- Deletion is irreversible — no undo, no 30-day grace period
- All federated followers receive an `Undo(Follow)` activity via the delivery queue
- Actor URL returns 410 Gone after propagation
- Linked accounts are unlinked before deletion so external platform sessions are not affected

**Out of Scope:** Grace period or undo window (see 6.2 for data export before deletion).

### 4.2 Federation

**Description:** The ActivityPub layer makes every Bytescape account a first-class fediverse citizen. `@username@bytescape.social` can follow remote actors, receive followers, post, comment, like, and reshare — all without a linked account on any other platform. Federation is the spine of the product. Realizes UJ-2.

#### FR-5: ActivityPub Actor Resolution

Remote fediverse instances and users can discover a Bytescape actor via WebFinger and retrieve the actor's JSON-LD profile at `https://bytescape.social/@{username}`.

**Consequences:**
- WebFinger returns `acct:{username}@bytescape.social` with links to the actor and DID
- Actor document includes `inbox`, `outbox`, `following`, `followers` URLs, Ed25519 public key, and `alsoKnownAs`
- Actor document is valid ActivityPub JSON-LD with `application/activity+json` content type

#### FR-6: Inbox Processing

A Bytescape actor can receive ActivityPub activities at `POST /@{username}/inbox`. Supported activity types: `Follow`, `Undo(Follow)`, `Create` (Note, Article, Event), `Like`, `Announce`, `Delete`.

**Consequences:**
- Incoming `Follow` is processed per account lock status (auto-accept for unlocked, pending for locked)
- Incoming `Create` stores the object as a post in the local feed
- Incoming `Like`/`Announce` increments reaction/boost counts on the referenced post
- Incoming `Delete` removes the referenced object if the actor matches the original author
- Activities with invalid HTTP Signatures are rejected with 401
- Delivery failures are retried with exponential backoff (max 5 retries)

#### FR-7: Outbox & Content Distribution

A Bytescape actor can publish activities via their outbox at `GET /@{username}/outbox`. Posts, likes, follows, and announces are delivered to all followers' inboxes.

**Consequences:**
- Outbox returns a valid `OrderedCollection` with pagination (`next`, `prev`)
- New posts from Bytescape users are delivered to all followers' inboxes within 60 seconds
- Delivery queue processes pending activities with exponential backoff (max 5 retries)
- Failed deliveries after max retries are logged and marked `failed`

#### FR-8: Follow & Be Followed

A Bytescape user can follow any ActivityPub actor by URL or handle. Remote actors can follow a Bytescape user. Follows and unfollows propagate via ActivityPub.

**Consequences:**
- Following a remote actor sends a `Follow` activity to their inbox
- Acceptance creates a subscription in the Category Sidebar under "Follows"
- Remote followers appear in the user's followers list at `/@{username}/followers`
- Unfollowing sends an `Undo(Follow)` activity
- Mutual follows are detected and displayed as "friends"

#### FR-8b: Locked Accounts and Follow Approval

A user can set their account to "locked," requiring manual approval of follow requests. Incoming `Follow` activities are held as pending until the user accepts or rejects.

**Consequences:**
- Locked accounts show a lock icon on their profile
- Pending follow requests appear in a notification area
- Accepting sends an `Accept` activity; rejecting sends a `Reject` activity
- Default for new accounts is unlocked (auto-accept)

### 4.3 Account Linking

**Description:** Linked accounts connect a user's existing presence on Bluesky, Mastodon, Lemmy, and other platforms to their Bytescape identity. This imports their follows, content, and enables acting *as* that external identity. Platform detection is automatic. Realizes UJ-1, UJ-2.

#### FR-9: Bluesky Account Linking

An authenticated user can link a Bluesky account via OAuth with DPoP or via app password (Bearer token). The system imports the user's follows and saved feeds as subscriptions, and fetches their Bluesky profile.

**Consequences:**
- OAuth flow presents the AT Protocol consent screen; on approval, tokens are stored securely
- App password flow authenticates via `com.atproto.server.createSession`; session token stored
- Follows are imported as subscriptions with source `bluesky`
- Profile stats (followers, following, posts) are stored and displayed
- Unlinking removes the linked account and cleans up imported subscriptions

**Out of Scope:** Bluesky account migration via PDS (see 6.2 and OQ 1). DPoP key rotation.

#### FR-10: Mastodon Account Linking

An authenticated user can link a Mastodon account via OAuth. The system detects the instance, registers an OAuth application, and imports the user's follows and hashtags.

**Consequences:**
- Instance URL is validated before OAuth redirect
- OAuth callback exchanges code for access token; token stored securely
- Follows imported as subscriptions with source `mastodon`
- Hashtags imported as subscriptions with source `hashtag`
- Unlinking removes subscriptions and cleans up

#### FR-11: Lemmy Account Linking

An authenticated user can link a Lemmy account via JWT credential login. The system imports the user's subscribed communities as subscriptions.

**Consequences:**
- Login via `POST /api/v3/user/login` with instance URL, username, and password
- Communities imported as subscriptions with source `lemmy`
- Unlinking removes community subscriptions

#### FR-12: Platform Detection

When a user enters a Fediverse instance URL, the system detects the platform type (Mastodon, Pixelfed, Lemmy, PeerTube, PieFed, Friendica, Akkoma, Pleroma) via `/.well-known/nodeinfo`.

**Consequences:**
- Detection completes within 3 seconds
- Unsupported platforms (PieFed — no app registration API) return a clear error message
- Supported platforms route to the appropriate linking flow (OAuth or credential)

### 4.4 Feed Aggregation

**Description:** The unified feed pulls content from all linked accounts, ActivityPub follows, RSS subscriptions, and interest-based sources into a single chronological stream. No engagement algorithm — you see what you subscribed to. Realizes UJ-1, UJ-2, UJ-3.

#### FR-13: Unified Feed

An authenticated user can view a unified feed aggregating content from all linked accounts, ActivityPub follows, RSS subscriptions, and interest sources, sorted chronologically (newest first).

**Consequences:**
- Feed loads within 2 seconds on standard connections
- Pagination via cursor — no duplicate posts across pages
- Each post displays: author (handle, display name, avatar, platform indicator), content, media, reactions, comment count, timestamp, source platform
- Posts are deduplicated across sources (same content from Bluesky and Mastodon shown once)

#### FR-14: Platform-Specific Feeds

An authenticated user can filter the feed to a single platform (Bluesky, Mastodon, Lemmy) or source type (RSS, interests, hashtags).

**Consequences:**
- Filter options appear in the Category Sidebar under appropriate headings
- Switching filters preserves scroll position for the previously viewed feed
- Empty state shown per filter with a prompt to link that account or subscribe

#### FR-15: Discovery Feed

An authenticated user can browse a discovery feed showing trending and popular content from across linked platforms and the fediverse.

**Consequences:**
- Discovery aggregates popular posts from all linked platforms' "trending" or "explore" endpoints
- Content is clearly labeled as "discovered" vs. "from your subscriptions"
- User can subscribe directly from discovery content (follow the author, add the hashtag)

#### FR-16: Interest-Based Subscriptions

An authenticated user can select interests from 10 categories (55 total) and have the system bootstrap subscriptions to relevant Bluesky feeds, Mastodon hashtags, and Lemmy communities.

**Consequences:**
- Interest picker is shown on first login and accessible via the gear icon in the feed sidebar
- Selecting interests triggers `POST /api/subscriptions/bootstrap` which creates subscriptions across linked platforms
- Interests are shown as chips that can be toggled or deleted

### 4.5 Profiles & Widgets

**Description:** Every user gets a customizable profile page at `bytescape.social/@username` with a drag-and-drop widget grid, retro theme options, and per-widget customization. The profile aggregates linked data from across platforms. Realizes UJ-2.

#### FR-17: Profile Viewing

Any user (authenticated or not) can view a public profile at `bytescape.social/@{username}`. The profile displays widgets arranged by the profile owner, themed according to their chosen theme.

**Consequences:**
- Profile loads within 2 seconds
- Unauthenticated visitors see the full public profile
- Profile owner sees an Edit toolbar to enter edit mode
- 404 returned for non-existent usernames

#### FR-18: Widget Grid

A profile owner can arrange widgets on a 20-column grid with drag-and-drop. Widgets stay exactly where placed (no auto-compaction, no collision shifting).

**Consequences:**
- 12+ widget types available: Banner, AvatarName, About, Stats, Posts, Friends, Following, Wall, MusicPlayer, PhotoGallery, CustomLinks, Navigation, Status
- New widgets are placed at the next available vertical position
- Layout is saved per-user and persists across sessions
- Mobile: grid collapses to single column below 900px viewport width

#### FR-19: Profile Themes

A profile owner can select from preset themes (Terminal, GeoCities 1999, XP Aero) or customize individual widget themes (background color, text color, font, padding, shadow, border radius).

**Consequences:**
- Theme selection applies instantly and persists
- Custom widget themes override the preset theme for that widget only
- Widget theme editor provides a color picker, font selector, and numeric inputs for spacing/border radius

#### FR-20: Profile Linked-Data Aggregation

A profile automatically aggregates data from linked accounts: Bluesky following/followers become the Friends/Following sidebar, Mastodon posts appear in the profile feed, linked account stats appear in the Stats widget.

**Consequences:**
- Mutual follows are detected and shown as "friends" with bidirectional indicators
- Profile feed (`/api/profile/{username}/feed`) merges local posts, Bluesky posts, and Mastodon posts, deduplicated and sorted by date
- Source/date filters on the profile feed actually filter content (currently broken — see Known Issues)

### 4.6 Events

**Description:** Users can discover, create, and interact with events from Mobilizon, ActivityPub, and local creation. RSVP, comment, react, and add images. Realizes UJ-3.

#### FR-21: Event Discovery

An authenticated user can browse upcoming events aggregated from Mobilizon instances and ActivityPub inbox, filterable by status, date, location, and search query.

**Consequences:**
- Events display: name, date/time (in local timezone), location (name + address), source indicator, RSVP status
- Discover endpoint fetches events from configured Mobilizon instances and caches descriptions
- Date filters work correctly (events sort by start time ascending)

#### FR-22: Event Creation

An authenticated user can create a local event with name, description, start/end time, location (name, address, coordinates), and image upload.

**Consequences:**
- Created events appear in the user's feed and the discover endpoint
- Image upload stores in S3/local filesystem and returns a URL
- Events are created with `source=local` and visible to all users

#### FR-23: Event RSVP and Reactions

An authenticated user can RSVP to events (going/maybe/not going), leave emoji reactions, and post comments on events.

**Consequences:**
- RSVP status is shown on the event card and in the right panel RSVP list
- Multiple emoji reactions per event; clicking the same emoji toggles it off
- Comments are threaded and support deletion by the comment author
- RSVP and reaction counts update in real time

### 4.7 Forums

**Description:** Threaded discussion communities analogous to Lemmy communities or Reddit subreddits. Users create communities, post topics, and reply in threaded conversations. Realizes UJ-3.

#### FR-24: Community Browsing

An authenticated user can browse and search forum communities, and view topics within a community sorted by recent activity.

**Consequences:**
- Communities are listed with name, description, and post count
- Topics display: title, author, reply count, view count, pinned status
- Topics can be sorted by recent, pinned, or most replies

#### FR-25: Topic Creation and Replies

An authenticated user can create a topic in a community with a title, content (with optional HTML rendering), and tags. Other users can reply in threaded conversations.

**Consequences:**
- New topics appear at the top of the community topic list
- Replies support threading (parent_reply_id for nested replies)
- Topic authors can pin and lock their topics
- Topic and reply counts update correctly on the community listing

### 4.8 Exchange (Marketplace)

**Description:** A marketplace where users can list items for sale or trade, browse listings by category and location, and communicate with buyers/sellers via in-app messaging. Realizes UJ-3.

#### FR-26: Listing Creation

An authenticated user can create a listing with title, description, type (offer or want), category, price (optional), location (optional), tags, and up to 5 images.

**Consequences:**
- Listings default to `active` status
- Category must be from a predefined list
- Images are uploaded via multipart form and stored in S3/local filesystem
- Listing appears in the Exchange immediately after creation

**Out of Scope:** Auction-style bidding; shipping/payment integration.

#### FR-27: Listing Discovery

An authenticated user can browse listings filtered by category, listing type (offer/want), search query, status, and location proximity.

**Consequences:**
- Listings display: title, price, location, category tag, thumbnail, and author
- Location filtering supports radius-based search (e.g., "within 50 miles") when coordinates are available, and text-based location matching otherwise
- Search matches against title, description, and tags
- Sold listings are visible but marked

#### FR-28: Exchange Messaging

An authenticated user can send a message to a listing's author and participate in a threaded conversation about that listing.

**Consequences:**
- Messages are scoped to a listing — one conversation per listing per buyer/seller pair
- Unread message indicator on the listing
- Message content supports plain text only

**Out of Scope:** File/image attachments in messages; real-time push notifications for new messages.

#### FR-29: Offer Acceptance

An authenticated user can accept an offer on their listing, marking it as `sold`.

**Consequences:**
- Accepted listing transitions to `sold` status
- Both parties are notified of the acceptance
- Listings can only be accepted by the listing owner

**Out of Scope:** Payment processing; escrow; dispute resolution.

### 4.9 Chat & Messaging

**Description:** Private messaging through a Matrix-compatible chat layer with E2EE. Also bridges Bluesky DMs for users with a linked Bluesky account. Realizes UJ-3.

#### FR-30: Matrix-Compatible Chat

An authenticated user can send and receive private messages through a Matrix-compatible client-server API built into Bytescape.

**Consequences:**
- Users can create DM rooms (1:1 conversations) with other Bytescape users
- Messages are stored in the `matrix_events` table and synced via `GET /_matrix/{v}/sync`
- Room membership is tracked in `matrix_room_members`
- The `/.well-known/matrix/client` endpoint enables discovery

**Out of Scope:** Multi-user group chat rooms. Strategically important — Matrix natively supports them, and inviting non-Bytescape users to a group room could double as a platform invitation — but deferred past launch (see 6.2).

#### FR-31: Bluesky DM Bridge

An authenticated user with a linked Bluesky account can view and send Bluesky DMs from the Chat tab in Bytescape.

**Consequences:**
- Conversations are synced from Bluesky via `chat.bsky.conversation.*` APIs
- Messages sent from Bytescape appear in the recipient's Bluesky DMs
- A 5-minute background sync task keeps conversations up to date
- Unlinked Bluesky users see only Bytescape-native Matrix conversations

**Out of Scope:** Mastodon DM bridging; cross-protocol message bridging (a Matrix DM doesn't appear in Mastodon).

#### FR-32: Conversation List and History

An authenticated user can view their conversation list, open a conversation, and scroll through message history.

**Consequences:**
- Conversations display: recipient name/avatar, last message preview, unread indicator
- Message history supports pagination (cursor-based)
- Messages display: sender avatar, content, timestamp, read status

**Out of Scope:** Read receipts; typing indicators; message reactions (see 6.2 for v2).

### 4.10 Post Composer & Cross-Posting

**Description:** Write a post once, publish it to Bytescape and optionally cross-post to Bluesky and/or Mastodon simultaneously. The composer supports rich content: text, media, links, mood/status, mentions, and location tags. Realizes UJ-1, UJ-2.

#### FR-33: Post Composer

An authenticated user can compose a post with text content, media attachments, a link URL, visibility setting (public, followers, friends, specific people), mood/status, mention tags, and location tag.

**Consequences:**
- Composer opens via a floating action button in the feed header
- Media uploads support images and video up to 100MB per file
- Visibility levels:
  - **Public** — visible to all, delivered to followers' inboxes and discoverable
  - **Followers-only** — visible only to approved followers, delivered via ActivityPub `bto`/`cc` fields
  - **Friends** — visible only to mutual follows, delivered via ActivityPub `bto` field
  - **Specific people** — visible only to named individuals, delivered via ActivityPub `bto` field
- Mood/status appears as a prefix on the post (e.g., "Feeling excited — Just arrived in Portland!")
- Mention tags (`@username`) link to Bytescape profiles or federated actors
- Location tags add a place name to the post
- Empty posts (no content, no media, no link) are rejected

**Out of Scope:** GIFs/stickers; live video posts; mention notifications (posting works, notifications are separate).

#### FR-33b: Rich Post Content (v2 roadmap)

The following are planned for post-launch enhancements to the composer, captured here for planning awareness:

- **GIFs and sticker overlays** — integrated search or upload
- **Live video posts** — stream live video to followers
- **Polls** — multi-option polls with configurable duration
- **Content warnings / spoiler text** — collapsible warning before revealing content
- **Scheduled posts** — compose now, publish later

#### FR-34: Cross-Posting

An authenticated user with linked accounts can select one or more platforms (Bluesky, Mastodon) to cross-post to alongside the Bytescape post.

**Consequences:**
- Cross-posting creates the post on each selected platform via the linked account's API
- The response includes per-platform results (success/failure with error messages)
- A post that fails on one platform still succeeds on Bytescape and other selected platforms
- Cross-posted content includes media where the platform supports it

#### FR-35: Quote Posts and Reshares

An authenticated user can reshare or quote-post content from any source in the feed.

**Consequences:**
- Reshare (boost/repost) creates a `repost` record on Bluesky or `reblog` on Mastodon
- Quote post opens the composer with the original post embedded
- Reshare count is displayed on the original post
- Optimistic UI updates immediately; rollback on failure

### 4.11 Reactions & Engagement

**Description:** Emoji reactions, likes, and boosts on any post or event. Reactions are sent under the user's Bytescape Actor identity (or forwarded as a linked identity when applicable). Realizes UJ-2.

#### FR-36: Emoji Reactions

An authenticated user can add an emoji reaction to any post or event, and toggle it off by clicking the same emoji again.

**Consequences:**
- Reaction counts are displayed per-emoji on the post card
- The user's current reaction is highlighted
- Clicking a different emoji adds the new reaction and removes the old one (single-reaction mode)
- Reactions are stored in the `reactions` table with emoji and metadata

#### FR-37: Likes and Boosts

An authenticated user can like or boost a post. Likes and boosts are forwarded to the originating platform when a Linked Account or ActivityPub delivery path exists.

**Consequences:**
- Bluesky likes use `com.atproto.repo.createRecord` with the post's AT URI
- Mastodon likes use `POST /api/v1/statuses/{id}/favourite`
- ActivityPub likes send a `Like` activity to the original author's inbox
- Boost/reshare sends `Announce` (ActivityPub) or `repost` (Bluesky) or `reblog` (Mastodon)
- Likes and boosts on Bytescape-native content increment counters and deliver to followers' inboxes

### 4.12 Import & Data Liberation

**Description:** RSS subscriptions and data imports bring a user's existing digital history into Bytescape. This is the data liberation promise in action — your past doesn't vanish when you leave, and it becomes part of your living feed, not a dead archive. Realizes UJ-1.

#### FR-38: RSS Feed Subscriptions

An authenticated user can subscribe to RSS feed URLs. The system polls all subscribed feeds every 5 minutes and caches new items.

**Consequences:**
- RSS items appear in the feed with source `rss`, title, content, link, and feed title
- Subscriptions appear in the Category Sidebar under "RSS Feeds"
- Users can toggle and delete subscriptions
- Feed items older than 30 days are pruned from cache

#### FR-39: Data Import from Walled Garden Platforms

An authenticated user can import data from GDPR exports of walled garden platforms, transforming locked-down history into living feed content. Imported data doesn't just sit in a dead archive — it becomes part of the user's active Bytescape presence.

**Consequences:**
- ZIP upload is processed server-side; posts are extracted and stored with `source='import'`
- An import session tracks progress (total posts, imported count, media count, errors)
- Imported posts appear in the user's profile feed with their original timestamps
- Duplicates are detected and skipped (by content hash or source URL)
- Imported post history generates an internal feed that behaves like RSS — subscribe to your own imported history, share it with followers, surface it in discovery
- Linked accounts auto-subscribe to relevant RSS feeds (e.g., linking a Google account subscribes to YouTube channel RSS feeds automatically)
- Import transforms dead data into live data — your Instagram archive becomes a browsable, sharable timeline, not a ZIP file in a drawer

**Out of Scope:** Direct API-based import from Facebook/Twitter/Instagram (they don't offer write APIs); import of social graph from GDPR exports (typically anonymized); automatic ongoing sync with walled garden accounts (one-time import, not a live feed).

### 4.13 Vault (Media Gallery)

**Description:** Upload, store, browse, and manage photos, videos, and files. Gallery view with lightbox, metadata, and delete control.

#### FR-40: Media Upload and Storage

An authenticated user can upload images, videos, and files to their personal vault.

**Consequences:**
- Media is stored in S3 or local filesystem with configurable backend
- Upload endpoint accepts multipart form data; file size limit configurable (default 100MB)
- Thumbnails are generated for images and videos
- Media metadata (file size, mime type, dimensions, upload date) is stored in the `media` table

#### FR-41: Media Gallery and Lightbox

An authenticated user can browse their uploaded media in a grid gallery and click any item to view it full-screen in a lightbox.

**Consequences:**
- Gallery displays: thumbnail, filename, upload date, file size
- Lightbox shows: full-resolution image/video with navigation (prev/next)
- Delete button removes media from gallery and storage

**Out of Scope:** Album organization; sharing individual media items outside of posts.

### 4.14 Search

**Description:** Search across people, posts, hashtags, and events from all linked platforms and local content.

#### FR-42: Federated Search

An authenticated user can search for people, posts, hashtags, and events across all linked platforms (Bluesky, Mastodon) and local Bytescape content.

**Consequences:**
- Search endpoint queries Bluesky `app.bsky.actor.search` and Mastodon `/api/v2/search` in parallel
- Results are deduplicated and displayed with platform indicators
- Local content (posts, events, users) is searched alongside federated results
- Search returns within 3 seconds for standard queries

**Out of Scope:** Full-text search across all ActivityPub-fed content (limited to linked platforms); real-time search indexing.

### 4.15 Privacy & Circles

**Description:** Users control their privacy from day one. Locked accounts, post visibility levels, and named circles give granular control over who sees what. This is core to the data sovereignty mission — you control your data, and that includes who can see it.

#### FR-43: Privacy Circles

A user can create named circles of people (e.g., "Close Friends", "Coworkers") and set post visibility to a specific circle.

**Consequences:**
- Circles are user-defined lists of followers
- A post with circle visibility is only delivered to members of that circle via ActivityPub (`bto`/`cc` fields)
- Circle-only posts are not visible on the public profile or outbox to non-members
- Users can belong to multiple circles
- Circle membership is managed from the profile/followers page

## 5. Non-Goals (Explicit)

- **Self-hosting as a product** — Bytescape is open source. Anyone can fork, self-host, or run their own instance. But we are not building installers, deployment wizards, or self-hosting documentation as a first-class product in Phase 1. Our focus is running bytescape.social as a hosted service. Community-led self-hosting is welcome and unblocked.
- **Algorithmic feed as default** — Discovery exists as an opt-in feature. The default feed is chronological and subscription-based. We are not building a TikTok-style engagement machine.
- **Crypto or token economy** — No cryptocurrency, token, or blockchain component.
- **Advertising platform** — No ad network, no promoted posts, no algorithmic boosting for pay.
- **Enterprise SSO** — No LDAP, SAML, or enterprise identity integration.

## 6. MVP Scope

### 6.1 In Scope

- Account registration (email + password, OAuth-only), refresh token sessions
- Native ActivityPub federation (follow, be followed, post, comment, like, reshare as `@user@bytescape.social`)
- Locked accounts with follow approval
- Privacy circles and post visibility (public, followers, friends, specific people)
- Account linking (Bluesky, Mastodon, Lemmy) with content import and cross-posting
- Unified feed from all linked platforms + ActivityPub follows + RSS
- Discovery feed (opt-in)
- Interest-based subscription bootstrapping
- Profile with drag-and-drop widget grid, 3 themes, per-widget customization
- Linked-data aggregation across platforms (friends, following, feed)
- Events (discover, create, RSVP, comment, react)
- Forums (communities, topics, threaded replies)
- Exchange marketplace (listings, messaging, location, accept offer)
- Chat (1:1 Matrix-compatible DMs with E2EE, Bluesky DM bridge)
- Post composer with text, media, links, visibility, mood/status, mentions, location
- Cross-posting to Bluesky and Mastodon
- Emoji reactions, likes, boosts — forwarded under native actor + linked identity
- RSS subscriptions with auto-polling
- Data import from walled garden platforms (GDPR exports) with auto-subscription to derived feeds
- Media vault with gallery and lightbox
- Search across local + linked platform content
- Bot-resistant registration mechanism

### 6.2 Out of Scope for MVP

| Item | Reason | Revisit |
|------|--------|---------|
| Invitation codes | Not needed for initial open launch; may add for beta phases | v2 or closed beta |
| AT Protocol PDS operation | Enables Bluesky full migration; significant scope. Linked accounts suffice for now. Revisit when network effect warrants true migration | Post-launch, demand-driven |
| Multi-user group chat rooms | Matrix supports natively; inviting non-users doubles as platform invitation | v2, high priority |
| GIFs and stickers | Rich media search integration needed | v2 |
| Live video posts | Requires streaming infrastructure | v3+ |
| Polls | Common fediverse feature; straightforward but not launch-critical | v2 |
| Content warnings / spoiler text | Important for fediverse culture but not blocking | v2 |
| Scheduled posts | Nice-to-have for content creators | v2 |
| Real-time collaborative editing | Worth integrating eventually, not a priority up front | v3+ |
| Data export (GDPR compliance) | Must offer before public launch | Pre-public-launch requirement |
| Password reset / account recovery | Security-critical; must exist before public launch | Pre-public-launch requirement |
| Notification system | Real-time or push notifications for mentions, follows, messages | v2, high priority |
| Mobile native app | Responsive web first; native app is a significant separate effort | Phase 2 |
| Iroh P2P data layer | Phase 2 architecture shift | Phase 2 |
| Federation with PieFed | No app registration API; needs token-based approach | v2 |
| Self-hosting installer/docs | Code is open source; anyone can self-host. Not a product priority in Phase 1 | Community-led |

## 7. Success Metrics

**Primary**
- **SM-1**: Federation health — `@user@bytescape.social` can successfully follow, be followed by, and two-way interact (comment, like, reshare) with at least 3 distinct ActivityPub implementations (Mastodon, Lemmy, Pixelfed). Validates FR-5, FR-6, FR-7, FR-8, FR-36, FR-37.
- **SM-2**: Account linking rate — ≥60% of new users link at least one external account within their first session. Validates FR-9, FR-10, FR-11.
- **SM-3**: Return rate — ≥30% of registered users return within 7 days of first login. Validates the unified feed value proposition.

**Secondary**
- **SM-4**: Feed latency — Unified feed loads in ≤2 seconds on standard connections. Validates FR-13.
- **SM-5**: Profile customization — ≥40% of users customize their profile (change theme, add widgets, or edit layout) within 14 days. Validates FR-18, FR-19.
- **SM-6**: Cross-platform posting — ≥20% of posts are cross-posted to at least one external platform. Validates FR-34.
- **SM-7**: Import completion — ≥70% of users who start a data import complete it successfully. Validates FR-39.

**Counter-metrics (do not optimize)**
- **SM-C1**: Time on feed — do not optimize for session length. A healthy user gets what they need and leaves; an engaged user is not a retained-by-algorithms user.
- **SM-C2**: Content volume — do not optimize for posts per user. Quality over quantity; incentivizing posting incentivizes noise.

## 8. Open Questions

1. **Should Bytescape operate as a full AT Protocol PDS in Phase 1?** Deferred to a later feature when we have determined user demand and accumulated enough network effect for true migration to be worthwhile. Linked accounts suffice for now.

2. ~~**Should Bytescape allow OAuth-only registration?**~~ **Resolved:** Yes. OAuth-only registration is in scope. Email can be added later. Bot-resistant registration is the real challenge (see OQ 4).

3. ~~**How should imported data become "live"?**~~ **Resolved:** After parsing a GDPR archive, the system auto-subscribes the user to RSS feeds derived from their imported accounts (e.g., YouTube channel subscriptions → RSS feeds, Instagram follows → subscription entries). Import populates the timeline, not a dead archive.

4. **How do we make registration bot-proof while keeping it accessible?** Email passcode verification is the baseline. Options to explore: CAPTCHA, proof-of-humanity (BrightID, etc.), invite codes as a secondary barrier, rate limiting by IP. This is a design decision that needs research before launch.

5. **What is the path from Phase 1 (hosted) to Phase 2 (local-first P2P)?** The Iroh migration is a major architecture shift. Needs deep planning — when, how, what data migrates, what breaks.

## 9. Assumptions Index

- **[A1]** All accounts can be created via email+password or OAuth-only. OAuth-only accounts can add email later.
- **[A2]** Sessions use refresh token rotation, not 30-day JWTs. Users stay logged in; refresh tokens handle renewal; access tokens are short-lived.
- **[A3]** Locked accounts with follow approval are in MVP scope. Users control their privacy from day one.
- **[A4]** HTTP Signatures use Ed25519 keys; RSA is not supported.
- **[A5]** Bluesky linking uses both OAuth (DPoP) and app password (Bearer) flows. OAuth is preferred; app passwords are a fallback.
- **[A6]** PieFed detection works but linking does not (no app registration API).
- **[A7]** Feed content from linked platforms is fetched on demand, not pre-cached. Performance depends on external API responsiveness.
- **[A8]** Profile filters (source, date range) must actually filter — currently broken (Known Issue).
- **[A9]** Event descriptions are fetched from Mobilizon via GraphQL; failures fall back to cached `content_html`.
- **[A10]** Matrix chat is a custom C-S API implementation, not a full Matrix homeserver. E2EE is implemented via `matrix-js-sdk` on the client side.
- **[A11]** Mood/status, mentions, and location tagging are in MVP scope. GIFs, stickers, polls, live video, and scheduled posts are v2+.
- **[A12]** Import transforms dead data into live data. Imported posts generate subscribable feeds. Linked accounts auto-subscribe to relevant RSS feeds (e.g., YouTube channels).
- **[A13]** Data export (GDPR compliance) and password reset must exist before public launch but are not blocking for beta.
- **[A14]** Success metrics assume a minimum viable user base of 50 registered users for statistical meaning.
- **[A15]** Self-hosting is not blocked. The code is open source. We're just not optimizing the product experience for self-hosters in Phase 1.
- **[A16]** Post visibility supports four levels: public, followers-only, friends, and specific people (circles). Privacy is a core product value, not a deferred feature.