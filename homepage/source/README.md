# Bytescape — Escape the walled gardens

A new Bytescape homepage with a Pac-Man-inspired maze introduction. The Bytescape mark must avoid **Ads**, **Spyware**, and **AI slop**, then reach the bottom-center **ESCAPE ↓** exit. The exit hands off to the BYTESCAPE title and the informational homepage.

## Two ways through

- **Scroll-guided escape (default):** scrolling moves the logo along a scenic route through the maze. Visitors never have to play, and **Skip to site** is always available.
- **Play the maze (optional):** a live, fixed-timestep game with buffered turns, immediate reversal, multiple looped routes, enemy movement, pause, restart, caught/retry, and victory states. Scrolling during play returns control to scroll mode.

The maze is generated deterministically and includes twelve additional loop openings. Route counting is capped at 50 for the diagnostic probe; reaching that value means there are at least 50 simple routes, not exactly 50.

## Controls

- **Move:** hold an Arrow key or WASD; release to stop immediately
- **Pause / resume:** P, Space, or Escape
- **Restart:** R or the Restart button
- **Mobile:** hold the on-screen direction pad; release to stop
- **Sound:** optional synthesized effects, off by default

Reduced-motion preferences disable ambient actor movement and decorative animation. The informational page remains directly accessible without gameplay.

## Run locally

```bash
npm install
npm run dev
```

Create and serve the production build:

```bash
npm run build
npm run preview
```

## Project map

- `src/components/MazeIntro.tsx` — sticky scene, scroll progress, mode switching, controls, and ESCAPE → BYTESCAPE handoff
- `src/game/maze.ts` — seeded maze generation, loops, route search, scenic route, and route counting
- `src/game/engine.ts` — fixed-timestep Canvas 2D renderer and gameplay
- `src/game/audio.ts` — user-activated Web Audio sound effects
- `src/sections/InfoHome.tsx` — current informational homepage content
- `src/App.css` — responsive visual system and layouts

The site is frontend-only. It includes no analytics or tracking scripts.

## Assets

- Bytescape logo mark and favicon: current Bytescape brand assets
- Product screenshots: the current `test.bytescape.social` homepage capture set, optimized locally as WebP
- Fonts: Share Tech Mono, Press Start 2P, and VT323, bundled through Fontsource
- Icons: Lucide

Join and sign-in links are host-relative (`/?join=1`, `/app`) so the identical build works on both `bytescape.social` and `test.bytescape.social`; wiki and FAQ links are host-relative paths on the same host, and GitHub links point to the existing public project resource.
