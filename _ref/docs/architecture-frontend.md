# Bytescape — Frontend Architecture

**Date:** 2026-05-28

## Executive Summary

The frontend is a React 19 SPA built with Vite 7 and TypeScript. It provides a tab-based interface with no React Router (custom state machine in App.tsx). State management uses React hooks + localStorage + custom DOM events. Styling is a single 3536-line CSS file with CSS variable theming.

## Technology Stack

| Category | Technology | Justification |
|----------|-----------|---------------|
| Language | TypeScript 5.8 | Type safety for large SPA |
| Framework | React 19.1 | Component model, hooks ecosystem |
| Build Tool | Vite 7 | Fast HMR, TypeScript support |
| Grid Layout | react-grid-layout 2.2.3 | Drag-and-drop widget grid for profiles |
| Chat SDK | matrix-js-sdk 41.6 | Matrix client-server protocol |
| State Management | useState/useEffect + localStorage | No Redux/Zustand — custom event bus instead |
| Routing | Custom state machine | No React Router — phase/tab-based |
| Styling | Single CSS file (3536 lines) | CSS variables + class overrides |

## Architecture Pattern

**Component-based SPA with custom state machine.** The app operates in two phases: `login` (authentication flow) and `app` (main application). Navigation uses a tab bar with open/close/select operations. Cross-component communication uses `window.dispatchEvent` with custom event types.

## Component Structure

### App Shell (`App.tsx`)
- **Phase:** `login` → renders `LoginFlow`; `app` → renders `TabBar` + active tab content
- **State:** `phase`, `openTabs[]`, `activeTab`, `notification`, `viewedProfile`
- **Events:** `bytescape:viewProfile`, `bytescape:accountLinked`, `bytescape:viewOwnProfile`, `bytescape:openInterests`
- **Error Handling:** Class-based `ErrorBoundary` wrapping all content

### Tab Navigation System

| Tab Name | Component | Description |
|----------|-----------|-------------|
| Feed | `FeedScreen` → `FeedLayout` | 3-column feed (sidebar, center, social panel) |
| Accounts | `AccountsScreen` | Linked platform accounts, RSS, import |
| Profile | `ProfileScreen` | Widget grid profile (own or viewed user) |
| Forums | `ForumsScreen` | Community topics/replies (3-column) |
| Exchange | `ExchangeScreen` | Marketplace listings (3-column) |
| Events | `EventsLayout` | Event cards, RSVP, comments (3-column) |
| Chat | `ChatScreen` | Full-screen chat with sidebar |
| Vault | `VaultScreen` | Media gallery upload/grid/lightbox |

### Key Components

| Component | Purpose |
|-----------|---------|
| `TabBar` | Browser-style tabs with close buttons, hamburger menu |
| `FeedLayout` | 3-column feed orchestrator |
| `FeedColumn` | Center feed column with posts, interest picker |
| `CategorySidebar` | Left sidebar: search, categories, subscriptions |
| `SocialPanel` | Right panel: friends list, inline chat |
| `PostCard` | Post rendering: reactions, embeds, lightbox, comments |
| `ComposerModal` | Post creation modal with cross-posting |
| `EventsLayout` | 3-column events layout |
| `EventsColumn` | Event cards + create form |
| `EventsSidebar` | Event filters |
| `EventsRightPanel` | RSVP list |
| `OAuthCallback` | OAuth redirect param detection |

### Profile Widget System (14 files)

| File | Purpose |
|------|---------|
| `ProfileGrid` | react-grid-layout wrapper (20 cols, 10px row height) |
| `ProfileToolbar` | Edit/Preview/Save/Cancel controls |
| `WidgetThemeEditor` | Per-widget color/font/padding/shadow editor |
| `ProfileLayout` | Profile page layout orchestrator |
| `ProfileHeader` | Avatar, banner, display name, pronouns |
| `ProfileTabs` | Wall/Posts tab switcher |
| `ProfileDetails` | Bio, location, website, interests chips |
| `ProfileEditForm` | Profile editing form |
| `ProfileWall` | Guestbook entries with alternating row colors |
| `ProfilePosts` | Profile feed display |
| `ProfileSidebarLeft` | Friends list |
| `ProfileSidebarRight` | Following list |
| `widgetTypes` | Widget type definitions and defaults |
| Widgets (12 files) | Banner, AvatarName, About, Stats, Posts, Friends, Following, Wall, MusicPlayer, PhotoGallery, CustomLinks, Status, Navigation, ProfileHeader |

### Screens (9 files)

| Screen | Purpose |
|--------|---------|
| `LoginFlow` | 12-phase login wizard (welcome → auth → terminal boot → feed) |
| `AccountSetup` | Initial profile setup for new users |
| `FeedScreen` | Feed wrapper with FeedLayout |
| `ProfileScreen` | Profile page with widget grid |
| `AccountsScreen` | Account management + RSS + import UI |
| `ChatScreen` | Full-screen chat with conversation sidebar |
| `EventsScreen` | Standalone events (dead code — EventsLayout used instead) |
| `ForumsScreen` | 3-column forum layout |
| `ExchangeScreen` | 3-column marketplace layout |

## State Management

- **No global state library** — React hooks + localStorage + custom DOM events
- **localStorage keys:** `bytescape_token`, `bytescape_username`, `profile_layout`, profile preferences
- **Custom events:** `bytescape:viewProfile`, `bytescape:accountLinked`, `bytescape:refreshFeed`, `bytescape:openInterests`, `bytescape:viewOwnProfile`
- **Chat state:** matrix-js-sdk client instance managed via utils/matrix.ts

## API Layer

- **Core client:** `utils/api.ts` — fetch wrapper with JWT auth, type definitions, all API functions
- **Chat client:** `utils/apiChat.ts` — Bluesky chat-specific endpoints
- **Matrix client:** `utils/matrix.ts` — matrix-js-sdk initialization and management

## Design System

- **Single CSS file** (3536 lines) — no CSS modules, CSS-in-JS, or preprocessors
- **Theme system:** CSS variables overridden by class names
- **Profile themes:** Default/Terminal (black/green), 1999 GeoCities (starfield/hot pink/Comic Sans), XP Aero (white/blue/Segoe UI)
- **Layout widths:** FeedLayout = 280px sidebar | 1fr center | 300px social panel
- **Widget grid:** 20 columns, 10px row height, `compactType: null` + `preventCollision: true`
