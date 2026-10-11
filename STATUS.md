---
updated: 2026-10-11
---

# Status

**Current phase:** Feed hardening — NSFW default-off + full ActivityPub purge; production on hold (localhost:1420 is the working surface).

## Where things stand

- **NSFW default-off (2026-10-11):** feeds drop NSFW content unless the user opts in via
  the 🔞 toggle in the profile toolbar; blur+reveal stays when shown. appview_posts
  `labels`/`has_media` columns completed — the firehose consumer's inserts had been
  failing silently, leaving the appview empty and label filters dead (migrations 056/057).
- **ActivityPub fully purged (2026-10-11):** 8 backend routes + 4 modules, all frontend
  API methods, live mastodon.social calls, UI surfaces. Importers and imported-history
  rendering kept by design. Deferred: native AP integration (assessment in DECISIONS).
- **Production:** bytescape.social serves SPA + API + OAuth metadata (verified from the
  box) but fails in the owner's browser — held by call; resume with cache-header fix
  (`Cache-Control` on index.html/assets) as the first hypothesis.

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
