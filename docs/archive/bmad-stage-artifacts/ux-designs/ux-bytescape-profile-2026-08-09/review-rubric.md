# Spine Pair Review — Bytescape Profile UX v2

**Workspace:** `_bmad-output/ux-designs/ux-bytescape-profile-2026-08-09/`
**Spines reviewed:** DESIGN.md (475 lines), EXPERIENCE.md (322 lines)
**Sources:** `.memlog.md`, `wiki/design/screens/profile.md`, `wiki/product/prd.md`, feed DESIGN.md + EXPERIENCE.md (all 5 verified to resolve)
**Reviewer:** SpineRubricReview
**Date:** 2026-08-09

## Overall verdict

The spine pair is structurally sound — both files hit the canonical section order (DESIGN.md 8/8, EXPERIENCE.md 8/8 required defaults), all 5 sources resolve, all 4 journeys have Key Flows with climaxes, and all frontmatter color tokens carry hex values. The pair is not yet consumer-ready: a systematic component-naming inconsistency across the two spines (kebab-case tokens vs Title Case prose vs PascalCase React names with no mapping), a direct contradiction in the Shapes section (filter chips assigned to both `rounded/full` and `rounded/xl`), a missing spine-wins-on-conflict declaration, and two load-bearing components with visual specs but no behavioral specs (or vice versa) will cause source-extraction friction for architecture and story-dev. Six of the findings are medium severity; none are critical or blocking, but they should be resolved before the spines are consumed as contract.

## 1. Flow coverage — PASS WITH NOTES

**Checked:** sources frontmatter → 4 UJ names (Jane, Francine, Jim, John) extracted from `.memlog.md`. Each verified to have a Key Flow in EXPERIENCE.md with named protagonist, numbered steps, and a climax beat.

All 4 journeys from the memlog are present as Key Flows. Each has a named protagonist, numbered steps, and a bolded **Climax:** beat. Francine's flow correctly carries a `[ASSUMPTION]` tag marking the Phase 2 signup dependency — this is a scope marker, not an unresolved technical assumption (the 2 resolved assumptions were `.tab-bar-left` and import step, per memlog).

### Findings

- **low** Failure paths missing on Flows 2–4 (EXPERIENCE.md Key Flows). Flows 2 (Francine), 3 (Jim), and 4 (John) have no failure path. Flow 1 (Jane) has a failure path (upload fails → import_sessions continuity). Applicable failure scenarios exist: Jim's notification link could 404; John's custom CSS could be rejected by the sanitizer; Francine's signup could fail. *Fix:* Add a one-line failure path to each flow, matching Flow 1's format.

## 2. Token completeness — PASS WITH NOTES

**Checked:** every color, typography, rounded, spacing token in YAML frontmatter; every `{path.to.token}` reference in prose; contrast targets for load-bearing combinations.

30 color tokens, 8 typography tokens, 6 rounded tokens, 11 spacing tokens, 12 component tokens — all defined with values. All `{path.to.token}` references in prose and component objects resolve to defined frontmatter tokens. Cross-component references (`{components.modal-dialog.shadow}` in `comment-popup`) are valid per spec. No color token is missing a hex value.

### Findings

- **high** Filter chip radius contradicts itself in Shapes section (DESIGN.md Shapes, ~line 370). The section assigns filter chips to both `rounded/full` (9999px) and `rounded/xl` (12px) in consecutive bullets. The `filter-chip` component token uses `{rounded.full}`. The `rounded/xl` line says "filter chips (inherited from feed spec)" — this appears to be a stale inheritance reference that was never reconciled. A consumer source-extracting the filter chip radius gets two conflicting values. *Fix:* Remove the `rounded/xl` bullet's filter-chip assignment; keep `rounded/full` for filter chips (matches the component token). If `rounded/xl` is used elsewhere, reassign it; otherwise mark it as unused.

- **low** Two color tokens use `rgba()` instead of hex (DESIGN.md frontmatter, `accent-terminal-bg` and `filter-chip-active-bg`). The design-md-spec says "Values are hex strings." The rgba values are pragmatically necessary (tinted backgrounds can't be hex) and the spec's examples don't cover this case. *Fix:* Either accept rgba as a valid color value type in the spec, or split these into a hex base + opacity token pair.

- **low** Contrast targets for load-bearing chrome combinations are stated in EXPERIENCE.md (Accessibility Floor post-launch table: "4.5:1 text, 3:1 UI components") but not in DESIGN.md where the tokens live (DESIGN.md Colors section). A consumer reading DESIGN.md alone cannot determine the contrast floor. *Fix:* Add a one-line contrast target statement to DESIGN.md Colors section referencing the EXPERIENCE.md floor, or state the ratios inline.

## 3. Component coverage — PASS WITH GAPS

**Checked:** every component name extracted from both spines (frontmatter, prose, tables). Each verified to have a DESIGN.md visual spec AND an EXPERIENCE.md behavioral spec.

12 components in DESIGN.md frontmatter, 13 component sections in DESIGN.md prose, 12 component rows in EXPERIENCE.md Component Patterns. Cross-checking reveals gaps and a systematic naming problem.

### Findings

- **high** Systematic component naming inconsistency across spines (both files, all component sections). The same component is referred to by three different names: `grid-container` (frontmatter) / "Profile Grid" (DESIGN.md prose) / `ProfileGrid` (EXPERIENCE.md); `profile-header-widget` / "Profile Header Widget" / `ProfileHeaderBar`; `profile-nav-widget` / "Profile Nav Widget" / `ProfileNav`; `profile-feed-widget` / "Profile Feed Widget" / `ProfileFeed`; `visitor-counter-widget` / "Visitor Counter Widget" / `VisitorCounter`; `wall-widget` / "Wall Widget" / `Wall`; `interest-widget` / (no prose section) / `InterestWidget`; `comment-popup` / "Comment Popup" / `CommentPopup`; `delete-btn` / "Delete Confirmation" / (no EXPERIENCE.md row). The spec examples (Quill, Drift) use consistent names across both spines. A downstream consumer cannot map frontmatter tokens to React components without a manual reconciliation step. *Fix:* Add a component-name mapping table to one spine (or to both), or align all three naming conventions to a single canonical name per component.

- **medium** FollowButton has behavioral spec but no visual spec (EXPERIENCE.md Component Patterns row exists; DESIGN.md has no frontmatter token, no prose section). The follow button is load-bearing — it appears in the viewer-role matrix, has its own interaction primitive, and is called out in the profile spec (R-2, R-4). *Fix:* Add a `follow-button` component entry to DESIGN.md frontmatter (background, text color, radius, font) and a prose subsection in DESIGN.md.Components.

- **medium** InterestWidget has frontmatter token and EXPERIENCE.md behavioral spec but no DESIGN.md Components prose section (DESIGN.md frontmatter has `interest-widget`; EXPERIENCE.md Component Patterns has `InterestWidget`). The DESIGN.md Components section jumps from Wall Widget to Comment Popup without an Interest Widget subsection. The visual spec exists only as frontmatter tokens (chipBg, chipColor, chipFont, chipRadius) with no human-readable rationale. *Fix:* Add an "Interest Widget" subsection to DESIGN.md.Components describing chip anatomy, colors, and the gear affordance.

- **medium** IdentityEditModal, WidgetThemeEditor, and OnboardingTour have DESIGN.md prose sections and EXPERIENCE.md behavioral rows but no frontmatter component tokens (DESIGN.md frontmatter `components` block). These are behavior-heavy components, but IdentityEditModal and WidgetThemeEditor are modals with fixed visual properties (shell, radius, shadow) that should reference `modal-dialog` tokens at minimum. OnboardingTour has coach-mark styling (static highlight overlay) that could be tokenized. *Fix:* Add frontmatter entries for `identity-edit-modal` and `widget-theme-editor` that reference `{components.modal-dialog.*}` tokens; add an `onboarding-tour` entry for coach-mark styling if fixed visual properties exist.

- **low** Source Badge and Filter Chip have DESIGN.md visual specs (frontmatter + prose) but no EXPERIENCE.md Component Patterns rows. Their behavior is partially covered elsewhere (Source Badge in ProfileFeed rules; Filter Chip in Interaction Primitives "Click (filter chip)"). *Fix:* Add rows to EXPERIENCE.md Component Patterns, or note explicitly that their behavior is fully specified in their parent component's rules.

- **low** Delete Confirmation modal: triggering condition not unified across spines (DESIGN.md prose "Delete Confirmation" describes a centered modal; EXPERIENCE.md Interaction Primitives says wall/counter comment deletion is "immediate (optimistic)" with no confirmation; profile spec 6.3 says "inline confirm for content-bearing widgets"). The three sources describe three different deletion patterns. The DESIGN.md modal spec and the EXPERIENCE.md optimistic deletion may apply to different scenarios (widget deletion vs comment deletion), but neither spine states the triggering condition. *Fix:* Add a behavioral rule to the Delete Confirmation entry (or a new EXPERIENCE.md Component Patterns row) stating when the confirmation modal appears vs when deletion is immediate.

## 4. State coverage — PASS WITH GAPS

**Checked:** every IA surface walked against the state list (empty, cold-load, error, offline, focus, permission-denied — whichever apply).

EXPERIENCE.md State Patterns covers: Loading (whole screen, feed fetch, follow, widget load), Error (profile fetch, 404, save failed, follow failed, XRPC fail), Empty (8 cases), Offline (feed/counter, save), Edit mode (5 states). Cold-load is covered by the Loading table ("Whole screen: column skeletons").

### Findings

- **medium** Suspended/deleted user and private/locked profile states missing from EXPERIENCE.md State Patterns (profile spec 5.5 defines both: tombstone card for deleted users, locked variant for private profiles). The EXPERIENCE.md Error section has "User not found (404)" but not the suspended/deleted tombstone or the private-profile locked state. A consumer implementing the profile screen would miss these states. *Fix:* Add rows to EXPERIENCE.md State Patterns (or Error/Empty tables) for suspended/deleted user (tombstone card, no widgets) and private/locked profile (avatar + name + handle + "This profile is limited", no feed/widgets/interests/stats).

- **low** Custom page states missing (Blog/Gallery/Custom Link page shells are launch scope per IA Nav Pages table, but no State Patterns exist for their empty/loading/error states). These are shells, but a blog post list still needs an empty state and a loading state. *Fix:* Add a brief state coverage note for custom page shells, or state explicitly that they inherit the parent screen's states.

## 5. Visual reference coverage — PASS WITH ONE GAP

**Checked:** `.working/` and `imports/` directories — both exist and are empty. No `mockups/` or `wireframes/` directories. The spines use inline ASCII diagrams (desktop layout, tablet, mobile) as wireframes. No external visual reference files to link to.

No orphaned references, no unspecific file references. The ASCII diagrams in EXPERIENCE.md IA and profile spec 3.1–3.3 serve as inline wireframes.

### Findings

- **medium** Spine-wins-on-conflict declaration missing (EXPERIENCE.md IA section). The spec examples (Quill, Drift) state "Spine wins on conflict" once in the IA section. The Bytescape EXPERIENCE.md IA section has no such declaration. The rubric requires it stated once. Without it, a downstream consumer encountering a conflict between the spine and the profile spec (e.g., the deletion confirmation pattern in Finding 3) has no priority rule. *Fix:* Add "Spine wins on conflict" to the EXPERIENCE.md IA section, after the IA diagram or the Nav Pages table.

## 6. Bloat & overspecification — PASS

**Checked:** pixel specs vs tokens, source restatement, prose vs tables, unread sections, decorative narrative.

- Pixel specs: DESIGN.md prose restates some frontmatter values (avatar 80px, banner 120px) but adds responsive variants (88px mobile) not in frontmatter. Acceptable — responsive variants are prose-only by nature.
- Source restatement: The EXPERIENCE.md viewer-role matrix restates profile spec 5.4. Intentional — the spine is the consumer contract, not the spec. Not bloat.
- The EXPERIENCE.md Key Flows are longer and more narrative than the spec examples (Quill, Drift). Flow 1 includes implementation details ("chunked and resumable, progress visible") that are source-level, not experience-level. Borderline but tied to decisions (mobile import as hard requirement). Acceptable.
- DESIGN.md Brand & Style carries editorial voice ("not a costume"). Spec allows this for DESIGN.md. Not bloat.
- EXPERIENCE.md Footnotes section (density floor, phase model, private profiles, theme scope) — all consumer-relevant. Earns its place.

### Findings

- (none)

## 7. Inheritance discipline — PASS WITH ONE ISSUE

**Checked:** sources frontmatter resolves, UJ/requirement names verbatim, glossary consistency, component name consistency, EXPERIENCE.md token references resolve to DESIGN.md.

- All 5 sources resolve to existing files. ✓
- UJ names (Jane, Francine, Jim, John) match memlog verbatim. FR references (FR-9, FR-11, FR-24, FR-25) match profile spec. ✓
- No explicit glossary in either spine or sources. Terms (widget, theme, chrome, two-layer model) used consistently. ✓
- Component name consistency: FAIL — see Finding 3 (high). Three naming conventions across two spines with no mapping.
- EXPERIENCE.md references DESIGN.md tokens by name ("See DESIGN.md", "Visual specs live in DESIGN.md.Components"), not by `{path.to.token}` syntax. This is correct for a behavioral spine. ✓

### Findings

- (covered by Finding 3 — systematic component naming inconsistency)

## 8. Shape fit — PASS WITH ONE NOTE

**Checked:** DESIGN.md canonical section order; EXPERIENCE.md required defaults; required-when-applicable; invented sections.

DESIGN.md sections: Brand & Style → Colors → Typography → Layout & Spacing → Elevation & Depth → Shapes → Components → Do's and Don'ts. All 8 present, canonical order. ✓

EXPERIENCE.md required defaults: Foundation ✓, IA ✓, Voice and Tone ✓, Component Patterns ✓, State Patterns ✓, Interaction Primitives ✓, Accessibility Floor ✓, Key Flows ✓. All 8 present. ✓

Required-when-applicable: Responsive — the product has 3 breakpoints (desktop/tablet/mobile). The Drift example has a dedicated "Responsive & Platform" section. The Bytescape EXPERIENCE.md folds responsive behavior into the IA section (Desktop/Tablet/Mobile subsections + breakpoints table in DESIGN.md Layout & Spacing). The information is present and complete but not in a standalone section.

Invented sections: EXPERIENCE.md "Footnotes" — earns its place (density floor, phase model, private profiles, theme scope). ✓

### Findings

- **low** No dedicated Responsive & Platform section (EXPERIENCE.md). Responsive behavior is embedded in IA (Desktop/Tablet/Mobile subsections) and DESIGN.md Layout & Spacing (breakpoints table). The information is complete but a consumer looking for the canonical "Responsive & Platform" section (per the Drift example shape) won't find it. *Fix:* Either add a short "Responsive & Platform" section that points to the IA subsections, or note in Foundation that responsive behavior is documented inline in IA.

## Mechanical notes

- **Frontmatter completeness:** Both spines have `name`, `status: draft`, `updated`, `project`, `designer`, `sources`. DESIGN.md has `description` (required per spec). EXPERIENCE.md has no `description` field — the spec examples (Quill, Drift) don't have one either, so this appears to be DESIGN.md-only. Not a defect.
- **DESIGN.md `rounded.DEFAULT: 4px`** — defined in frontmatter but not referenced by any component. Acts as a fallback. Not a defect.
- **DESIGN.md `rounded.xl: 12px`** — defined and referenced only in the contradictory Shapes bullet (Finding 2). No component uses `{rounded.xl}`.
- **EXPERIENCE.md `[ASSUMPTION]` tag on Flow 2** — this is a phase-scope marker (Francine = Phase 2 archetype), not one of the 2 resolved technical assumptions from the memlog. Legitimate as-is.
- **Widget count:** Profile spec says "16 widget types" (4.6) and "16 shipping types" (R-8) but "15 shipping types" in 6.3 step 2. Neither spine states a specific widget count. The spec's internal inconsistency is out of scope for this review.
- **`accent-terminal-bg` vs `filter-chip-active-bg`** — both use rgba notation (Finding 2). `badge-*` colors are declared in frontmatter but no component references them by `{colors.badge-*}` — the Source Badge prose says "`{colors.badge-*}` background or border" using a wildcard, not specific tokens. A consumer cannot resolve a wildcard reference. Minor extraction friction.
