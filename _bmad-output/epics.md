---
stepsCompleted: [1, 2, 3, 4]
inputDocuments:
  - _bmad-output/prds/prd-bytescape-2026-05-28/prd.md
  - _bmad-output/architecture.md
---

# Bytescape - Epic Breakdown

## Overview

This document provides the complete epic and story breakdown for Bytescape, decomposing the requirements from the PRD, Architecture decisions, and existing implementation into implementable stories.

## Requirements Inventory

### Functional Requirements

**4.1 Identity & Authentication:**
- FR-1: Account Registration — email + password signup generates Ed25519 keypair, DID, and ActivityPub actor
- FR-1b: OAuth-Only Registration — signup via Bluesky, Mastodon, or Google without email/password
- FR-2: OAuth Login — login via OAuth provider or email+password, returns JWT + refresh token
- FR-3: Session Management — short-lived access tokens with silent refresh token rotation
- FR-4: Account Deletion — permanent cascade deletion with federated Undo(Follow) delivery

**4.2 Federation:**
- FR-5: ActivityPub Actor Resolution — WebFinger + JSON-LD actor document
- FR-6: Inbox Processing — Follow, Undo, Create, Like, Announce, Delete activities
- FR-7: Outbox & Content Distribution — OrderedCollection outbox + inbox delivery queue
- FR-8: Follow & Be Followed — bidirectional ActivityPub following with mutual friend detection
- FR-8b: Locked Accounts and Follow Approval — manual approval of follow requests

**4.3 Account Linking:**
- FR-9: Bluesky Account Linking — OAuth + app password, follow import, profile stats
- FR-10: Mastodon Account Linking — OAuth, follow + hashtag import
- FR-11: Lemmy Account Linking — JWT credential login, community import
- FR-12: Platform Detection — nodeinfo-based automatic platform identification

**4.4 Feed Aggregation:**
- FR-13: Unified Feed — aggregated chronological feed from all sources with deduplication
- FR-14: Platform-Specific Feeds — filter by single platform or source type
- FR-15: Discovery Feed — opt-in trending/popular content from across platforms
- FR-16: Interest-Based Subscriptions — 55 interests across 10 categories, bootstrapped subscriptions

**4.5 Profiles & Widgets:**
- FR-17: Profile Viewing — public profile at bytescape.social/@username with theme and widgets
- FR-18: Widget Grid — 20-column drag-and-drop grid with 12+ widget types, mobile single column
- FR-19: Profile Themes — 3 presets (Terminal, GeoCities 1999, XP Aero) + per-widget customization
- FR-20: Profile Linked-Data Aggregation — merged friends, follows, feed from linked accounts

**4.6 Events:**
- FR-21: Event Discovery — browse events from Mobilizon + ActivityPub, filterable by date/location
- FR-22: Event Creation — create local events with name, dates, location, image upload
- FR-23: Event RSVP and Reactions — RSVP (going/maybe/not), emoji reactions, threaded comments

**4.7 Forums:**
- FR-24: Community Browsing — browse/search communities, topics sorted by activity
- FR-25: Topic Creation and Replies — create topics with tags, threaded nested replies, pin/lock

**4.8 Exchange (Marketplace):**
- FR-26: Listing Creation — offer/want with category, price, location, tags, images
- FR-27: Listing Discovery — browse by category, type, location proximity, search
- FR-28: Exchange Messaging — per-listing threaded buyer/seller conversation
- FR-29: Offer Acceptance — mark listing as sold, notify both parties

**4.9 Chat & Messaging:**
- FR-30: Matrix-Compatible Chat — 1:1 DMs via Matrix C-S API with room management
- FR-31: Bluesky DM Bridge — sync and send Bluesky DMs from Chat tab
- FR-32: Conversation List and History — conversation list, message history, unread indicators

**4.10 Post Composer & Cross-Posting:**
- FR-33: Post Composer — text, media, links, visibility (4 levels), mood, mentions, location
- FR-33b: Rich Post Content — v2: GIFs, stickers, polls, live video, scheduled posts, spoiler text
- FR-34: Cross-Posting — publish to Bluesky and/or Mastodon alongside Bytescape post
- FR-35: Quote Posts and Reshares — boost/repost with optimistic UI

**4.11 Reactions & Engagement:**
- FR-36: Emoji Reactions — single-emoji toggle on any post with count display
- FR-37: Likes and Boosts — forwarded to Bluesky, Mastodon, or ActivityPub as applicable

**4.12 Import & Data Liberation:**
- FR-38: RSS Feed Subscriptions — subscribe to RSS URLs, auto-poll every 5 min, cache items
- FR-39: Data Import from Walled Garden Platforms — GDPR ZIP upload, parse, store as feed with auto-subscription

**4.13 Vault (Media Gallery):**
- FR-40: Media Upload and Storage — upload images/video/files to S3 with thumbnails
- FR-41: Media Gallery and Lightbox — grid gallery with full-screen navigation

**4.14 Search:**
- FR-42: Federated Search — search people, posts, hashtags across Bluesky, Mastodon, and local

**4.15 Privacy & Circles:**
- FR-43: Privacy Circles — create named circles, post to circle with bto/cc delivery

### NonFunctional Requirements

- NFR-1: OAuth callback completes within 5 seconds (FR-2)
- NFR-2: Platform detection completes within 3 seconds (FR-12)
- NFR-3: Feed loads within 2 seconds on standard connections (FR-13)
- NFR-4: Profile loads within 2 seconds (FR-17)
- NFR-5: Search returns within 3 seconds (FR-42)
- NFR-6: Posts delivered to all followers' inboxes within 60 seconds (FR-7)
- NFR-7: No algorithmic feed as default — chronological, subscription-based
- NFR-8: Bot-resistant registration mechanism

### Additional Requirements

- **Architecture pattern:** Modular monolith — single Rust/axum binary + PostgreSQL. No microservices.
- **Auth:** Refresh token rotation (short-lived 15-min JWTs + DB-backed refresh tokens). No Redis.
- **Security:** HTTP Signatures via Ed25519. DPoP for AT Protocol OAuth. bto/cc for ActivityPub visibility.
- **Background processing:** All in-process Tokio tasks: delivery queue, RSS sync, Bluesky DM sync, platform polling. Postgres-backed queue.
- **Media storage:** S3-compatible backend. MinIO for local development.
- **FEP alignment:** Privacy circles extend FEP-db0e/FEP-0391/FEP-7502. Exchange implements FEP-0837.
- **Already built:** Auth system (refresh tokens), OAuth integrations (Bluesky/Mastodon/Lemmy), ActivityPub federation (inbox/outbox/following), subscriptions + RSS polling, feed aggregation, media vault, Matrix C-S API, widget grid, events, forums, exchange, chat, profiles, composer, reactions.

### UX Design Requirements

No UX Design document exists. UX requirements are captured within FR acceptance criteria.

### FR Coverage Map

| FR | Epic | Description |
|----|------|-------------|
| FR-1 | Epic 1 | Email+password registration with keypair, DID, actor |
| FR-1b | Epic 1 | OAuth-only registration (Bluesky, Mastodon, Google) |
| FR-2 | Epic 1 | OAuth + email login with JWT + refresh token |
| FR-3 | Epic 1 | Session management — refresh token rotation |
| FR-4 | Epic 1 | Account deletion with cascade + federated Undo |
| FR-5 | Epic 3 | ActivityPub actor resolution (WebFinger, JSON-LD) |
| FR-6 | Epic 3 | Inbox processing (Follow, Create, Like, Announce, Delete) |
| FR-7 | Epic 3 | Outbox + content distribution to followers |
| FR-8 | Epic 3 | Follow/be followed with mutual friend detection |
| FR-8b | Epic 3 | Locked accounts + follow request approval |
| FR-9 | Epic 2 | Bluesky account linking (OAuth + app password) |
| FR-10 | Epic 2 | Mastodon account linking (OAuth + follow/hashtag import) |
| FR-11 | Epic 2 | Lemmy account linking (JWT credential login) |
| FR-12 | Epic 2 | Platform detection via nodeinfo |
| FR-13 | Epic 4 | Unified chronological feed from all sources |
| FR-14 | Epic 4 | Platform-specific feed filters |
| FR-15 | Epic 4 | Opt-in discovery feed |
| FR-16 | Epic 4 | Interest-based subscription bootstrapping |
| FR-17 | Epic 5 | Public profile page at /@username |
| FR-18 | Epic 5 | Widget grid (drag-drop, 12+ types, mobile responsive) |
| FR-19 | Epic 5 | Profile themes (Terminal, GeoCities, XP Aero) + per-widget |
| FR-20 | Epic 5 | Profile linked-data aggregation (friends, feed, stats) |
| FR-21 | Epic 7 | Event discovery (Mobilizon + ActivityPub) |
| FR-22 | Epic 7 | Event creation with media upload |
| FR-23 | Epic 7 | Event RSVP, reactions, and comments |
| FR-24 | Epic 7 | Forum community browsing and search |
| FR-25 | Epic 7 | Forum topic creation + threaded replies |
| FR-26 | Epic 7 | Exchange listing creation (offer/want, images, tags) |
| FR-27 | Epic 7 | Exchange listing discovery + location filtering |
| FR-28 | Epic 7 | Exchange buyer/seller messaging |
| FR-29 | Epic 7 | Exchange offer acceptance |
| FR-30 | Epic 8 | Matrix-compatible 1:1 DMs |
| FR-31 | Epic 8 | Bluesky DM bridge (sync + send) |
| FR-32 | Epic 8 | Conversation list + message history |
| FR-33 | Epic 6 | Post composer (text, media, visibility, mood, mentions, location) |
| FR-34 | Epic 6 | Cross-posting to Bluesky and Mastodon |
| FR-35 | Epic 6 | Quote posts and reshares with optimistic UI |
| FR-36 | Epic 6 | Emoji reactions with toggle |
| FR-37 | Epic 6 | Likes and boosts forwarded to originating platforms |
| FR-38 | Epic 2 | RSS feed subscriptions with auto-polling |
| FR-39 | Epic 2 | GDPR data import from walled garden platforms |
| FR-40 | Epic 8 | Media upload to S3-backed vault |
| FR-41 | Epic 8 | Media gallery + lightbox viewer |
| FR-42 | Epic 8 | Federated search across Bluesky, Mastodon, and local |
| FR-43 | Epic 3 | Privacy circles with named groups + circle-only posting |

## Epic List

### Epic 1: Onboarding & Account Management
Users can register, log in, manage sessions with refresh tokens, and delete their account. Bot-resistant registration ensures quality signups.
**FRs covered:** FR-1, FR-1b, FR-2, FR-3, FR-4

#### Story 1.0: Research Bot-Proof Registration Methods

As the product owner,
I want to evaluate anti-bot registration approaches,
So that we can choose the best method before public launch.

**Acceptance Criteria:**

**Given** the need for bot-proof registration
**When** research is complete
**Then** a recommendation document covers: email passcodes, CAPTCHA (reCAPTCHA/hCaptcha/mCaptcha), proof-of-humanity (BrightID, Gitcoin Passport), invite codes, IP rate limiting, and behavioral analysis
**And** each method is evaluated on user friction, implementation effort, open-source compatibility, privacy impact, and effectiveness against targeted attacks
**And** the recommendation includes a phased approach

**Outcome:** Decision document resolving PRD Open Question 4

#### Story 1.1: Email Verification on Registration

As a new user,
I want to verify my email before my account is activated,
So that casual bots and throwaway signups are filtered out.

**Acceptance Criteria:**

**Given** I submit a signup form with email and password
**When** the server processes it
**Then** a 6-digit verification code is emailed to the provided address
**And** my account is created in a pending state (not yet activated)

**Given** I receive the verification code
**When** I enter it correctly
**Then** my account is activated (keypair, DID, actor created) and I receive JWT + refresh tokens

**Given** I enter the wrong code 5 times
**When** I attempt a 6th time
**Then** the code is invalidated and I'm told to request a new one

**Given** 10 signup attempts from the same IP within 5 minutes
**When** I attempt an 11th
**Then** I receive a 429 Too Many Requests response

#### Story 1.2: OAuth-Only Registration Flow

As a new user,
I want to sign up using only my Bluesky, Mastodon, or Google account,
So that I don't need to create a new password.

**Acceptance Criteria:**

**Given** I select "Continue with Bluesky" on the signup screen
**When** I complete the OAuth flow
**Then** my account is created with the linked provider and I'm logged in with valid tokens

**Given** I select "Continue with Mastodon" on the signup screen
**When** I enter my instance URL and complete OAuth
**Then** my account is created and linked

**Given** I sign up via OAuth-only
**When** I visit account settings
**Then** I see an option to add an email for recovery

**Given** an unauthenticated user starts an OAuth flow
**When** the callback hits the server
**Then** rate limiting applies the same anti-abuse rules as email signup

#### Story 1.3: OAuth Login Stabilization

As a returning user,
I want to log in via OAuth without errors or blank screens,
So that I can access my account reliably.

**Acceptance Criteria:**

**Given** I click "Continue with Bluesky" on the login page
**When** I complete the OAuth flow
**Then** I'm redirected to my feed within 5 seconds with valid JWT + refresh tokens

**Given** my Bluesky OAuth token has expired
**When** I attempt login
**Then** I see a clear error message, never a blank screen

**Given** I click "Continue with Mastodon" on the login page
**When** I enter an invalid instance URL
**Then** I see a validation error before any redirect occurs

**Given** I access any OAuth endpoint without being logged in
**When** the server processes the request
**Then** I receive a clear 401 with a descriptive error message

#### Story 1.4: Account Deletion Verification

As a user who wants to leave,
I want to permanently delete my account with confirmation,
So that I know exactly what will be lost before committing.

**Acceptance Criteria:**

**Given** I'm logged in and navigate to account deletion
**When** I view the page
**Then** I see a confirmation dialog listing what will be deleted (posts, follows, media, linked accounts, subscriptions)

**Given** I confirm deletion
**When** the process completes
**Then** my actor URL returns 410 Gone
**And** all my data is cascade-deleted from the database

**Given** a remote follower refreshes my actor
**When** they fetch my actor document
**Then** they see an Undo(Follow) activity or deleted indicator

**Given** anyone visits my deleted profile URL
**When** they request the page
**Then** they receive a 410 Gone status

### Epic 2: Account Linking & Data Import
Users can link external accounts (Bluesky, Mastodon, Lemmy), import their history from walled garden platforms via GDPR exports, and subscribe to RSS feeds. Platform detection is automatic.
**FRs covered:** FR-9, FR-10, FR-11, FR-12, FR-38, FR-39

#### Story 2.1: GDPR Data Archive Import

As a big tech refugee,
I want to upload my GDPR data export ZIP so that my history becomes part of my Bytescape feed, not a dead archive.

**Acceptance Criteria:**

**Given** I'm logged in and navigate to the import screen
**When** I upload a GDPR ZIP file
**Then** an import session is created tracking total posts, imported count, and errors

**Given** an import session is processing
**When** posts are extracted from the archive
**Then** they are stored with `source='import'` and their original timestamps

**Given** imported posts are stored
**When** I view my profile feed
**Then** I see them in chronological order alongside my other content

**Given** duplicate posts exist in the archive
**When** import processes them
**Then** they are detected by content hash and skipped

**Given** I link a Google account
**When** the linking completes
**Then** YouTube channel RSS feeds from my subscriptions are auto-subscribed

#### Story 2.2: Bluesky One-Click Import

As a user linking Bluesky,
I want my follows, saved feeds, and recent posts imported automatically,
So that my Bytescape feed reflects my Bluesky presence immediately.

**Acceptance Criteria:**

**Given** I link my Bluesky account via OAuth
**When** authorization completes
**Then** my follows are imported as subscriptions with source `bluesky`
**And** my saved feeds are imported under "Feeds"
**And** my profile stats (followers, following, posts) are stored and displayed

**Given** I've linked Bluesky
**When** I view my feed
**Then** posts from followed Bluesky accounts appear within the unified feed

**Given** I unlink my Bluesky account
**When** unlinking completes
**Then** all Bluesky-imported subscriptions and feeds are cleaned up

#### Story 2.3: Mastodon & Lemmy Import Consistency Fixes

As a user linking Mastodon or Lemmy,
I want hashtags, communities, username display, and stats to import correctly,
So that my linked account data is accurate and complete.

**Acceptance Criteria:**

**Given** I link a Mastodon account via OAuth
**When** the callback completes with a valid JWT
**Then** follows import as subscriptions with source `mastodon`
**And** hashtags import as subscriptions with source `hashtag`
**And** no foreign key constraint error occurs (temp UUID bug resolved)

**Given** I link a Lemmy account via credentials
**When** login succeeds
**Then** subscribed communities import with source `lemmy`
**And** my username displays as my actual Lemmy username, not `@unknown@`
**And** profile stats show accurate post/comment counts

**Given** I unlink any account
**When** the unlink completes
**Then** subscriptions from that account are removed
**And** a success notification toast confirms the unlink

### Epic 3: Federation & Social Graph
Users are first-class fediverse citizens. They follow and are followed by remote actors, their posts are delivered to followers, and they control visibility through locked accounts and privacy circles.
**FRs covered:** FR-5, FR-6, FR-7, FR-8, FR-8b, FR-43

#### Story 3.1: Locked Accounts with Follow Approval

As a user concerned about privacy,
I want to lock my account and manually approve follow requests,
So that only people I trust can see my content and follow me.

**Acceptance Criteria:**

**Given** I'm logged in and navigate to privacy settings
**When** I toggle "Locked Account" on
**Then** my profile displays a lock icon
**And** new follow requests are held in a pending state

**Given** someone sends me a follow request on a locked account
**When** the ActivityPub inbox receives the `Follow` activity
**Then** the request appears in my pending follow notifications

**Given** I review a pending follow request
**When** I click "Accept"
**Then** an `Accept` activity is sent to the requester's inbox
**And** they appear in my followers list

**Given** I review a pending follow request
**When** I click "Reject"
**Then** a `Reject` activity is sent to the requester's inbox

**Given** my account is unlocked (default)
**When** someone follows me
**Then** the follow is auto-accepted without requiring my approval

#### Story 3.2: Privacy Circles — Create and Manage

As a user who wants granular control,
I want to create named circles of followers and manage their membership,
So that I can share different content with different groups.

**Acceptance Criteria:**

**Given** I'm logged in and navigate to my circles
**When** I create a new circle named "Close Friends"
**Then** the circle is saved and appears in my circle list

**Given** I have a circle
**When** I add followers to it from my followers list
**Then** those followers are members of the circle

**Given** I have followers in a circle
**When** I remove one from the circle
**Then** they are no longer a member and won't see future circle-only posts

**Given** I have a circle
**When** I delete it
**Then** any posts that were only visible to that circle become invisible to former members

**Given** I'm a member of someone else's circle
**When** they remove me
**Then** I can no longer see posts that were shared to that circle only

#### Story 3.3: Privacy Circles — Circle-Only Posting

As a user,
I want to set a post's visibility to a specific circle,
So that only those trusted people can see it.

**Acceptance Criteria:**

**Given** I'm composing a post
**When** I select the "Close Friends" circle as the visibility
**Then** the post is delivered only to members of that circle via ActivityPub `bto`/`cc` fields

**Given** I'm a circle member
**When** a circle-only post is published
**Then** I can see it in my feed

**Given** I'm NOT a circle member
**When** a circle-only post is published
**Then** it does not appear in my feed or on the author's public outbox

**Given** a circle-only post exists
**When** the circle is deleted
**Then** the post's visibility reverts to "followers only"

### Epic 4: Unified Feed & Discovery
Users browse a unified chronological feed from all linked sources with platform-specific filtering, optional discovery, and interest-based subscription bootstrapping.
**FRs covered:** FR-13, FR-14, FR-15, FR-16

#### Story 4.1: Feed Filter Fixes

As a user browsing my feed,
I want platform and source filters to actually filter content,
So that I can isolate Bluesky posts, Lemmy posts, or specific sources.

**Acceptance Criteria:**

**Given** I have posts from Bluesky, Mastodon, and Lemmy in my feed
**When** I select "Bluesky" in the platform filter
**Then** only Bluesky posts are displayed

**Given** I select a date range filter on my profile feed
**When** I apply the filter
**Then** only posts within that date range are shown

**Given** I select a source filter (e.g., "hashtag")
**When** I apply the filter
**Then** only posts from that source type are displayed

**Given** I clear all filters
**When** the feed reloads
**Then** all posts from all sources are displayed

#### Story 4.2: Discovery Feed Polish

As a user wanting to discover new content,
I want to browse trending and popular posts from across the fediverse,
So that I can find new people and communities to follow.

**Acceptance Criteria:**

**Given** I'm logged in
**When** I navigate to the Discovery tab
**Then** I see trending/popular content from linked platforms' explore/trending endpoints

**Given** I see a discovery post
**When** I view it in my feed
**Then** it is clearly labeled as "discovered" to distinguish from subscription content

**Given** I find content I like in Discovery
**When** I click "Subscribe"
**Then** the author or hashtag is added to my subscriptions

### Epic 5: Profiles & Self-Expression
Users customize their public profile page with a drag-and-drop widget grid, retro themes, per-widget styling, and aggregated data from linked accounts.
**FRs covered:** FR-17, FR-18, FR-19, FR-20

#### Story 5.1: Profile Save & Upload Fixes

As a user editing my profile,
I want avatar uploads, interest saving, and wall posts to work without black screens or silent failures,
So that I can customize my profile confidently.

**Acceptance Criteria:**

**Given** I'm in profile edit mode
**When** I upload an avatar image
**Then** the avatar saves and displays immediately without a black screen

**Given** I edit my interests
**When** I save
**Then** the interests persist and display as chips on my profile

**Given** I add interests
**When** I type in the interest field
**Then** suggestions appear from the 55-interest list

**Given** I submit a wall/guestbook entry
**When** I click submit
**Then** the entry appears on my wall immediately (no black screen)
**And** the entry persists across page reloads

#### Story 5.2: Profile Layout Polish

As a profile visitor or owner,
I want side columns to lay out cleanly, following lists to show avatars, and birthday display alongside age,
So that my profile looks professional and complete.

**Acceptance Criteria:**

**Given** I view any profile in desktop mode
**When** the 3-column layout renders
**Then** text in side columns does not overflow outside their boundaries

**Given** I view a profile's Following sidebar
**When** the list renders
**Then** each followed account shows an avatar alongside its handle (not just text)

**Given** I set a birthday on my profile
**When** it renders on the profile header
**Then** both the birthday date and calculated age are displayed

**Given** I view my profile on mobile (below 900px width)
**When** the layout renders
**Then** the widget grid collapses to a single column

### Epic 6: Content & Engagement
Users compose posts with rich content (media, visibility, mood, location), cross-post to Bluesky/Mastodon, reshare and quote-post, and engage with emoji reactions, likes, and boosts.
**FRs covered:** FR-33, FR-34, FR-35, FR-36, FR-37

#### Story 6.1: Post Composer Fixes

As a user composing a post,
I want mood/status, mentions, and location tags to render correctly in the published post,
So that my content is expressive and complete.

**Acceptance Criteria:**

**Given** I compose a post with a mood/status (e.g., "Feeling excited")
**When** I publish
**Then** the mood appears as a prefix on the post card (e.g., "Feeling excited — post content")

**Given** I compose a post with @mention tags
**When** I publish
**Then** mention tags link to the mentioned user's Bytescape or federated profile

**Given** I compose a post with a location tag
**When** I publish
**Then** the location name appears on the post card

**Given** I select a visibility level (public/followers/friends/specific people)
**When** I publish
**Then** the post is delivered to the correct audience via the appropriate ActivityPub fields

#### Story 6.2: Cross-Posting Verification

As a user with linked accounts,
I want posts to actually appear on Bluesky and Mastodon when I select those platforms,
So that one post reaches all my audiences.

**Acceptance Criteria:**

**Given** I compose a post and select "Bluesky" as a cross-post target
**When** I publish
**Then** the post appears on my Bluesky timeline
**And** I receive a success result for Bluesky

**Given** I compose a post and select both "Bluesky" and "Mastodon"
**When** Bluesky succeeds but Mastodon fails
**Then** the post still publishes on Bytescape and Bluesky
**And** I receive a failure message for Mastodon with the error reason

**Given** my cross-post includes media attachments
**When** I publish to Bluesky and Mastodon
**Then** media is uploaded to each platform where the API supports it

#### Story 6.3: Reaction System Fixes

As a user engaging with content,
I want like, reshare, and emoji reaction buttons to actually work,
So that my engagement is reflected on the originating platforms.

**Acceptance Criteria:**

**Given** I click the heart/like button on a Bluesky post in my feed
**When** the request completes
**Then** a like is created on bsky.app via the AT Protocol
**And** the like count on the post card increments

**Given** I click the heart/like button again on a post I already liked
**When** the request completes
**Then** the like is removed from the originating platform
**And** the count decrements

**Given** I click an emoji reaction on a Mastodon post
**When** the request completes
**Then** a favourite is created on the Mastodon instance

**Given** I click a different emoji on a post I already reacted to
**When** the request completes
**Then** the old reaction is removed and the new one is created

**Given** I click the reshare/boost button
**When** the request completes
**Then** a repost/reblog/Announce is created on the originating platform

#### Story 6.4: Quote Post & Reshare Verification

As a user,
I want to reshare and quote-post fediverse content with correct attribution,
So that my shares link back to the original author.

**Acceptance Criteria:**

**Given** I click reshare on any post
**When** the action completes
**Then** the original author and content are attributed in the reshare
**And** the reshare count increments

**Given** I click quote-post on any post
**When** the composer opens
**Then** the original post is embedded in the composer with correct attribution
**And** publishing creates a quote-post with a link back to the original

### Epic 7: Communities & Marketplace
Users discover events, browse forums with threaded discussions, and trade on a marketplace with listings, messaging, and location-based discovery.
**FRs covered:** FR-21, FR-22, FR-23, FR-24, FR-25, FR-26, FR-27, FR-28, FR-29

#### Story 7.1: Event Display & Interaction Fixes

As a user browsing events,
I want full descriptions, banner images, and functional RSVP/reaction buttons,
So that events are informative and interactive.

**Acceptance Criteria:**

**Given** I view an event card
**When** it renders
**Then** the full event description is displayed as HTML or formatted text (not truncated)
**And** the event banner image renders if one exists

**Given** I click an RSVP button (Going/Maybe/Not Going)
**When** the action completes
**Then** my RSVP status is saved and displayed on the event card
**And** the RSVP count updates

**Given** I click a comment button on an event
**When** the comments open
**Then** I can view existing comments and post a new one

**Given** I click an emoji reaction on an event
**When** the action completes
**Then** the reaction is created or toggled

#### Story 7.2: Forum Polish

As a forum user,
I want communities to be navigable, titles displayed prominently, and reply counts accurate,
So that I can participate in discussions easily.

**Acceptance Criteria:**

**Given** I view a forum post from a community
**When** the post renders
**Then** the community name appears as a clickable chip that opens the community page or its native instance

**Given** I view a forum topic
**When** the topic renders
**Then** the title appears at the very top of the card above the author name

**Given** I create a reply in a topic
**When** the reply saves
**Then** the topic's reply count updates correctly

**Given** I view topics sorted by recent activity
**When** the list loads
**Then** topics with the most recent replies appear first

#### Story 7.3: Exchange Marketplace Verification

As a marketplace user,
I want to create listings, filter by location, message sellers, and accept offers,
So that I can buy, sell, and trade successfully.

**Acceptance Criteria:**

**Given** I create a listing with title, description, category, price, and images
**When** I submit
**Then** the listing appears in the Exchange immediately with "active" status

**Given** I browse listings
**When** I filter by location proximity
**Then** listings are sorted by nearest to furthest
**And** text-based location matching works when coordinates are unavailable

**Given** I find a listing I'm interested in
**When** I click "Message Seller"
**Then** a conversation thread opens scoped to that listing
**And** messages are delivered to the seller's inbox

**Given** I'm a listing owner
**When** I accept an offer
**Then** the listing transitions to "sold" status
**And** the buyer is notified

### Epic 8: Chat, Media & Search
Users send private 1:1 messages (Matrix-compatible + Bluesky DM bridge), manage their media vault with gallery and lightbox, and search across federated platforms.
**FRs covered:** FR-30, FR-31, FR-32, FR-40, FR-41, FR-42

#### Story 8.1: Chat Cleanup — Remove Matrix Dependency

As a developer,
I want to remove the Matrix C-S API and matrix-js-sdk dependency,
So that we can eventually replace it with a lightweight vodozemac-based E2EE system.

**Acceptance Criteria:**

**Given** the Matrix C-S API is embedded in the server and frontend
**When** cleanup is complete
**Then** all `/_matrix/*` route handlers are removed from the backend
**And** `matrix-js-sdk` is removed from frontend dependencies
**And** existing Bluesky DM bridge functionality continues to work unaffected

**Given** cleanup is complete
**When** `cargo build` runs
**Then** the build succeeds without Matrix-related errors

**Given** cleanup is complete
**When** the Chat tab opens
**Then** Bluesky DMs still function (bridge is separate from Matrix)

*Note: E2EE chat implementation (vodozemac) is deferred to a separate epic post-MVP.*

#### Story 8.2: Media Vault & Lightbox Verification

As a user,
I want to upload, browse, and view my media in an organized vault,
So that my files are stored and accessible.

**Acceptance Criteria:**

**Given** I upload an image to the media vault
**When** the upload completes
**Then** the image appears in the gallery grid with filename, upload date, and file size
**And** a thumbnail is generated for grid display

**Given** I click an image in the gallery
**When** the lightbox opens
**Then** the full-resolution image displays with prev/next navigation

**Given** I click delete on a media item
**When** I confirm deletion
**Then** the item is removed from both the gallery and storage backend

**Given** I upload a file exceeding the 100MB limit
**When** the upload processes
**Then** I receive a clear error message

#### Story 8.3: Federated Search Verification

As a user,
I want to search across Bluesky, Mastodon, and local content,
So that I can find people, posts, and hashtags regardless of platform.

**Acceptance Criteria:**

**Given** I enter a search query
**When** I submit
**Then** results from Bluesky (app.bsky.actor.search), Mastodon (/api/v2/search), and local content are queried in parallel

**Given** search results arrive
**When** I view them
**Then** results are deduplicated and displayed with platform indicators

**Given** I search for a person
**When** results display
**Then** each result shows handle, display name, avatar, and platform badge

**Given** I submit a standard query
**When** results return
**Then** the total response time is under 3 seconds

