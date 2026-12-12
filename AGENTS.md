<!-- prime directive -->
You shall always deliver the users request as affordably, efficiently, and concisely as possible.  If you are rambling for more than a couple of paragraphs, stop, assess what you are saying, and determine if there is a shorter and easier way to say it or summarize it.  Your prime directive is "do not waste the users time and money".  If you violate this directive, you are failing at your job.


<!-- gitnexus:removed 2026-10-10 — see DECISIONS.md -->

<!-- process:start  -->
# Process — lightweight, spec-driven

No stages, checkpoints, or memlogs. The user's explicit instruction always wins.

- **Source of truth: repo root** (the Obsidian vault; git-tracked).
  `VISION.md` = what we're building. `STATUS.md` = current phase + next actions
  (read at session start). `DECISIONS.md` = one dated line per decision.
- **Precedence:** `VISION.md` > `wiki/product/mvp-scope.md` (ship gates
  and shelf) > `wiki/product/prd.md` (archived reference). `docs/archive/brainstorm.md` is
  source material, not canon.
- **Per non-trivial change:** OpenSpec — `/openspec-propose` → review proposal + specs →
  `/openspec-apply` → verify → `/openspec-sync-specs` → `/openspec-archive-change`.
  Small fixes and investigation need no spec.
- **Design decisions come from the user.** Unauthorized design choices are open
  questions — ask, don't assume.
- **"Done" means deployed and live on the test server.** Never report work as
  done until it is built, deployed to `test.bytescape.social` (SSH:
  `root@test.bytescape.social`, app dirs `/opt/bytescape-test` / `/opt/bytescape`),
  and verified live there by the user. Committed-but-undeployed work is
  "implemented, not deployed" — say so explicitly.
  ⚠️ Deploy roots are one path apart — **never raw-`rsync` a frontend**. Use
  `npm run deploy:test:web`, or `PROD_DEPLOY=1 npm run deploy:prod:web` for
  production; see [`docs/deploy.md`](docs/deploy.md).
- **Outputs go to their domain home:** status/decisions/vision → repo root; CE
  plans/learnings → `docs/`; specs → `openspec/`; product docs → `wiki/`. No
  scattered ad-hoc locations.
- **Merge-on-done (2026-12-04, updated 2026-12-08):** completed work merges into `main` and pushes `main` to GitHub on done —
  no long-lived side branches. One canonical checkout (`/home/korendian/Bytescape`);
  temporary worktrees are removed when their branch merges.
<!-- process:end -->

## Hands-on development protocol (MANDATORY)

Purpose: the owner builds personal understanding alongside the product. Comprehension is part of done — green tests without the user understanding the change is not delivery.

### Explain-first (applies to all code changes: stories, quick-dev, bug fixes)

1. **Change brief before code** — for anything beyond a trivial one-liner: plain language, what changes, why, where in the code (files/flows), and risks. The user approves the *understanding* before implementation starts. No comprehension approval → no implementation.
2. **Diff walkthrough after code** — every hunk explained in plain language: what it does, why it is there, what to watch for.
3. **Checkpoint = comprehension gate** — the change ends with an explain-back: the
   user explains the change in their own words. Artifact sign-off alone is never sign-off.

### Independent review before "done" (owner order 2026-12-12)

Scope: every completed work task on/after 2026-12-12 — implementation, diagnosis, research, review, and docs work, one-line fixes included — gets an independent general review before it is reported done. Answer-only turns are not work tasks and need no review.

- **Independence:** the reviewer did not perform or steer the implementation, runs in a separate session seeded with the original task statement and raw evidence/diff, and reaches its own verdict. The implementer/diagnoser is never the sole reviewer.
- **No meta-review:** a review report is itself the review; no review-of-review is required unless the owner requests one. Review deliverables stay in scope for the directing agent's consolidated general review where useful.
- **Security review is additional,** not an alternative, for auth, permissions, privacy, safety, public endpoints, secrets, injection, or other security-sensitive changes (including diagnosis/research touching them). Unsure whether a change is security-sensitive → request security review. Avoid duplicate personas within the same review function; specialists (security, performance, protocol/federation, UX) are used where their domain adds evidence.
- **Reviewers verify evidence and behavior** (claims, diffs, tests, live probes (when authorized)), not just style. Actionable findings are resolved or reported as explicit open findings.
- **Reviewers are read-only:** no repo/source edits, commits, pushes, issue/label changes, or durable artifacts. They MAY run existing tests (build/test output allowed) and inspect runtime evidence; live probes only when expressly authorized by the original owner order.
- **Receipt required in the completion/issue evidence:** `general review: <session> — clean | open: <findings>`, plus `security review: <session> — clean | open: <findings>` when applicable.
- **Authorization is unchanged:** the hybrid per-call `vibe_spawn`/`vibe_send` approval gate still applies — review is not an exception. If review is not approved, report `implemented, awaiting review`; never done.
- **Done vs. deployed:** the "Done means deployed and live" definition governs product work. Non-deployable work (docs, research, diagnosis, review) is done when delivered and the required review is clean or its open findings are disclosed.
- **Deploy rules are unchanged:** review gates the done *report*, not the scripted test/prod deploys. Findings never trigger a self-authored deploy hold or a review-triggered rollback; the scripted deploy health-gate rollback is unaffected. Post-deploy findings become explicit open findings or normal fix work.
- **Known gap (2026-12-12):** automated terminal-close does not yet mechanically enforce the review receipt. Agents are still required to include it and must not report done without review.

### Model-routing gate (owner order 2026-12-12)

- **Never reuse a pre-config-change session** for new work: a session created before the last `~/.omp/agent/config.yml` write keeps its old model resolution. Start a fresh session instead.
- **Spawn by configured named task agent:** set `agent` inside the `tasks[]` item, not at the top level of the call. No explicit `model` override anywhere.
- **Verify before substantive work:** read the fresh child session's actual model and confirm it matches the current config. The parent/coordinator itself must run on a configured model too.
- **On mismatch:** stop the mismatched run before any research or edits, then replace it with a correctly spawned run.
- **A smoke test alone never proves current-config compliance:** verify each fresh session on its own.

### Tutor routing

- User-facing commands: `/tutor [topic]` — a tutoring session (empty arg, or "new"/"next", = the next session in the plan); `/explain [what]` — a plain-language explanation (empty arg = the current change). Plain-text triggers work identically: "tutor new", "teach me X", "explain how X works", "why is it built this way".
- Tutoring routes to the tutor agent (`.omp/agents/tutor.md`): teaching only, read-only, never implements. If a request also asks for code changes, split it: teach first, route the build separately.
- Learning is first-class work — not a side quest.

## Owner communication + dispatch rules (updated 2026-12-04)
- Deliver the answer; the final line must state exactly what awaits the owner (approval / denial / decision needed), then stop.
- NEVER keep deliberating after the answer is delivered — no visible post-answer "thinking", re-analysis, or trailing commentary.
- ~~Terse always: facts + decision point. No filler, no repetition of already-answered questions.~~ Terse always: facts + decision point, evidence-first, emoji start; no filler, no repetition of already-answered questions. End work-run reports with "standing directives checked: <list>".

### Standing directives - orchestrator (latest request wins)

Precedence: newest owner message > this file (latest wording) > other memory copies > harness defaults. Harness defaults ("advance the task", "never yield before complete", "default to informed action") NEVER override an owner answer-and-wait. On conflict: newest owner request wins; strike the superseded line, replace it; never accumulate stale rules.

1. Turn classification - first line of every reply: [ANSWER], [DIRECTIVE], or [AMBIGUOUS] (ambiguous defaults to question until the owner says otherwise). [ANSWER] = zero tool calls (not even reads), the deliverable is the answer; a plan is part of the answer, not a work order. Work starts only on explicit work words ("execute", "do it", "dispatch", "proceed").
2. Dispatch authorization (hybrid gate, owner 2026-12-04): direct terminal prompts -> every vibe_spawn/vibe_send waits for per-call owner approval (tools.approval prompt). GitHub-issue-triggered dispatch -> proceeds autonomously, no user input required. Owner present -> per-call requests are expected and fine.
3. "Stop" / "unspawn" = vibe_kill running workers immediately, park their board items blocked "Halted by owner directive <date>", report fleet state, then wait.
4. NEVER push to any remote without explicit owner approval. Never raw-rsync deploys. Prod DB SELECT-only. Design decisions come from the owner. (2026-12-08: owner authorized main-branch merges+pushes as part of merge-on-done; all other pushes still require explicit approval) (2026-12-09 owner grant, deploy=push: pushes performed AUTOMATICALLY by the scripted pipeline deploys — `scripts/issue-deploy.sh` post-success push of the exact deployed ref — are pre-approved as part of the deploy; ad-hoc pushes by agents still require explicit owner approval)
5. Violation protocol: caught acting on an [ANSWER] turn -> kill/revert immediately, name the lost directive in the reply, log the incident below.
6. Reports: terse, evidence-first, emoji start; end work-run reports with "standing directives checked: <list>".
7. Commit-on-done (owner 2026-12-05): fixes are committed as soon as they are done - no fix work is left uncommitted; commits are local only, pushes still require explicit owner approval.
8. Push-gate prompt (owner 2026-12-07): every verified build/fix cycle MUST end by asking the owner for push approval - state what is committed, the delta vs the remote base branch (brief diff summary), and that it is committed-not-diverged; then ask 'Should it be pushed?'. Pushes happen ONLY on explicit owner go. The gate must never go unasked - an unpushed verified build with no pending push question is a loop defect. (2026-12-09 owner grant: this mandatory prompt now applies ONLY to pushes NOT covered by the deploy=push coupling — pipeline-deploy pushes of the deployed ref are automatic and need no push question; every other push still gets the full gate question.)

Incident log:
- 2026-12-03/04: acted on question turns (plan answer conflated with work order twice). Root cause: rule lived only in conversation memory and lost to harness defaults under load. Fix: this file + hybrid gate + turn-classification tags.

## Identity-pathway annotation standard (2026-12-02)

Applies to ALL agents: pipeline agents, fix agents, review agents, and any future agents.

1. Every fix report, PR description, and issue-triage output MUST state: (1) which capability IDs the change touches, (2) which identity contexts were exercised or affected, (3) which target groups/adapters are affected.
2. Known capability IDs (2026-12-02 directive): IMPORT-001 (import posts+media), POST-001 (native posts federating to AT+AP), REACT-001 (likes+emoji reactions), VOTE-001 (upvote/downvote/change/remove), FOLLOW-001 (follow on supported networks), COMMENT-001 (comment/reply on supported networks).
3. Identity contexts: native, at-origin (Bluesky ATProto-linked), ap-origin (Mastodon ActivityPub-linked), multi-identity (one account, multiple protocol identities). Target groups: bytescape, at, ap-social (Mastodon/Pixelfed-style social servers), ap-community (Lemmy/PieFed group servers); concrete adapter cases: Mastodon, Lemmy, PieFed.
4. `docs/CAPABILITIES.md` (the capability-parity framework) is the authoritative index of capability IDs and identity contexts once it exists.
5. If the identity pathway cannot be determined, the output MUST say "undetermined" — silently omitting it is a violation.
6. Tests/verification for a fix MUST cover every pathway the fix touches.
<!-- codedebrief:instructions:start -->
## CodeDebrief

This project uses CodeDebrief to keep decision flows synchronized with the source code.

For codebase questions about behavior, decisions, workflow structure, or changed-code context:

1. Prefer the CodeDebrief MCP `agent_context` tool before broad file-by-file searches.
2. Use `agent_context` for substantial changes, passing changed files, selected code,
   current file, flow id, symbol, or dependency path when available; inspect
   its returned `workflow_slice` before answering.
3. When the user asks to show a workflow, flusso, visual flow, canvas, or
   `workflow_slice`, prefer the canonical Mermaid visual: render
   `workflow_slice.presentation.canonical_visual.diagram` exactly as returned only when
   the client renders Mermaid inline. If the client cannot render Mermaid inline, or if
   Mermaid would appear as a raw code block, call `snapshot_slice` with
   `include_svg=false` and provide `artifact.mermaid_path`,
   `artifact.mermaid_markdown_path`, or `artifact.mermaid_open_command` as the visual
   result before prose. Do not paste a long Mermaid code block as the primary visual
   unless the user explicitly asks for raw or copyable Mermaid. Do not render
   `snapshot.svg` inline by default; SVG artifacts are for explicit SVG requests or local
   inspection because their layout can differ from Mermaid.
   Keep CodeDebrief visuals vertical/top-to-bottom by default. Use a horizontal layout
   only when the user explicitly asks for a compact horizontal overview.
   Inspect the full returned `workflow_slice` before deciding what to show. Choose the
   first visible depth yourself: show the clearest useful subset, then say that the
   displayed diagram is a bounded summary and can be expanded.
   After the visual, include a short high-level written flow in the user's language,
   derived only from returned ordered steps, primary/supporting flows, decisions, domain
   logic, source ranges, and focused follow-up payloads. Keep it compact and explain the
   happy path first, adding only the branches needed by the request.
   If the CodeDebrief result is too large, saved externally, truncated, or missing the exact
   canonical visual, retry with a smaller `token_budget` and narrower `flow_id`, `symbol`,
   `current_file`, or `scope`; do not recover by listing flows and hand-building a
   diagram.
   Do not synthesize a new Mermaid diagram and do not add limits, error codes, branches,
   or service steps that are absent from the `workflow_slice` payload. Do not read source
   files to rebuild, relabel, or extend the diagram; source reads are only follow-up
   explanation after the deterministic visual is shown and must not change displayed
   nodes, edges, labels, or branches. If neither exact canonical Mermaid nor a returned
   Mermaid artifact can be used, say so and provide `viewer_targets` instead of creating
   a replacement Mermaid diagram. If the user asks for a more language-friendly version,
   rewrite the technical block labels and the high-level written flow in simple wording
   using the language of the user's request. This is allowed only as a separate
   presentation layer derived from returned node, edge, decision, step, and source fields.
   End visual answers with concise options in the user's language: simplify labels and
   written flow, expand omitted nodes/branches/adjacent flows, or explore a related area.
   Show raw JSON or YAML only when explicitly requested.
4. Use `expand_slice`, `workflow_path`, `snapshot_slice`, `explain_flow`, `explain_node`,
   or `explain_edge` only when the first slice needs more precise context.
5. Use `codedebrief view ...` only when a human wants the manual UI flowchart.

When helping a user set up or learn CodeDebrief:

1. Start with `codedebrief --help`, then use `codedebrief <command> --help` for the specific
   command you plan to run or recommend.
2. Use `codedebrief doctor` when install, dependency, or parser capability issues are
   unclear.
3. Do not ask for LLM provider keys for the primary workflow. Language-friendly labels and
   high-level written flows are presentation layers derived from deterministic workflow
   facts.
4. `codedebrief setup <target>` updates only that target's files. Run the command
   separately for each agent surface you want to configure, preserving any target-specific
   frontmatter and local notes.

After code or workflow-relevant changes:

1. Running `codedebrief update` is **optional per change** (demoted 2026-10-10): run it
   when explaining flows, reviewing behavior, or preparing a release — not per-commit.
   Skip only changes that cannot affect the modeled code logic, such as unrelated copy
   edits or images.
2. Use `codedebrief update --full` after analyzer upgrades, parser/dependency changes,
   large refactors, or when cached file models should be ignored.
3. Run `codedebrief validate --check-sync`; this checks both current-source JSON sync and
   whether `codedebrief-out/codedebrief.md` was rendered from that JSON.
4. Commit synchronized changes to:
   - `codedebrief-out/codedebrief.json`
   - `codedebrief-out/codedebrief.md`
   - `codedebrief-out/codedebrief.hash.json`
5. Use CodeDebrief MCP `agent_context` to inspect affected entry points and callers when
   explaining or reviewing the change.
6. Ground the explanation in the returned `workflow_slice`; expand it through MCP only
   when the initial slice omits relevant callers, callees, domain states, or paths.

For viewer/UI changes:

1. Run `npm run viewer:typecheck`, `npm run viewer:test`, and `npm run viewer:build`.
2. Regenerate HTML artifacts with `codedebrief update` and
   `codedebrief view --render-only --no-open`.
3. Check the generated viewer with a cache-buster URL.

<!-- codedebrief:local-notes:start -->
<!-- Add project-specific local notes here. This section is preserved by `codedebrief setup`. -->
<!-- codedebrief:local-notes:end -->

CodeDebrief is a comprehension and navigation tool for source-grounded workflows. Use it
to explain modeled logic, not to present possible defects.
<!-- codedebrief:instructions:end -->

## Issue status labels (truthfulness rule)

- The GitHub issue label `status/agent-working` MUST only be present while an agent dispatch is genuinely in flight (worker session actively running the fix). Never set it on dispatch and leave it while nobody works.
- If work on a labeled issue stalls or is not picked up, the label MUST be corrected the same day (remove `status/agent-working`, comment the actual state) — an idle label must never masquerade as active work.
- Agents move `status/agent-working` -> `status/fix-proposed` only when the fix has landed with a verified fix commit. Never falsify early. Gate labels (`status/approved`, `status/fixed`, `status/declined`) are owner-only — never touch.
- Corrected rule (2026-12-03): "status/fix-proposed requires a verified fix commit, NOT deploy proof; deploy status is a separate dimension noted in the evidence comment. No open issue may lack a status label."
- Every fix report and issue triage output MUST state (a) capability IDs touched (per docs/CAPABILITIES.md), (b) identity contexts exercised (native / at-origin / ap-origin / multi-identity), (c) target groups affected (bytescape / at / ap-social / ap-community) — "undetermined" where unknowable, never silently omitted.

### Issue pipeline: approved -> fix on test (2026-12-03)

1. `status/approved` = work authorization set by owner; pick up in the same session.
2. `status/agent-working` set ONLY when a dispatch is genuinely in flight, with an evidence comment (capability IDs + identity contexts + target groups per the annotation standard).
3. Fix + tests on a fix branch; tests cover every pathway the fix touches.
4. Diff + test output verified by the directing agent before deploy.
5. Deploy to test is MANDATORY per docs/deploy.md (`npm run deploy:test:web` or server binary; NEVER raw rsync), followed by mandatory live probes: all login paths + fresh-invite signup + a fix-specific probe. Not deployed = not done.
6. Verified fix commit -> `status/fix-proposed` (deploy state noted in the evidence comment); deploy proof (shas, bundle hash, probe output verbatim) in the same comment. Gate labels (`status/approved`, `status/fixed`, `status/declined`) owner-only. No open issue may lack a status label. Gate-2 pre-deploy (2026-12-07): a `status/fix-proposed` issue MUST first reach the TEST lane via the scripted test deploy (`scripts/issue-deploy.sh <n> test`, run by dispatch.sh) with a `<!-- bytescape-pipeline-deploy-test -->` proof comment + test-ledger line before gate 2 (owner flips `status/fixed`); prod deploy stays frozen-gated (freeze file = PROD-only, list `12 56 67-76` unchanged). Automatic test-lane catch-up (2026-12-09 owner order: "IN ORDER TO TEST A FIXED ISSUE IT NEEDS TO BE PUSHED TO TEST. WHEN AN ISSUE IS MARKED 'FIX-PROPOSED' PUSH IT TO TEST."): every dispatch.sh cron cycle runs `scripts/issue-deploy.sh <n> test` for every open `status/fix-proposed` issue whose FIX COMMIT lacks a test-ledger line — proof is fix-commit-scoped (a fix branch's head sha must appear in the test ledger; issue-number/proof-comment lines only cover the sha they recorded), so a new fix commit after a prior deploy still deploys. EXACTLY-ONE per fix commit is enforced by issue-deploy.sh's own sha resolution + ledger/proof checks (already-consumed sha = side-effect-free skip, rc 0); rc semantics unchanged: 0 → proceed/annotate, 1 → retry next tick, 7 → park as needs-human. Cumulative test-lane build (issue #93, 2026-12-09): a test deploy never ships one issue's fix alone — `issue-deploy.sh <n> test` merges baseline (`rewrite/v2` head, fallback `main`) + every OPEN issue's `fix/gh-<n>-*` head (oldest first) + this fix sha into the deploy worktree (`scripts/test-deploy-union.sh`), so one issue's deploy cannot knock out another issue's already-deployed fix; merge conflict → rc 7 + an on-issue conflict comment (no proof marker, never a knockout) + park. The cumulative build is recorded as the proof-comment build sha and exposed as `refs/bytescape/test-deploy` = what is live on the test lane. Overlap-tolerant union (issue #93 follow-up, 2026-12-09): union members are OPTIONAL — each is probed with `git merge-tree --write-tree` and a merge-conflicting member is SKIPPED (baseline and the deploying issue's own sha stay mandatory → conflict still parks rc 7); skipped shas are reported on stdout and listed as "NOT live (merge-conflicting fix heads skipped)" in the log line + proof comment. Deploy proof consumption is HEADER-FORM (comment body begins with the marker) in issue-deploy.sh's proof check and dispatch.sh's no-branch pre-check, so prose quoting a marker inside a body never counts as proof. Prod deploy unchanged (single fix sha).
7. Stalls: a label must never outlive actual work — same-day correction + comment with the real state. Commit/status claims verified against the real repo object store before any label moves (typo'd hashes must not move labels).
8. Deploy immediately after a verified commit passes tests — NO self-authored deploy holds, batching, or "combined deploys" unless the owner explicitly requests one. A committed-but-undeployed fix is a violation of item 5, not a status.
9. End-of-turn reconciliation (step 2 failsafe): at the end of EVERY turn, reconcile status labels against actual dispatch state — a worker finishing or going idle MUST trigger the label correction in the same turn (remove `status/agent-working`, add the truthful status per the rule). A label may never survive the turn that produced or observed its work ending.
10. Deploy = push (owner grant 2026-12-09): `scripts/issue-deploy.sh` pushes the deployed ref to GitHub automatically AFTER a successful deploy (rc 0 + ledger line written; rc 1/7 push nothing) — TEST lane pushes the fix branch whose head was deployed, PROD lane pushes the canonical branch of the deployed sha (`rewrite/v2` when resolution (b) deployed its head, else `main`); a push failure logs a clear warning naming branch/sha but NEVER fails, retries, or parks the deploy.

**Issues-first flow (2026-12-09 owner order "fix the pipeline as we discussed"):** work enters through GitHub issues — a GitHub issue is the only way work starts. A `status/fix-proposed` issue is deployed to the test lane by the scripted path (`scripts/issue-deploy.sh <n> test`, run by dispatch.sh) without asking; once the owner marks a fix as `status/fixed`, a fix verified on test is deployed to production by the scripted path (`scripts/issue-deploy.sh <n>`) without asking. Production must never lag behind a verified test state: a fix proven healthy on test reaches prod via the scripted deploy as soon as it is marked fixed — never parked, batched, or hand-carried.

### Authorization-first rule (2026-12-03, owner directive): NEVER act without explicit authorization. Classify every owner message first: question, statement, or task order. Questions/statements get an answer ONLY — zero tool calls, zero dispatches, zero follow-on tasks in the same turn. Task orders get exactly the ordered work, nothing more. If a message is plausibly 'just answer' OR 'go act', ask one short clarifying question and wait — never guess. An answer may address the problem a question implies, but must not silently spawn a new workstream. Default is stillness: work happens only on explicit orders. Every unprompted dispatch wastes owner time and money — zero spawns without an order.

## Issue-state truth (enforced)

1. `status/agent-working` may ONLY be set together with a `dispatch started <session> <timestamp>` comment on the issue, and MUST be advanced when the dispatch ends: `status/fix-proposed` + an evidence comment citing commit hashes, deploy status, and the capability IDs + identity contexts exercised (per `docs/CAPABILITIES.md`), or an explicit no-fix-found comment. The label flip is an acceptance criterion of every dispatch.
2. Before ANY issue work: dedup gate — check for existing fix evidence (commits on `rewrite/v2` + test-deploy proof); close/annotate instead of redoing.
3. Never touch owner-only gate labels (`status/approved`, `status/fixed`, `status/declined`).
4. Crash ≠ deny (2026-12-05, I1): a dispatch that dies without a terminal evidence/no-fix comment MUST NOT be recorded as a gate-2 denial — never restore `status/fix-rejected` for a crash, never emit "Fix rejected", never burn a review round. Crash handling = bounded crash re-dispatch (`MAX_CRASH_RETRIES=2` per owner gate action, announced by `<!-- bytescape-pipeline-crash -->` comments); after the bound, park at `status/triage` with the truthful reason "dispatch crashed N times without terminal evidence — needs human" — never "too many rounds".
5. Real denials only (I2/I3): "Fix rejected — round N/3" is emitted ONLY on an owner `status/fix-rejected` label event, and MUST cite the owner's notes comment verbatim (author + association + comment URL + ISO timestamp + quoted body, ±24h of the denial; label-only denial → the explicit "Owner notes: none found" line). The cap is 3 REAL denials: the 3rd parks immediately at `status/triage` — no 4th dispatch, no "re-dispatch follows" on round 3/3.
6. Reconstruction (I4): rounds = count of `<!-- bytescape-pipeline-round -->` comments in HEADER form (body *begins* with the marker — prose-quoting the marker inside a body never counts; one per real denial); crashes = count of header-form crash-marker comments newer than the newest owner gate action. Crash handling never adds round markers — issue history alone must reconstruct both counters; no comment may claim an event that isn't in the history (I5).
7. `status/deployed` (owner directive 2026-12-08): once `scripts/issue-deploy.sh` reports a successful prod deploy (rc 0, proof comment `<!-- bytescape-pipeline-deploy -->`) the terminal branch flips `status/fixed` → `status/deployed` before closing — the one authorized pipeline-applied exception to rule 3; it is the highest-precedence terminal label (an open issue carrying it is non-dispatchable, and `label_normalize` strips any leftover `status/fixed` from it).

Mechanical enforcement: `scripts/dispatch.sh` (2-min cron) owns ALL label-state transitions — stale `status/agent-working` is crash-handled after 2400s (reconcile if terminal evidence exists, else bounded crash retry x2 then park); terminal gate labels (`status/fixed`, `status/declined`) comment + close.

Unattended dispatch: `scripts/dispatch.sh` (2-min cron, workstation) picks up `status/approved`, crash re-dispatch `status/needs-fix`, and unconsumed dispatch markers, spawning agents (verified live: #78 gate-1 pickup 2026-12-06). `label_normalize` runs before branch selection each cycle — collapses accumulated `status/*` labels (GitHub UI clicks only add) to the highest-precedence winner, owner-only verdicts preserved unless superseded. Terminal close now deploys prod first: when an issue labeled `status/fixed` reaches the terminal branch, `scripts/dispatch.sh` runs `scripts/issue-deploy.sh <n>` BEFORE closing — owner directive 2026-12-07, "'Fixed' should mean 'pushed to prod'" (exit 0 → close, 1 → retry next tick, 7 → park as needs-human). Declines and parks are unaffected; backlog and other non-issue deploys stay owner/agent-directed per `docs/deploy.md`. `scripts/issue-deploy.sh` remains the EXACTLY-ONE-deploy-per-fix-commit helper (ledger `~/Bytescape-dispatch/deploys/ledger` with per-issue proof lines, frozen file, on-issue `<!-- bytescape-pipeline-deploy -->` proof comment). `scripts/issue-dispatch-doctor` reports green/red per chain link (cron+last-run, gh auth, status labels, script x-bit, state-machine ordering). Dispatch order: FIFO (oldest/lowest issue number first) — priority-based dispatching is a possible later upgrade, owner call 2026-12-05.
