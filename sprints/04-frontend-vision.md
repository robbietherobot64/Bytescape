# Frontend Vision Brainstorm — Session Notes

## Core Aesthetic
- **Old web aesthetics:** Blocky buttons, pixelated UI, terminal-style scrolling text on the login/loading screen
- **Default theme:** Hacker black background with green text
- **High customization:** Both site UI and user profiles (profile details TBD, but starting point = dark-themed Myspace clone)

## Landing Page
- Default landing page is the **Feed**
- Empty if user signed up with email (no follows yet)
- Populated with posts if user signed up with Bluesky/fediverse account
- **First sign-in popup:** Prompts user to add follows
  - Suggested common hashtags: `#catsofmastodon`, `#news`, `#gaming`
  - Mechanism of presenting follow options: TBD

## Browser Tab Navigation
The top of the screen mimics browser tabs:

| Tab | Status |
|-----|--------|
| **Profile** | Placeholder |
| **Feed** | Placeholder |
| **Forums** | Placeholder |
| **Events** | Placeholder |
| **Exchange** (marketplace/classifieds) | Placeholder |
| **Settings** | Placeholder |
| **Accounts** | Placeholder |

## Open Questions for Discussion

### 1. The "Browser" Concept
You've said this is a full browser (URL bar, tabs, bookmarks, etc.) AND a social app. Which comes first visually? Is the browser chrome (URL bar, navigation controls) visible at all times, with the social tabs nested inside? Or is the browser chrome hidden until the user explicitly opens a tab/enters a URL?

**I think:** Browser chrome should be minimal by default — the social tabs ARE the browser tabs. When a user clicks a link in the feed, it opens a new tab in the same tab bar (like how the current app works with `openTab`). A URL bar could appear at the top when the user is on a "web page" tab vs a "social" tab.

### 2. Tech Stack for the Rewrite
The current frontend is React + TypeScript + Vite (685 lines of TauriDataProvider, 741 lines of LoginScreen, 798 lines of useUnifiedFeed — it's heavy). You said you want a full rewrite. What framework?

- **Option A: React again but from scratch** — Keep React/Vite, drop all the old components, rebuild clean. Fastest path to something working.
- **Option B: Solid.js** — Finer-grained reactivity, smaller bundles, but new ecosystem to learn.
- **Option C: Svelte** — Compiler-based, minimal JS output, great DX, but different mental model.
- **Option D: Plain HTML/CSS/JS** — Simplest for the retro aesthetic, but harder to scale to 7+ tab views with state.

### 3. Login Screen Vision
You want a terminal-style scrolling UI on the login screen. Is this a text-based terminal where you type commands like `login email@example.com` and get ASCII-art responses? Or is it a visual retro UI with pixelated fonts and CRT scanlines but still using forms/buttons?

### 4. Feed Empty State
If the feed is empty on first login (email signup), what do we show? A friendly empty state with suggestions? A "Welcome to Bytescape" message? The hashtag suggestion popup?

### 5. Mobile / Responsive
Is this desktop-first for now, or do we need responsive from day one? The browser tab bar at the top works great on desktop — on mobile it would need to become a bottom nav or hamburger.

### 6. Profile Page MVP
You said "myspace profile clone in a dark theme." What's the MVP level? A bio field, avatar, list of posts? Or widgets (music player, guestbook, friends list, visitor counter)?

### 7. Accounts Tab
The existing codebase had a whole OAuth flow for Bluesky/Mastodon linking. In the new frontend, should the Accounts tab let users link Bluesky/Mastodon accounts (for posting credentials), or is that a post-MVP feature?

### 8. Server API Alignment
The server currently has:
- `POST /api/auth/signup` ✓
- `POST /api/auth/login` ✓
- `GET /@{username}` (AP actor) ✓
- `POST /@{username}/inbox` ✓
- `GET /@{username}/outbox` ✓
- `POST /api/auth/google` ✓

Not yet built:
- `GET /api/feed` — no feed endpoint
- `GET /api/profile/{username}` — no profile endpoint
- `POST /api/posts` — no post creation
- `GET /api/vault` — no vault/media endpoints

The frontend rewrite should be driven by what the server can actually do. Do we build the minimum frontend that demonstrates the server works, or do we build mock data into the frontend so the UI is complete even without backend endpoints?
