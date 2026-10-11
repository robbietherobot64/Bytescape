# What is Bytescape?

**Import your history, find your friends, own your presence.** Bytescape is an AT
Protocol social platform for people leaving Facebook and Instagram who want a
feature-rich home on the open web — explicitly designed *not* to be addictive. Utility
over habit; a feed you control; a profile worth showing.

## How it works

Your content lives in your own **PDS repository** as AT Protocol records — portable and
federated with the wider network (Bluesky included). Bytescape runs as a single Rust
binary (PDS + AppView + REST API) with a React frontend; its database is a derived
index, not a cage. Architecture: [`architecture/README.md`](../architecture/README.md).

## Features

**Shipped today**

- **Bluesky sign-in** — bring your existing AT Protocol identity (phase 1: existing
  credentials only; native Bytescape accounts are a later phase).
- **Archive import** — upload a Facebook/Instagram GDPR export; posts, photos, and
  contacts stream in, and matched friends are suggested with one-click follow.
- **Customizable profiles** — drag-and-drop widget grid, preset themes (Terminal, 1999,
  XP), per-widget styling, music embeds (Bandcamp/SoundCloud/Spotify), photo galleries.
- **Media-first feed** — chronological content from your follows, hashtags, and
  interests; works even before anyone you know has joined.

**In active development** (see `STATUS.md`)

- Feed refocus: blended Home with source chips, saved lenses, and stars
  (`openspec/changes/feed-refocus/`).

**Roadmap, gated by the shelf** (`wiki/product/mvp-scope.md`)

- Events (indexing the network's events first), Classifieds with the posting-fee model,
  group spaces with channels and roles, and a published moderation labeler.

## Who it's for

- **Big-tech refugees** who don't want to lose years of photos and connections.
- **Bluesky users** who want richer profiles, feed control, and community surfaces than
  the default client offers.

## Getting started

- Run it locally: [`docs/README.md`](../../docs/README.md) (Postgres + `cargo run` +
  `npm run dev`).
- Vision, principles, and success ladder: [`VISION.md`](../../VISION.md).
- Per-screen designs: [`../design/screens/README.md`](../design/screens/README.md).
