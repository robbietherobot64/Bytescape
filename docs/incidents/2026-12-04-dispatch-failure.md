# Incident: failed unattended dispatch — 2026-12-04

**Impact:** issue #56 (`status/approved`, gate 1 passed 19:26 UTC) never reached an agent. The owner commented "Hello?" at 19:45; re-dispatch after `status/fix-rejected` (19:45:45) also went unexecuted. The hourly truth-sweeper cleared the stale `status/agent-working` at 20:00:20 with no agent ever spawned.

## Root cause

The dispatch chain had a missing link: **no unattended executor existed on the workstation.**

Chain as designed (pipeline-design §2):

1. `agent-dispatch.yml` (GHA, `issues: labeled`) — **worked**: posted the dispatch-instructions comment at 19:26:13 and 19:45:45 on #56. But its instructions are "v1 path (c): director/owner-run" — it only *documents* the dispatch, it does not run an agent.
2. Unattended spawn cadence — **missing**: `crontab -l` → `no crontab for korendian`; `systemctl list-timers` → no matching timer; no dispatch script existed in `scripts/` (only `scripts/ticket-pipeline/__pycache__/bugfix-patch-report.cpython-314.pyc`, source gone).
3. `scripts/issue-truth-sweep.sh` (hourly systemd timer, test.bytescape.social) — **worked**: comment on #56 at 20:00:20: "Sweep: removed `status/agent-working` — no fresh dispatch-start marker newer than 7200s." But the sweeper only *clears* labels; nothing re-dispatches cleared backlog (class-C consumer absent).

So each link that existed did its job; the middle link — a local, unattended issue→agent spawn loop — was never installed. Result: dispatch instructions accumulate, no agent runs, and the sweeper eventually reverts the state with no downstream consumer, i.e. the 2026-12-04 stall.

Supporting evidence:

- `git log --all --oneline --grep='dispatch|sweep|cron'` (before this repair): no dispatch-chain commits.
- `~/.local/bin`, `~/bin`: no dispatch scripts.
- AGENTS.md and pipeline-design §10 documented only the sweeper (enforcement), not a spawn cadence — the contract gap.

## Fix (2026-12-05, commit `d669daff` on `rewrite/v2`)

- `scripts/issue-dispatch-loop.sh` — 15-min cron, flock-guarded; classes A (approved pickup), B (marker-based pickup, incl. GHA-posted markers), C (backlog re-dispatch after truth sweep, closing the sweeper gap); round cap 3; time-based per-issue claims; `--dry-run`; comment pagination.
- `scripts/issue-dispatch-doctor` — green/red per link: cron installed+fresh, gh auth, 7 status labels, script x-bit, sweeper timer freshness (test.bytescape.social), state-machine ordering invariant.
- Cron line installed: `*/15 * * * * …/scripts/issue-dispatch-loop.sh >> ~/Bytescape-dispatch/logs/loop.log 2>&1`.
- Pointers added to AGENTS.md (Issue-state truth section) and `docs/tickets/pipeline-design.md` §10.

## Root causes 2–3 (found 2026-12-05 12:2x, owner-reported: "12:16 re-triage did nothing")

After the loop was installed, #56 still produced `agent-working` with no agent for hours. Three stacked causes, all verified against live evidence:

1. **Spawn guard false-positive skip (silent no-op).** `spawn()` re-checked `if [ "$started_now" != "$started_captured" ]` — a bare `!=`. When the re-fetch `jq … | max // ""` returned `""` (transient empty parse at 02:30, both #56 and #57), `"" != <captured>` fired and spawn `return 0`ed with `spawn skip … appeared ("")`. #57 recovered on a later cycle; #56 never did — no `dispatch started` comment ever exists on #56, so every subsequent attempt could false-positive the same way. **Fix (commit `c002bdc9`):** skip only when `started_now` is non-empty AND newer than captured (`[ -n "$started_now" ] && { [ -z "$started_captured" ] || [ "$started_now" \> "$started_captured" ] }`).
2. **Park pre-empted class-B recovery.** #56's spawn skips meant no `dispatch started` ever existed → `started_ts=""` → every marker GHA posted (19:26, 19:45, 02:30, 12:16:25) counted as `markers_newer_than_started` → ≥3 → `park` on **every tick 04:45→12:15** (`parked: #56 needs owner attention` ×16). Park is the autonomous-retry cap; it correctly requires owner attention, but the owner *had* acted (12:16:15 `status/approved`), and the old baseline never rebased → cap permanently trapped an owner-acted issue. **Fix (commit `1da95e34`):** class B now also enters via `owner_ts > started_ts && working=true` — owner action rebases the marker baseline (`markers_newer` recomputed vs `max(started_ts, owner_ts)`), so a post-action marker counts 1, never parks.
3. **Not causal, verified out:** cron healthy all day (ticks :00/:15/:30/:45; two transient `error connecting to api.github.com` cycles at 10:00/12:00 self-recovered next tick); `claim_fresh` correct (claims 23/24/57 all >2460s stale; **#56 had no claim file at all**); no `A-skip-claim-fresh` line ever logged. GHA consumed `status/approved` at 12:16:24 (9s) and set `status/agent-working` + marker 12:16:25 — normalize-to-agent-working is by design, not a bug.

**Diagnostic gap noted:** skip actions (`*-skip-claim-fresh`, `B-too-new`) have no `case` pattern → silent, uncounted in the loop summary — they contributed to the opaque failure. Candidate improvement, not changed (no evidence they fired incorrectly).

## Live replay (acceptance, 2026-12-05 12:30)

Owner re-triaged #56 at 12:16:15 (`status/approved`; GHA normalized at 12:16:24→25). With both fixes live:

- `12:30:17Z spawn: #56 reason=unconsumed dispatch marker timeout=2400s`
- claim `~/Bytescape-dispatch/claims/56` written 12:30:25
- `dispatch started` comment posted on #56 at **12:30:37Z**
- labels exactly `["bug", "status/agent-working"]` — ordering invariant held

Chain closed: owner action → GHA marker → next cycle (≤2 min, `*/2` cron) → spawn → agent claim comment → labels truthful.

## Ordering invariant (deliverable 3)

Defined in contract (pipeline-design §2 state machine): **exactly one `status/*` label at a time**, and per AGENTS.md `status/agent-working` only together with a `dispatch started` comment — both checked by doctor link 6. Cross-issue order: **FIFO, oldest/lowest issue number first** — owner call 2026-12-05, recorded in AGENTS.md; the loop iterates ascending issue number. Priority-based dispatching is a possible later upgrade, owner call.

## E2E proof

Issue #57 created and labeled `status/approved` 2026-12-05 02:19 UTC; GHA normalized to `status/agent-working` at 02:19:32 (approved consumed). Loop spawned the agent from cron; the dispatch completed end-to-end and acceptance cleanup is done — #57 closed 2026-12-05T03:47:57Z with all labels purged.

**Label-truth gap fix (2026-12-05, live in cycle 13:28Z):** a `status/agent-working` left behind by a dispatch that died without its terminal comment is now reconciled by the next loop cycle — claim stale beyond the 2400s spawn window + no matching process → label cleared + reconcile comment (max 1 per cycle; live-dispatch pgrep guard; `reconciled=N` in every cycle summary). Backstop for gaps the 2h hourly sweep can't cover.

## Class D deploy step + chain doctor (2026-12-05 evening)

- **Class D wired:** the loop now also classifies the newest 30 closed `status/fixed` issues (priority D > A > B > C) and invokes `scripts/issue-deploy.sh` — EXACTLY ONE prod deploy per fix commit, skip gates (frozen file `~/Bytescape-dispatch/deploys/frozen`, no fix branch, sha already in deploy ledger or an on-issue `<!-- bytescape-pipeline-deploy -->` proof comment) live in the helper. Ledger pre-seeded with #12's fix shas as catch-up-deployed; #12 stays frozen (owner do-not-deploy). Verified: `bash -n` both scripts; `--dry-run` cycle reports `D=5 A=0 B=0 C=0 parked=0 spawned=0` (all five frozen, no spawns); real-mode `issue-deploy.sh 12` → `deploy skip #12: frozen` (rc=0).
- **Doctor green proof (18:04Z):** `issue-dispatch-doctor` → ALL GREEN, rc=0 (cron installed 1min ago, gh-auth, labels 7/7, dispatch-script x-bit, sweeper timer 4min ago, ordering incl. FIFO contract line).
- **Red proof:** `chmod -x` on the loop script → `red dispatch-script — missing or not executable` / `doctor: RED LINKS PRESENT`; mode restored (`-rwxrwxr-x`), doctor back to ALL GREEN.
- **Scheduling:** local `*/2` cron drives the loop; truth-sweeper runs as `issue-truth-sweep.timer` on test.bytescape.social (verified `systemctl list-timers`: last 18:00:02Z, next 19:00Z).
