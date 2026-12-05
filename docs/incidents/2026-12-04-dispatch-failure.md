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

## Ordering invariant (deliverable 3)

Defined in contract (pipeline-design §2 state machine): **exactly one `status/*` label at a time**, and per AGENTS.md `status/agent-working` only together with a `dispatch started` comment — both checked by doctor link 6. **Gap:** no cross-issue dispatch priority order is defined anywhere in the docs; the loop iterates ascending issue number (stable, deterministic). Surface to owner — not invented policy.

## E2E proof

Issue #57 created and labeled `status/approved` 2026-12-05 02:19 UTC; GHA normalized to `status/agent-working` at 02:19:32 (approved consumed). Loop spawned the agent from cron; verification continues in the final report.
