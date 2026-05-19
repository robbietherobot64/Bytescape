# Systems Sprint v24 — Leak-Proof Runtime Architecture & Verification

Sprint: v24 (stabilize mode)
Track: Systems
Date: 2026-05-16
Active analysis: [memory-leak-analysis-v24.md](memory-leak-analysis-v24.md)
Runtime contract: [systems-v24-runtime-contract.md](systems-v24-runtime-contract.md)
Soak runbook: [memory-soak-runbook-v24.md](memory-soak-runbook-v24.md)

---

## Sprint Goal

Close architecture-level leak regressions by enforcing media lifecycle boundaries across tabs/screens and introducing a repeatable soak verification harness that blocks future reintroduction.

---

## S0 — Adopt Explicit Tab Lifecycle Policy

### Problem

The app shell keeps all tabs mounted and hidden via `display: none`, which preserves state but also preserves heavy media resources.

Evidence:
- [bytescape/src/App.tsx](bytescape/src/App.tsx#L676)
- [bytescape/src/App.tsx](bytescape/src/App.tsx#L907)

### Required systems changes

1. Define per-screen lifecycle policy:
- KeepAlive screens (lightweight state)
- Suspend screens (pause/release media resources)
- Unmount-on-inactive screens (heavy memory screens: feed/profile/vault/webview)

2. Implement policy in App shell tab rendering.
3. Ensure tab switching still feels responsive (can keep cached data store-level instead of component-level mount retention).

### Files likely involved

- [bytescape/src/App.tsx](bytescape/src/App.tsx)
- [bytescape/src/store/index.ts](bytescape/src/store/index.ts) if policy metadata is stored

---

## S1 — Wire Tab Activity Context End-to-End

### Problem

`TabActiveContext` exists but is not wired/consumed as intended.

Evidence:
- [bytescape/src/contexts/TabActiveContext.tsx](bytescape/src/contexts/TabActiveContext.tsx)

### Required systems changes

1. Wrap each tab pane in `TabActiveContext.Provider` with active/inactive value.
2. Ensure `VideoPlayer` consumes tab-active signal and enforces teardown on inactive.
3. Remove stale comments/docs claiming this is already active when it is not.

### Files likely involved

- [bytescape/src/App.tsx](bytescape/src/App.tsx)
- [bytescape/src/components/VideoPlayer.tsx](bytescape/src/components/VideoPlayer.tsx)
- [bytescape/src/contexts/TabActiveContext.tsx](bytescape/src/contexts/TabActiveContext.tsx)

---

## S2 — Build Soak Harness + Memory Gate

### Problem

Leak fixes regress because there is no repeatable, required soak test gate.

### Required systems changes

1. Add a deterministic soak test script/checklist for dev validation:
- tab-switch loop (feed/profile/vault)
- profile lightbox next/prev loop
- vault modal open/close loop
- sustained scroll in media-heavy feed

2. Integrate backend diagnostics into soak output (`get_media_runtime_diagnostics`).
3. Define fail criteria and enforce in PM checklist:
- monotonic memory growth beyond threshold
- rising in-flight export count at idle
- unreleased object URL count trend

### Files likely involved

- [bytescape/debug_crash.js](bytescape/debug_crash.js) or new dedicated debug harness file
- [bytescape/debug_crash.mjs](bytescape/debug_crash.mjs) if preferred
- [progress.md](progress.md) process updates

---

## S3 — Stability Governance (anti-regression)

### Required systems changes

1. Add a short “media hot-path guardrails” section to team process docs:
- No byte IPC for routine preview
- No hidden-mounted heavy tabs without explicit resource suspension
- Every object URL must have owner + revoke path

2. Require each media-affecting sprint to include:
- explicit memory-risk section
- soak scenario + evidence in progress log

### Files likely involved

- [progress.md](progress.md)
- Optional process doc update under `.github/instructions/` only if requested by PM

---

## Constraints

Do:
- Focus on cross-cutting architecture and verification discipline.
- Coordinate with Track A/B command/consumer changes.
- Prefer minimal behavioral churn outside memory lifecycle.

Do not:
- Do not implement unrelated product features.
- Do not bypass verification with ad-hoc anecdotal checks.

---

## Verification

Run before handoff:

- `cd bytescape && npx tsc --noEmit`
- `cd bytescape && pnpm test -- --run`
- `cd bytescape/src-tauri && cargo check`

Required soak run output:

1. 30-minute scenario log with periodic diagnostics snapshot.
2. Statement of pass/fail against defined memory gate.
3. Clear residual-risk list if any gate is missed.

---

## Deliverables

1. Systems commit(s) implementing S0-S3.
2. Memory soak report artifact/checklist.
3. Updated [progress.md](progress.md) entry documenting architecture changes and verification results.
