# Bytescape — Documentation Index

**Generated:** 2026-05-28

## Project Overview

- **Type:** Multi-part monorepo with 2 parts
- **Primary Languages:** Rust, TypeScript
- **Architecture:** Client-Server REST API + ActivityPub Federation
- **Deployment:** `https://bytescape.social`

## Quick Reference

### Backend Server (`bytescape-server/`)

- **Type:** Rust/axum backend
- **Tech Stack:** Rust, axum 0.8, PostgreSQL 16, sqlx 0.8, sea-orm
- **Entry Point:** `src/main.rs`
- **Port:** 8080

### Frontend SPA (`bytescape-frontend/`)

- **Type:** React web app
- **Tech Stack:** React 19, TypeScript 5.8, Vite 7, react-grid-layout 2.2.3
- **Entry Point:** `src/main.tsx`
- **Port:** 1420 (dev)

## Generated Documentation

- [Project Overview](./project-overview.md)
- [Architecture — Backend](./architecture-backend.md)
- [Architecture — Frontend](./architecture-frontend.md)
- [Source Tree Analysis](./source-tree-analysis.md)
- [Development Guide](./development-guide.md)
- [API Contracts](./api-contracts.md)
- [Data Models](./data-models.md)
- [Integration Architecture](./integration-architecture.md)
- [Component Inventory](./component-inventory.md)
- [Deployment Guide](../DEPLOYMENT_GUIDE.md) — Docker + Caddy production setup (existing root doc)

## Existing Documentation

- [README](../README.md) — Project readme
- [ARCHITECTURE](../ARCHITECTURE.md) — Full architecture documentation with system map
- [ROADMAP](../ROADMAP.md) — Feature roadmap with 30+ completed sprints
- [DEPLOYMENT_GUIDE](../DEPLOYMENT_GUIDE.md) — Production deployment guide (Namecheap VPS + Docker + Caddy)
- [AGENTS](../AGENTS.md) — OpenCode agent instructions
- [KNOWN_ISSUES](../KNOWN_ISSUES.md) — Known issues tracker
- [ROADMAP](../ROADMAP.md) — Production status with critical bug list

### Sprint Documents (71 files in `sprints/`)

- [Sprint Protocol](<../sprints/05-sprint-protocol.md>) — Agent workflow protocol
- [User Feedback](<../sprints/user-feedback.md>) — Living feature audit log
- [Context Summary](<../sprints/context-summary.md>) — Recent project state

### Historical Archive (`archive/archive-docs/`)

- Contains ~60 documents from the original p2p/desktop architecture (Tauri, redb, iroh)
- Relevant for architectural reference and future p2p porting
- Key documents: identity-first architecture, storage decision matrix, data flow diagrams, security specs

## Getting Started

### Development

```bash
# Backend
cd bytescape-server
cargo run

# Frontend (separate terminal)
cd bytescape-frontend
npm run dev
```

### Key Commands

| Command | Location | Purpose |
|---------|----------|---------|
| `cargo run` | `bytescape-server/` | Start backend on port 8080 |
| `cargo test` | `bytescape-server/` | Run Rust tests |
| `npx tsc --noEmit` | `bytescape-frontend/` | TypeScript type check |
| `npm run dev` | `bytescape-frontend/` | Start Vite dev server on port 1420 |
| `npm run build` | `bytescape-frontend/` | Production frontend build |

## Next Steps

Current production issues to address:
1. Fix login flow (critical — users can't authenticate)
2. Fix Bluesky OAuth PAR (`invalid_client_metadata`)
3. Fix Mastodon OAuth (FK constraint failure)
4. Resume Sprint 39 (feed filtering: comments/reposts/quote posts)

For brownfield PRD work, reference this index and the ARCHITECTURE.md at the project root for the most complete system overview.
