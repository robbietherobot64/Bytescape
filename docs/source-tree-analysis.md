# Bytescape — Source Tree Analysis

**Date:** 2026-05-28

## Overview

Bytescape is organized as two independent projects in a monorepo: a Rust backend server and a React frontend SPA, plus supporting infrastructure.

## Complete Directory Structure

```
Bytescape/
├── _bmad/                    # BMad configuration (newly installed)
├── _bmad-output/             # BMad artifact output directory
├── .kanban/                  # Kanban board data
│   └── data.json             # Sprint task board
├── .opencode/                # OpenCode configuration
│   ├── agents/               # Agent definitions
│   ├── plans/                # Plan manager files
│   └── skills/               # Project skills (rust-axum-handler, react-widget, etc.)
├── archive/                  # Historical p2p architecture reference
│   └── archive-docs/         # Tech specs, learning lab, architectural decisions
├── bytescape-frontend/       # React SPA frontend
│   └── src/
│       ├── components/       # UI components
│       │   └── profile/     # Profile widget system (14 files, 12 widgets)
│       ├── screens/          # App screens (9)
│       ├── utils/            # API clients, utilities (5 files)
│       ├── App.tsx           # Root component
│       ├── main.tsx          # Entry point
│       └── styles.css        # 3536-line single CSS file
├── bytescape-server/         # Rust backend
│   └── src/
│       ├── activitypub/      # ActivityPub federation (10 files)
│       ├── api/              # HTTP route handlers (16 modules)
│       ├── db/               # Database layer (20 modules)
│       ├── oauth/            # External OAuth clients (5 files)
│       ├── auth.rs           # JWT + Argon2
│       ├── config.rs         # Config from env vars
│       ├── error.rs          # AppError enum
│       ├── identity.rs       # DID document generation
│       └── main.rs           # Entry point
├── docs/                     # Generated documentation
├── scripts/                  # Utility scripts
├── skills/                   # BMad generated skills output
│   └── reports/              # Reports output
├── sprints/                  # 71 sprint planning documents
├── tauri-browser/            # Future Tauri desktop wrapper
├── AGENTS.md                 # Agent instructions (OpenCode)
├── ARCHITECTURE.md           # Architecture documentation
├── DEPLOYMENT_GUIDE.md       # Deployment guide
├── KNOWN_ISSUES.md           # Known issues tracker
├── README.md                 # Project readme
└── ROADMAP.md                # Feature roadmap
```

## Critical Directories

### `bytescape-server/src/`
**Purpose:** Backend application source code
**Contains:** 53 Rust source files across 4 submodules
**Entry Points:** `main.rs` (tokio::main, axum server on port 8080)

### `bytescape-server/src/api/`
**Purpose:** HTTP route handlers (16 modules, 70+ endpoints)
**Entry Points:** `mod.rs` (router assembly)

### `bytescape-server/src/db/`
**Purpose:** Database CRUD operations (20 files, 20+ tables)

### `bytescape-server/src/activitypub/`
**Purpose:** ActivityPub federation protocol (inbox, outbox, signatures, WebFinger)

### `bytescape-server/src/oauth/`
**Purpose:** External platform OAuth clients (Bluesky, Mastodon, Lemmy, Mobilizon, NodeInfo)

### `bytescape-server/migrations/`
**Purpose:** SQL migration files (20 files, numbered 001–023)

### `bytescape-frontend/src/`
**Purpose:** Frontend application source code
**Entry Points:** `main.tsx`, `App.tsx`

### `bytescape-frontend/src/components/`
**Purpose:** React UI components (16 files + 14 profile system files)

### `bytescape-frontend/src/screens/`
**Purpose:** Screen-level components (9 screens)

### `bytescape-frontend/src/utils/`
**Purpose:** API clients and utilities (5 files)

### `sprints/`
**Purpose:** 71 planning and retro documents spanning the entire development history

## Entry Points

### Backend
- **Main Entry:** `bytescape-server/src/main.rs` — `#[tokio::main]` async fn, binds to `0.0.0.0:8080`
- **Config:** `bytescape-server/src/config.rs` — `AppConfig::from_env()` loads 16 env vars

### Frontend
- **Entry Point:** `bytescape-frontend/src/main.tsx` — ReactDOM.createRoot
- **App Shell:** `bytescape-frontend/src/App.tsx` — Phase/tab state machine

## Key File Types

| Type | Pattern | Purpose | Examples |
|------|---------|---------|---------|
| Rust source | `*.rs` | Backend business logic | main.rs, auth.rs, feed.rs, users.rs |
| SQL migration | `*.sql` | Database schema changes | 001_initial.sql, 022_forums.sql |
| React component | `*.tsx` | UI components | PostCard.tsx, FeedLayout.tsx, ProfileGrid.tsx |
| TypeScript module | `*.ts` | Utility/API code | api.ts, interests.ts, crypto.ts |
| CSS | `*.css` | Single-file stylesheet | styles.css (3536 lines) |
| Markdown | `*.md` | Documentation, sprint plans | 71 files in sprints/ |

## Configuration Files

| Path | Description |
|------|-------------|
| `bytescape-server/Cargo.toml` | Rust dependencies (40+ crates) |
| `bytescape-frontend/package.json` | NPM dependencies + build scripts |
| `bytescape-frontend/tsconfig.json` | TypeScript configuration |
| `bytescape-frontend/vite.config.ts` | Vite dev server config |
| `opencode.json` | OpenCode AI agent configuration |
| `magic-context.jsonc` | Magic Context plugin configuration |
| `.kanban/data.json` | Kanban board persistence |
