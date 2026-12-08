# Bytescape Ticket Pipeline — Design Proposal

Status: **v1 implemented** on branch `ticket-pipeline/v1` (see §8 for the file map); v2 still design-only. Grounded 2026-11-30 (GitHub API + intake page crawl); tangled facts from external research (director-verified, cited inline).

---

## 1. Plain-language summary (read this first)

**What this is.** A pipeline for user-reported bugs/ideas: a user files a ticket → you review and approve it (gate 1) → an AI agent fixes it → you review the fix and approve or send it back with notes (gate 2) → it loops until genuinely fixed. Everything that *can* run itself does; every fix passes through you, both before work starts and after the agent claims it's done.

**What changes.**

- Tickets get an explicit state, carried by labels (`status/triage → approved → agent-working → fix-proposed → fixed | fix-rejected`), instead of the current pile of 18 unlabeled open issues.
- Approving = flipping a label; that flip can automatically dispatch the agent. Denying = a notes comment + label flip back to the agent.
- GitHub stays the public ticket surface; GitLab `rewrite/v2` stays the code source of truth; a `gh-<N>` convention ties them together.
- End state (v2): tickets move to tangled's native issue tracker (`org.tangled.track.ticket`), the repo mirrors to tangled, and filing happens natively inside the Bytescape app over ATProto.

**Why.** Intake already works (18 issues filed through the web form), but there is zero state, zero automation, and no bridge from a GitHub issue to a fix in the dev repo. This document specifies that bridge, staged so v1 works today with no new infrastructure.

**What it does NOT change yet.** The intake page itself (same form, same GitHub filing); the GitLab dev workflow (MR + existing `.gitlab-ci.yml` unchanged); the 18 existing issues (see §6); GitHub as the live tracker until the tangled cutover; no code, workflows, or labels are created by this document.

---

## 2. v1 — GitHub-native (works today)

### State machine

```
(new issue, no status label)
    │ owner adds status/triage            ◄── GATE 1 (approve up front)
    ▼
status/triage ──deny──► status/declined   (owner comment = notes; terminal)
    │ approve
    ▼
status/approved
    │ label-triggered workflow dispatches agent
    ▼
status/agent-working
    │ agent: branch + MR/PR + template comment + flips →
    ▼
status/fix-proposed ──► scripted test deploy ──► ◄── GATE 2 (review the fix)
    │           (issue-deploy.sh <n> test: test lane web+backend,
    │            <!-- bytescape-pipeline-deploy-test --> proof comment +
    │            test-ledger line — required BEFORE gate 2, 2026-12-07;
    │            prod deploy after gate 2 stays frozen-gated; freeze file
    │            is PROD-only, prod-gate frozen list `12 56 67-76` unchanged)
    │ approve: owner merges, closes → status/fixed
    │ deny: owner comment = notes, flip → status/fix-rejected
    ▼                                        │
status/fixed ──► deploy (issue-deploy.sh) ──► closed
                                   status/fix-rejected ──► back to status/agent-working
```

Rules: exactly one `status/*` label at a time; gate labels (`approved`, `fixed`, `declined`) may only be set by the owner — agent workflows are restricted to `agent-working`, `fix-proposed`, `fix-rejected`.

Round/crash semantics (fix 2026-12-05, invariants I1–I5):

- **Cap = 3 REAL owner denials.** "Fix rejected — round N/3" is emitted ONLY after an actual owner gate-2 denial (`status/fix-rejected` label event set by the owner). Each round comment MUST cite the owner's notes comment verbatim — author, association, comment URL, ISO timestamp, quoted body (±24h window around the denial; label-only denial gets the "none found" truth line). Canned "see the most recent comment" text is forbidden (I2/I5).
- **The 3rd real denial parks immediately** at `status/triage` with "three review rounds spent": NO 4th dispatch, NO "Returning to the agent — re-dispatch follows" on round 3/3 (I3).
- **Crash ≠ deny.** A dispatch that dies without a terminal evidence/no-fix comment never sets `status/fix-rejected`, never emits a "Fix rejected" comment, and never burns a review round. Reconcile handles it as a bounded **crash re-dispatch**: up to `MAX_CRASH_RETRIES=2` retries per owner gate action, each announced by a `<!-- bytescape-pipeline-crash -->` comment that also carries a dispatch marker; after the bound, park at `status/triage` with a truthful "dispatch crashed N times without terminal evidence — needs human" reason — never "too many rounds" (I1).
- **Reconstruction rule (I4):** round count = number of `<!-- bytescape-pipeline-round -->` comments in HEADER form (body *begins* with the marker — an agent prose-quoting the marker inside a body never inflates the count; one per real denial, dedup keeps it at one); crash count = number of header-form crash-marker comments newer than the newest owner gate action (`approved`/`fix-rejected` label event), reset by owner re-arms. Crash events never add round markers, so no hidden state misattributes later rounds. All of this is recoverable from issue history alone.
- The dispatcher never fabricates owner actions: every claim in a bot comment points at a real event (I5).

### Exact label set

| Label | Color | Meaning |
|---|---|---|
| `status/triage` | `#d1d4f8` | filed, awaiting owner gate 1 |
| `status/approved` | `#0e8a16` | gate 1 passed, ready for agent |
| `status/agent-working` | `#fbca04` | agent dispatched / working |
| `status/fix-proposed` | `#1d76db` | fix exists (MR/PR linked), awaiting gate 2 |
| `status/fix-rejected` | `#d93f0b` | gate 2 denied, notes given, loops to agent |
| `status/fixed` | `#0e8a16` | gate 2 passed, issue closed |
| `status/deployed` | `#0e8a16` | prod deploy verified by pipeline — terminal machine outcome flipped by dispatch.sh on deploy proof before close; highest precedence (owner directive 2026-12-08) |
| `status/declined` | `#ffffff` | gate 1 denied, terminal |
| `status/needs-fix` | `#d93f0b` | crash re-dispatch owed (non-gate; re-added by the crash cycle so the scan keeps seeing the issue; workflow-inert) |

Type labels unchanged: `bug`, `enhancement`, `question` (already what the intake form presets).

### Workflow trigger table (`.github/workflows/`, GitHub repo)

| Trigger | Action |
|---|---|
| `issues: opened` | set `status/triage` + type label if missing (fixes: intake's `labels=` param is ignored for non-collaborators — 14/18 issues are unlabeled); post triage notice |
| `issues: labeled` = `status/agent-working` | dispatch fix agent (see paths below); suppressed when a `dispatch started` comment is <300s old (the spawned agent's own label set per contract step 1 echoes back as this event — not a dispatch request) |
| `issues: labeled` = `status/fix-rejected` | canonicalize the round comment with a verbatim owner-notes citation; round < 3 → re-dispatch; round = 3 → park at `status/triage` immediately (no 4th dispatch). **Superseded 2026-12-05 (D5): `fix-loop.yml` is disabled — the local loop's `reconcile_denial` owns the round comment (self-posts the canonical citation after a 90s grace), the re-arm, and the round-3 park.** |
| `issues: labeled` = `status/fixed` | close issue with template comment |
| `issues: labeled` = `status/declined` | close issue, archive notes |
| `pull_request: closed` (merged) | verify `Fixes #N` linkage; set `status/fixed` if owner hasn't |
| `workflow_dispatch` (issue # input) | manual / director-initiated dispatch — v1 bootstrap |
| cron `triage-digest` (optional) | owner notification digest (Q4) |

### Dispatch path (c) → (a) → (b)

| Step | Path | What it needs | When |
|---|---|---|---|
| **(c)** | Manual/director dispatch: owner flips `status/agent-working`, director on own infra picks it up (or `workflow_dispatch`) | nothing new — works today | v1 bootstrap |
| **(a)** | GitHub Actions runner executes a coding-agent CLI on label trigger | repo secrets: agent API key; GitLab deploy key or PAT (to clone `rewrite/v2` and push); built-in `GITHUB_TOKEN` for comments/labels | v1 once Q1/Q2 answered |
| **(b)** | Actions webhook → owner's own server (HMAC-signed), agent fleet runs there | webhook + HMAC secret on GitHub; endpoint on owner infra | steady state — keeps keys/heavy tests off GitHub, matches "as self-run as possible" |

Label semantics are identical across all three; only the executor moves.

### Agent output convention (aligned to the existing PR template)

1. Branch `fix/gh-<N>-<slug>` off `rewrite/v2`.
2. MR/PR fills the existing template: `Fixes #<N>` in Why, Evidence checklist exercised (per CONTRIBUTING: before/after repro for bugs), and the mandatory "Produced by / Verified by" AI-provenance block.
3. Standard issue comment: what changed, files touched, commands exercised, model + verifier; then agent flips its own label to `status/fix-proposed`.
4. Agent never touches gate labels (enforced in workflow).

---

## 3. Public surface (GitHub issues) ↔ source of truth (GitLab rewrite/v2)

Grounding: GitHub `main` is a **stale single-commit export** ("Initial public export", 2026-11-18, 300 files); the dev repo (`git@gitlab.com:freeyourfeed/Bytescape.git`, `rewrite/v2`, 1605 commits) has no GitHub remote configured and diverges. GitHub issues, not GitHub code, are the live asset.

- **GitHub = ticket surface.** Users file there (intake form unchanged). No status lives in GitLab issues; no dual-write (Q3).
- **GitLab = code surface.** Agent clones `rewrite/v2`, works, pushes `fix/gh-<N>-<slug>`, opens the MR there — existing `.gitlab-ci.yml` (check → deploy) gates it unchanged.
- **Linkage convention:** `gh-<N>` in branch name + `github.com/robbietherobot64/Bytescape/issues/<N>` (`Fixes #<N>` for GitHub-side PRs) in the MR description; a small CI check can validate the back-reference.
- **State sync:** the agent (or dispatch workflow) reports back to the GitHub issue — comment + `status/fix-proposed` flip — after opening the MR. GitHub issue closes only at gate 2.
- **GitHub `main`:** demote to issues-only (README pointer) or add a GitLab→GitHub mirror push job — decision Q6; either way it must stop implying it's the code.

---

## 4. v2 — tangled end state (PRIMARY), lexicon fallback (contingency)

External research (director-verified, Nov 2026): tangled.org has a full issue tracker. Issues/PRs are **`org.tangled.track.ticket`** records (targetBranch unset ⇒ issue) stored as signed COBs on the repo's knot, with `org.tangled.feed.comment` + reactions + labels. Read API unauthenticated via bobbin (`api.tangled.org/xrpc/<NSID>`: countIssues/listComments/awaitRecord); write via standard `com.atproto.repo.createRecord/putRecord/deleteRecord` served by knot-server. CI = spindles (`.tangled/workflows/*.yml`); migration docs exist (tangled.org/docs/migrating-from-github). **Note: namespace is `org.tangled.*` — `sh.tangled.*` was retired ~Oct 2026.**

### Branch A (primary): tangled issues carry the pipeline

- **Repo import:** tangled's importer moves **git history only** — per tangled.org/docs/guides/importing/, *"Issues, pull requests, and other forge data are not imported presently."* There is **no GitLab-specific importer**: use the generic URL-import option, or manual `git remote set-url` + push. **SHA gotcha:** new knots default to SHA-256 git object format and cannot interop with SHA-1 GitHub — if we dual-push during the transition, the knot must set `git.object_format="sha1"` **before the first repo is created** (one-way door).
- **Forge-data migration task (v2):** the 18 current GitHub issues are NOT covered by the importer — they need manual re-creation or a small bridge script (`gh` issues export → createRecord into `org.tangled.track.ticket`, skipping whatever this session already closed). Budget this explicitly in the v2 cutover.
- **Write auth:** ticket creation = **service-auth JWT** (≤60 s expiry) minted from the user's ATProto OAuth session (`aud` = repo DID, `lxm` = `com.atproto.repo.createRecord`) → knot `createRecord`, collection `org.tangled.track.ticket`. `contributionPolicy` defaults to `anyone` — matches our open-intake model, no per-user tangled account needed.
- **Read/verify:** bobbin is eventually consistent — plain reads can 503 "Warming" until caught up, so **verification must use `org.tangled.bobbin.awaitRecord`** (same eventual-consistency shape as our v1 verify-gate design: never conclude from an immediately-after-write read).
- **Tooling:** no official CLI/SDK yet (launch post lists it as "up next"; third-party `tg`/`tang`/`tngl-cli` exist) — **v2 admin tooling = XRPC + service-auth scripts**, budget for building them.
- **Rate posture:** tangled ToS allows automation but bans bulk AI-generated spam; numeric rate limits are unpublished (429s observed in production code). **The dispatch agent must be rate-respectful**: serialized ticket writes, backoff on 429, no bulk comment storms.
- **State machine:** identical to §2, expressed as tangled labels/status on the ticket record; deny notes = `org.tangled.feed.comment` threads.
- **Gates:** owner transitions on tangled tickets (write via `putRecord`, or any tangled UI).
- **Agent:** reads tickets unauthenticated via bobbin (`listIssues`-style queries filtered by label/state), works on the tangled-hosted repo, opens tangled PRs, flips state via `createRecord/putRecord`. Dispatch moves to owner infra (or tangled CI if/when it supports triggers).
- **In-app filing (PARTIAL support — sequence as v2.2):** the protocol path is documented but there is **no SDK/app-password path yet**. Plan: composer-style modal on bytescape.social (type chips / title / description / duplicate typeahead) → `POST /api/tickets` on the existing REST API → server writes the ticket record through its PDS session (service-auth JWT per above), returns the AT-URI; owner dashboard = in-app `/dev/tickets` filtered by state. **Sequencing: v2.1 = migrate repo + issues (via bridge script, filing stays on GitHub during dual-run); v2.2 = in-app filing once the SDK lands.**

### Branch B (contingency): `social.bytescape.ticket` lexicon

Only if tangled issues prove unusable (see §5 risks). Record: `type`, `title`, `description`, `state` (triage|approved|agent-working|fix-proposed|fixed|fix-rejected|declined), `source`, `dupeOf[]`, `round`, `labels[]`, `ref`, `createdAt/updatedAt`, versioned `$type`. Comments = `social.bytescape.ticketComment` reply records. Same UI/endpoint as above; gates via owner-only `PATCH /api/tickets/:id/state`; agent polls `com.atproto.repo.listRecords` filtered `state=approved|fix-rejected`. Git repo still mirrors to tangled regardless.

### v1 → v2 delta

| Concern | v1 | v2 |
|---|---|---|
| Tracker | GitHub Issues | tangled `org.tangled.track.ticket` (B: lexicon records) |
| State | GitHub labels | tangled labels/ticket state (B: `state` field) |
| Gates | owner label flips | owner state transitions — same semantics |
| Dispatch | Actions (c→a→b) | owner infra / tangled CI |
| Dup check | GitHub search API | ticket-record search (GitHub advisory during dual-run) |
| Repo hosting | stale GitHub export | tangled knot, git history imported via generic URL-import / manual push (SHA-1 flag set pre-creation); forge data bridged separately |
| In-app filing | n/a (web form → GitHub) | v2.2 — protocol path documented, no SDK yet |

Cut intake over only after one full issue goes gate-1 → fixed end-to-end on tangled.

---

## 5. Migration / rollback notes (tangled)

- **Migration tasks, in order (v2.1):**
  1. Create the knot with `git.object_format="sha1"` **before first repo** if dual-pushing with SHA-1 GitHub/GitLab during transition (SHA-256 default cannot interop with SHA-1 — one-way door, set it up front even if dual-push is later dropped).
  2. Import the repo: generic URL-import or manual `git remote set-url` + push (no GitLab-specific importer).
  3. **Bridge the 18 GitHub issues** — importer skips forge data entirely; re-create via bridge script (`gh` issues export → `createRecord` into `org.tangled.track.ticket`, or manual for whatever remains open). This is a named v2 migration task, not an assumption.
  4. Build the XRPC + service-auth helper scripts (no official CLI/SDK yet).
- **Namespace churn risk:** the whole `sh.tangled.*` → `org.tangled.*` rename landed ~Oct 2026; API stability is explicitly not guaranteed and some methods lack lexicons. Anything we build against bobbin NSIDs must centralize NSIDs/endpoint config in one place (server-side config, not hardcoded in the intake page or agent prompts) so a future rename is a config change. All verification reads go through `org.tangled.bobbin.awaitRecord`, never plain reads (eventual consistency → transient 503 "Warming").
- **Dual-run window:** run GitHub + tangled in parallel for ≥2 weeks after cutover: intake keeps filing GitHub, a sync job (or one-time + manual for low volume) mirrors new issues to tangled; pipeline state lives on tangled; GitHub gets a banner comment. Ticket writes during dual-run must be rate-respectful (ToS bans bulk AI-generated spam; limits unpublished, 429s seen in production) — serialize, backoff, no bulk imports beyond the 18-issue bridge.
- **Sequencing:** v2.1 = repo + issues migrated (bridge script, filing still GitHub); v2.2 = in-app filing once the tangled SDK lands. CI (spindles) migrates last, after the tracker proves stable.
- **Rollback:** GitHub side stays frozen-not-deleted (labels/workflows intact) — reverting = point intake back at `issues/new` and re-enable the v1 workflows; no data migration needs undoing because GitHub issues were never rewritten, and the tangled knot can simply be abandoned or left read-only. GitLab remains source of truth throughout, so code flow is unaffected either way.
- **Contingency trigger:** if tangled write API or knot self-hosting details (still pending from researcher) fail validation, ship Branch B lexicon instead — the intake UI, gates, and agent loop are designed identical behind either tracker.
- **Spindles:** evaluate `.tangled/workflows/` as CI home before migrating any GitLab CI jobs; migrate CI last, after the tracker proves stable.

---

## 6. The existing 18 GitHub issues

Issues #8–#25 (all open, all intake-sourced, 14 unlabeled, owner-filed on the owner's behalf) are **being triaged and fixed separately this session per owner directive** — the pipeline specified here is the vehicle for **future intake**, not a retroactive sweep. Practical notes: once v1 labels exist, a one-time pass can stamp the 18 with type labels only (not `status/*`) so they don't fake pipeline state; the `issues: opened` workflow fixes labeling for new filings regardless (the intake form's `labels=` param is ignored for non-collaborators — observed on 14/18). At v2 these 18 travel via the **manual re-creation / bridge script** named in §4/§5 (migration task 3) — the tangled importer does not move forge data; whatever this session closes simply doesn't get bridged.

---

## 7. Open questions (ranked)

1. **Which agent product runs fixes, and commits as whom?** Determines dispatch path (a) credentials and the mandatory "Produced by / Verified by" PR fields (CONTRIBUTING references GLM 5.3's verification protocol).
2. **Where do automation credentials live?** GitHub fine-grained PAT vs Actions secrets; GitLab deploy key for cloning `rewrite/v2` from a GitHub runner; HMAC secret for path (b). Also: CODEOWNERS says `@korendian` — confirm that GitHub account has triage rights alongside `robbietherobot64` filing account.
3. **Public knot vs self-host from day one (the real v2 hosting decision).** Knot self-hosting is **feasible and documented** (researcher-confirmed): a Linux box that stays online; a DNS name (becomes `did:web:<hostname>`); your DID as first admin; TLS. `knot-server` is a single Rust binary that is both git server (SSH :2222/HTTPS, git+LFS) and per-repo PDS (each repo gets its own `did:plc`); no SQL DB (git + sealed key file). **CRITICAL custody: losing `KNOT_MASTER_KEY` = losing control of all repo DIDs.** Admission defaults to `closed` (register the knot under Settings→Knots in the web app); container `cr.io/tangled.org/knot:2` or NixOS module. **Recommendation: start v2 on the public knot (tangled.org hosted — zero infra, community knot), self-host later as a follow-up** — knot migration/re-homing between knots is a documented concept, but confirm mechanics at v2 planning time. (Was: "should intake also dual-write to the dev tracker?" — resolved as *no*, GitHub-only + `gh-<N>` convention.)
4. **Notification surface for the owner:** email digest, GitHub notifications, in-app Bytescape notification (native once tickets are ATProto records), or director-agent ping.
5. **Round cap on fix-rejected loops** (propose 3, then park at triage) and who breaks ties on repeated failures.
6. **Disposition of the stale GitHub `main` export:** demote to issues-only or add a GitLab→GitHub mirror job — moot for code once tangled hosts the repo, but decide for the v1 window.
7. **Intake page fixes:** server-side auto-label on `issues: opened` (covers the ignored `labels=` param); HTML-escaping bug that filed `&#39;` into issue #21's body.
8. **Security-ticket path:** intake users never see the `admin@bytescape.social` mailto (form bypasses the issue templates) — should the form surface it?

---

## 8. v1 implementation file map (branch `ticket-pipeline/v1`)

| File | Role (§2 trigger) |
|---|---|
| `.github/workflows/triage.yml` | `issues: opened` — sets exactly one `status/triage` + inferred type label; triage notice comment |
| `.github/workflows/agent-dispatch.yml` | `issues: labeled` (`status/approved`, `status/agent-working`) + `workflow_call` — normalizes to `status/agent-working`, posts dispatch instructions (path (c) bootstrap); skips posting when newest `dispatch started` is <300s old (echo suppression) |
| `.github/workflows/fix-loop.yml` | **Disabled 2026-12-05 (D5)** — was the canned round-comment fabricator. While enabled: `issues: labeled`: `status/fix-rejected` → round counter (marker comments, cap 3 → park at `status/triage`), else deny template + explicit `workflow_call` re-dispatch (GITHUB_TOKEN label flips don't re-trigger `labeled` — recursion guard); `status/fixed` / `status/declined` → strip other status labels, template comment, close. Its `status/fixed`/`status/declined` close behavior is now owned by the local loop / PR-verify path. Reversible: `gh workflow enable fix-loop.yml`. |
| `.github/workflows/gate-guard.yml` | `issues: labeled` on `status/approved` / `status/declined` from `github-actions[bot]` → revert + comment. `status/fixed` deliberately unguarded (PR-verify sets it; owner merge = gate 2) |
| `.github/workflows/fix-pr-verify.yml` | `pull_request: closed` + merged → parse `Fixes #N`, confirm linkage, set `status/fixed` + comment on open issues |
| `.github/workflows/triage-digest.yml` | weekly cron + `workflow_dispatch` — digest to step summary + artifact; email only if `DIGEST_EMAIL_WEBHOOK` secret/var set |
| `.gitlab/merge_request_templates/Default.md` | MR template mirroring GitHub `PULL_REQUEST_TEMPLATE.md` (link, Evidence, Produced-by/Verified-by) |
| `scripts/ticket-pipeline/create-github-labels.sh` | one-time creation of the 7 `status/*` labels (§2 table) |
| `scripts/ticket-pipeline/stamp-issue-type-labels.sh` | one-time type-label backfill for issues #8–#25 (type labels only, never `status/*` — §6) |
| `scripts/ticket-pipeline/bugfix-patch-report.py` | recurring owner-side report: git history → per-ticket fix sections |
| `ops/triage-digest.env.example` | digest email config template (documented in workflow) |

Rollout: run `create-github-labels.sh`, push branch so workflows exist, then merge the branch to GitHub `main` (workflows live on the GitHub side only — GitLab CI untouched).

---

## 9. GitHub attachment upload (verified endpoint)

Attaching an image asset to an issue or comment body goes through the dedicated uploads host, not the REST issues API:

- **Endpoint:** `POST https://uploads.github.com/user-attachments/assets` as `multipart/form-data` with `name` (filename including extension), `content_type` (MIME type), and `repository_id` (numeric repository id — read from `GET /repos/{owner}/{repo}` → `.id`; for `robbietherobot64/Bytescape` it is `1165733649`).
- **Result:** the response carries the asset URL `https://github.com/user-attachments/assets/<id>`; embed that URL in the issue/comment body markdown and GitHub renders it as an attachment.
- **Content types are image-only** (e.g. `image/png`); non-image payloads are rejected with HTTP 422 — verified live: `content_type is not included in the list of allowed content types`, alongside `name has a file extension that does not match` when the filename extension and content type disagree. The 422 is field validation *after* the token check, i.e. authorization succeeded.
- **Token classes:** `gho_` OAuth tokens, classic PATs, and fine-grained PATs are accepted; GitHub App installation tokens (`ghs_`) receive 404 on this endpoint — per cli/cli#14309.
- **Does not exist:** `POST /repos/{owner}/{repo}/issues/{n}/attachments` — absent from GitHub's OpenAPI specification and 404s live; never target it.

---

## 10. Issue-state truth (enforced)

1. `status/agent-working` may ONLY be set together with a `dispatch started <session> <timestamp>` comment on the issue, and MUST be advanced when the dispatch ends: `status/fix-proposed` + an evidence comment citing commit hashes, deploy status, and the capability IDs + identity contexts exercised (per `docs/CAPABILITIES.md`), or an explicit no-fix-found comment. The label flip is an acceptance criterion of every dispatch.
2. Before ANY issue work: dedup gate — check for existing fix evidence (commits on `rewrite/v2` + test-deploy proof); close/annotate instead of redoing.
3. Never touch owner-only gate labels (`status/approved`, `status/fixed`, `status/declined`).

Mechanical enforcement: `scripts/dispatch.sh` (2-min cron) owns ALL label-state transitions — `label_normalize` first collapses accumulated `status/*` labels to the highest-precedence winner before branch selection (owner-only verdicts preserved unless superseded; `normalize #N: kept X, stripped Y` log); stale `status/agent-working` is crash-handled after 2400s ONLY if the recorded spawn pid is gone (reconcile if terminal evidence exists, else bounded crash retry x2 then park); terminal gate labels: `status/declined` comments + closes immediately; `status/fixed` runs `scripts/issue-deploy.sh <n>` first (owner directive 2026-12-07 — fixed = pushed to prod) and only closes on deploy exit 0 (rc 1 → retry next tick, rc 7 → park needs-human). Spawns close fd 9 (the `loop.lock` fd) before exec so a live agent can't hold the cron lock; every spawn/round/terminal/park/reconcile log line carries `source=cron|manual` so manual runs can never masquerade as pipeline proof.

Unattended dispatch: `scripts/dispatch.sh` (lean label-state dispatcher, 300 lines; 2-min cron single line `*/2 * * * * /home/korendian/Bytescape/scripts/dispatch.sh >> /home/korendian/Bytescape-dispatch/logs/loop.log 2>&1`) — state lives ONLY in GitHub labels (one `status/*` label per issue). Three policy checks in order: (a) round cap — 3 real owner denials (header-form `<!-- bytescape-pipeline-round -->` comments, verbatim owner-notes citation per round), 3rd parks at `status/triage` with no 4th dispatch; (b) `status/agent-working` skip, crash handling after 2400s: terminal-evidence check first (reconcile to `status/fix-proposed` if evidence landed), else crash re-dispatch up to 2 via `status/needs-fix`, then park at `status/triage`; (c) dispatch on `status/approved` pickup or fresh dispatch marker; deny-re-dispatch on `status/fix-rejected` with verbatim owner-notes citation. Spawn: `omp -p "$prompt" --model=ollama-cloud/mimo-v2.6-flash` (B5: positional `-p`, the removed `--prompt` flag broke spawn — `dispatch-78.log` captured `Error: unknown flag: --prompt` + a null-prompt agent) with `OLLAMA_CLOUD_API_KEY` extracted from `~/.bashrc` (fail-closed guards), fd 9 closed, spawn pid recorded. Terminal branch: `status/fixed` → `scripts/issue-deploy.sh <n>` deploys prod first, then comment + close on deploy exit 0 (owner directive 2026-12-07, "'Fixed' should mean 'pushed to prod'"; rc 1 → retry next tick, rc 7 → park needs-human); `status/declined` → comment + close with no deploy. Rollback copy: `/tmp/old-issue-dispatch-loop.sh`.
