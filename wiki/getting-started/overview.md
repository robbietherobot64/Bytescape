# What is Bytescape?

Bytescape is an **AT Protocol social platform** designed for people leaving Facebook and Instagram who want a feature-rich open web social experience.

## The Problem

Billions of people are trapped in walled-garden social networks. They want to leave, but:
- There's nowhere feature-rich enough to go
- They'd lose their entire social history
- They can't find their friends on the open web

## The Solution

**Import your history, find your friends.**

1. Upload your Facebook/Instagram/Threads GDPR archive ZIP
2. Bytescape imports your posts, photos, and contacts
3. Your contacts are matched against existing Bytescape users
4. For friends not yet on Bytescape, subscribe to their content via RSS

## Core Features

- **PDS-native identity** — You get a real AT Protocol identity (DID) hosted on Bytescape. Your content federates with the Bluesky network (44M+ users).
- **Import pipeline** — Facebook, Instagram, and Threads GDPR archive import with social graph matching.
- **Multi-source feed** — Your feed aggregates content from Bluesky, Mastodon, RSS, and Bytescape native posts.
- **Customizable profiles** — MySpace-inspired widget grid with 10+ widget types, themes, and custom CSS.
- **Events** — Discover events via Mobilizon + local events with RSVP.
- **Forums** — Community discussions with topics and replies.
- **Marketplace** — Buy, sell, and trade with other users.
- **Chat** — Bluesky chat integration + Matrix protocol support.

## How It Works (Technical Overview)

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
- **Developers:** Contributors who want to build on AT Protocol with a real-world application
- **The curious:** Anyone who wants to understand how AT Protocol works in practice
