---
updated: 2026-10-10
---

# Status

**Current phase:** Feed refocus — design session (chips/lenses/stars vs. existing implementation).

## Where things stand

- **Stack:** New Hetzner VPS (`46.62.132.214`) serving durable OAuth client metadata via
  Caddy static (proven 200 with app stopped); app active, schema complete. Bluesky OAuth
  works end-to-end from the local demo. Local dev stack: `cargo run` + `npm run dev`.
- **Code:** Step-2 demo blockers shipped (`fa26b5d`, `247cae0`). Both trees build green.
  Remaining roadmap: step-3 landmines (security stubs, real migration tooling),
  step-4 dead-weight cut (~6.5k lines), step-5 feed consolidation + media-first.
- **Process:** BMAD retired (no stages/checkpoints/memlogs). OpenSpec = planning layer
  (`openspec/changes/<name>/`); **Compound Engineering = implementation layer**
  (v3.30.4; artifacts under `docs/`; `compound-packs/bytescape/` enforces VISION
  principles). The **repo root is the Obsidian vault**; canon notes live at root.

## Next actions

1. **Feed design session** — chips/lenses/stars vs. current implementation map; then
   `/openspec-propose` with the resulting spec.
2. Spec → implement → verify (same style as step 2: build + real-browser proof).
3. Backlog: step-3 landmines (security stubs, real migration tooling), step-4 dead-weight
   cut (~6.5k lines).

## Open forks

**All forks resolved 2026-10-10** — see `docs/plans/2026-10-10-0935-feat-open-forks-resolution-plan.md`:
classifieds fee model, phased messaging, labeler posture, web-first platform.
Remaining research item: Roomy lexicon model (gates the messaging spaces phase).
