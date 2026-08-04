# Bytescape Wiki

**Import your history, find your friends.** An AT Protocol social platform for walled-garden refugees — people leaving Facebook/Instagram who want a feature-rich open web social experience.

## Quick Links

| Topic | Page |
|-------|------|
| What is Bytescape? | [Overview](getting-started/overview.md) |
| Get it running locally | [Quickstart](getting-started/quickstart.md) |
| Database schema | [Database](backend/database.md) |

## Architecture

Bytescape is a **PDS-first** AT Protocol application. The user's PDS repo is the source of truth for all natively-authored content. Postgres is a derived index populated by the firehose consumer.

```
┌─────────────────────────────────────┐
│  bytescape-frontend (React/Vite)    │  Port 1420
└──────────────┬──────────────────────┘
               │ HTTP
┌──────────────▼──────────────────────┐
│  bytescape-server (Rust/Axum)       │  Port 8080
│                                     │
│  ┌─────────┐  ┌─────────┐  ┌──────┐│
│  │ PDS     │  │ AppView │  │ API  ││
│  │ (truth) │  │ (index) │  │(REST)││
│  └────┬────┘  └────▲────┘  └──────┘│
│       │            │                │
│       │  firehose  │                │
│       └────────────┘                │
│                                     │
│  ┌──────────────────────────────────┐│
│  │ PostgreSQL (derived index)      ││
│  └──────────────────────────────────┘│
└─────────────────────────────────────┘
               │
               ▼
    Bluesky / ATProto network
```

## Tech Stack

| Layer | Technology |
|-------|-----------|
| Backend | Rust, Axum 0.8, Tokio |
| Database | PostgreSQL 16, sqlx 0.8 |
| PDS core | rsky library crates (vendored) |
| Frontend | React 19, TypeScript 5.8, Vite 7 |
| Auth | JWT (HS256), Argon2id, refresh token rotation, Bluesky OAuth |
| Federation | AT Protocol (secp256k1, firehose, XRPC) |
| Storage | S3-compatible (MinIO locally, AWS in prod) |

## Wiki Structure

- **[Getting Started](getting-started/)** — Overview, quickstart
- **[Backend](backend/)** — Database schema
