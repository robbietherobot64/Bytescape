# What is Bytescape?

Bytescape is an **AT Protocol social platform** for people leaving Facebook and Instagram who want a feature-rich open web social experience.

## The Problem

Billions of people are trapped in walled-garden social networks. They want to leave, but:
- There's nowhere feature-rich enough to go
- They'd lose their entire social history
- They can't find their friends on the open web

## The Solution

**Import your history, find your friends.**

1. Sign in with your existing Bluesky account via OAuth, or create a new Bytescape account
2. Upload your Facebook/Instagram/Threads GDPR archive ZIP
3. Bytescape imports your posts, photos, and contacts into your AT Protocol repo
4. Your contacts are matched against existing Bytescape/Bluesky users
5. Discover events, join group chats, and build your community on the open web

## Core Features

- **AT Protocol native** — Built entirely on AT Protocol. Your content federates with the Bluesky network (44M+ users). No ActivityPub, no Mastodon.
- **Bluesky OAuth** — Sign in with your existing Bluesky account. Bytescape requests permission to create posts, likes, and follows on your behalf via the AT Protocol XRPC API.
- **Dual identity model** — Bluesky-hosted users (PDS on bsky.social) and Bytescape-hosted users (PDS on bytescape.social) both supported.
- **Import pipeline** — Facebook, Instagram, and Threads GDPR archive import. Your imported posts are stored as AT Protocol records (`com.bytescape.archive.post`) in your PDS repo.
- **Feed aggregation** — Your feed aggregates content from Bluesky and Bytescape native posts.
- **Customizable profiles** — MySpace-inspired widget grid with 10+ widget types, themes, and custom CSS.
- **Events** — Create and discover events using the `community.lexicon.calendar.event` standard (interoperable with atmo.rsvp and Smoke Signal).
- **Marketplace** — Buy, sell, and trade with other users.
- **Group chat** — Roomy-style spaces with rooms, channels, and threads (`space.bytescape.*` lexicons).
- **Direct messages** — Bluesky DMs via the `chat.bsky.convo.*` API.

## How It Works

Bytescape runs as a single Rust binary that serves three roles:

1. **PDS (Personal Data Server)** — Hosts your AT Protocol repo with signed records. This is the source of truth for your content.
2. **AppView** — Indexes content from the AT Protocol firehose and provides query APIs.
3. **REST API** — Serves the React frontend with auth, feed aggregation, import, and feature endpoints.

```
Your browser → React SPA → REST API → PDS (writes) + AppView (reads)
                                        ↓
                                   Firehose → Postgres (derived index)
                                        ↓
                                   ATProto network (Bluesky, other PDSes)
```

## Who Is This For?

- **Users:** People leaving Facebook/Instagram who want feature-rich social on the open web
- **Bluesky users:** Existing Bluesky users who want additional features (import, events, marketplace, group chat)
- **Developers:** Contributors who want to build on AT Protocol with a real-world application
