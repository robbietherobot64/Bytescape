---
updated: 2026-10-10
---

# Status

**Current phase:** Vision refocus — integrating `docs/brainstorm.md` into the canon layer.

## Where things stand

- **Stack:** New Hetzner VPS (`46.62.132.214`) serving durable OAuth client metadata via
  Caddy static (proven 200 with app stopped); app active, schema complete. Bluesky OAuth
  works end-to-end from the local demo. Local dev stack: `cargo run` + `npm run dev`.
- **Code:** Step-2 demo blockers shipped (`fa26b5d`, `247cae0`). Both trees build green.
  Remaining roadmap: step-3 landmines (security stubs, real migration tooling),
  step-4 dead-weight cut (~6.5k lines), step-5 feed consolidation + media-first.
- **Process:** BMAD retired (no stages/checkpoints/memlogs). OpenSpec trialed for
  per-change specs (`openspec/changes/<name>/`). This vault is the source-of-truth layer.

## Next actions

1. **Consolidation pass** — distill `docs/brainstorm.md` + acquisition loops + success
   ladder + precedence into `VISION.md`. PRD demoted to archive.
2. **Feed design session** — chips/lenses/stars vs. current implementation; first
   `/openspec-propose` gets the resulting spec.
3. Spec → implement → verify (same style as step 2: build + real-browser proof).

## Open forks

- Payments (classifieds): leaning no-process initially.
- DMs: protocol / off-protocol / external.
- Labeler strategy: client-only vs. published.
- Mobile vs. web first.
