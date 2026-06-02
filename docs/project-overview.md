# Bytescape — Project Overview

**Date:** 2026-05-28
**Type:** Multi-part (backend + web)
**Architecture:** Client-Server (REST API)

## Executive Summary

Bytescape is a federated social network that lets users import their digital history from any platform and continue from where they left off. A Rust/axum server powers a React SPA frontend with ActivityPub federation, Bluesky/Mastodon/Lemmy integration, and a Matrix-compatible chat system. Originally conceived as a local-first p2p desktop app (Tauri), it was restructured to a web-first server architecture for initial deployment at `https://bytescape.social`.

## Project Classification

- **Repository Type:** Multi-part monorepo
- **Project Parts:** 2 (backend server, frontend SPA)
- **Primary Language(s):** Rust, TypeScript, SQL
- **Architecture Pattern:** Client-Server REST API with ActivityPub federation

## Multi-Part Structure

| Part | Type | Root | Purpose |
|------|------|------|---------|
| Server | backend | `bytescape-server/` | HTTP API, federation, database, OAuth integrations |
| Frontend | web | `bytescape-frontend/` | React SPA with tab-based navigation, widget grid profiles |

### How Parts Integrate

The frontend communicates with the backend via REST API calls over HTTP (port 8080 in development, proxied through Caddy in production). Authentication uses JWT tokens stored in `localStorage`. OAuth flows for Bluesky, Mastodon, and Google redirect through the backend and signal success via URL query params.

## Technology Stack

### Backend Stack

| Category | Technology | Version |
|----------|-----------|---------|
| Language | Rust | edition 2024 |
| Web Framework | axum | 0.8 |
| Database | PostgreSQL 16 | via sqlx 0.8 |
| ORM | sea-orm (sqlx-postgres) | 1 |
| Auth | JWT (jsonwebtoken) + Argon2id | — |
| Federation | ActivityPub (HTTP Signatures, Ed25519) | — |
| External APIs | Bluesky AT Protocol, Mastodon REST, Lemmy API | — |
| Object Storage | aws-sdk-s3 | 1 |
| Background Jobs | tokio tasks | — |
| RSS Parsing | rss crate | 2 |

### Frontend Stack

| Category | Technology | Version |
|----------|-----------|---------|
| Language | TypeScript | 5.8 |
| Framework | React | 19.1 |
| Build Tool | Vite | 7.0 |
| Grid Layout | react-grid-layout | 2.2.3 |
| Icons | react-icons | 5.6 |
| Chat | matrix-js-sdk | 41.6 |
| Styling | Single CSS file (3536 lines) | — |

## Key Features

- Aggregated feed from Bluesky, Mastodon, Lemmy + local posts
- Multi-platform account linking (Bluesky app password, Mastodon OAuth, Lemmy credential)
- Interest system (55 interests across 10 categories)
- Profile system with widget grid (13 widget types, drag-and-drop layout)
- Event system with external discovery (Mobilizon, Gancio) + RSVP + comments
- Post composer with cross-posting to linked Bluesky/Mastodon accounts
- Emoji reaction system (per-post, forwarded to source platforms)
- Bluesky DM integration + Mini-Matrix C-S API
- RSS subscriptions + background polling
- Google Takeout / Google OAuth import
- Forums (community topics/replies)
- Exchange / marketplace (listings, offers, messaging)
- Vault (media upload gallery)
- ActivityPub federation (inbox/outbox, Follow, Create, Like, Announce)
- 3 retro profile themes: Terminal, 1999 GeoCities, Windows XP Aero

## Architecture Highlights

- No global state library (useState/useEffect + localStorage + custom DOM events)
- Tab-based navigation (no React Router)
- Custom event bus for cross-component communication
- ActivityPub inbox receives Follow, Create(Note/Article/Event), Like, Announce, Undo, Delete
- Outbound delivery queue with exponential backoff (5 max retries)
- Bluesky OAuth with DPoP (Demonstration of Proof-of-Possession)
- Mastodon/Lemmy via OAuth/REST with platform detection via nodeinfo
- Single CSS file with CSS variable theme system

## Repository Structure

```
bytescape-server/       # Rust backend (axum, Postgres, ActivityPub)
bytescape-frontend/     # React frontend (Vite, TypeScript)
tauri-browser/          # Future Tauri desktop wrapper
sprints/                # 71 sprint planning/retro documents
archive/                # Historical p2p architecture reference
```

## Documentation Map

- [index.md](./index.md) — Master documentation index
- [architecture-backend.md](./architecture-backend.md) — Backend architecture
- [architecture-frontend.md](./architecture-frontend.md) — Frontend architecture
- [source-tree-analysis.md](./source-tree-analysis.md) — Directory structure
- [development-guide.md](./development-guide.md) — Development workflow
