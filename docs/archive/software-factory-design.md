# Bytescape Software Factory — Design Document

**Status:** Design proposal (not yet implemented)
**Date:** 2026-08-10
**Author:** Orchestrator (synthesized from user requirements)

---

## 1. Vision

A self-hosted, fully open-source "software factory" that lets teams of AI agents work through the software development lifecycle **autonomously and observably**. The user sets agents loose on a sprint and watches progress in real time with full data collection and display — without babysitting individual tool calls.

**Core principle (from the SSSF reference):** *Agent proposes, code disposes.* Deterministic orchestration owns the workflow graph; agents are bounded phases inside it.

**Non-goals (explicitly deprioritized by the user):**
- Best-of-N fan-out for *every* task (wasteful) — reserved for design sprints only
- VM-grade sandbox isolation (Docker/worktree isolation is acceptable)
- The minutia of sandbox mechanics — the user cares about *observability and autonomy*, not isolation plumbing

---

## 2. Requirements (from user)

| # | Requirement |
|---|---|
| R1 | Set agents loose on a sprint and watch progress live |
| R2 | Full data collection + display as work progresses (the SSSF-style dashboard) |
| R3 | Autonomous SDLC teams: scout → plan → build → review → document, no human in the loop |
| R4 | Best-of-3 for design sprints: three single-agent teams, one model each |
| R5 | Open source throughout: OMP/OpenCode terminal IDEs, open-weights models |
| R6 | API key rotation for multiple OpenCode Go subscriptions |
| R7 | PM coordination layer (sprints, tasks, status) — Plane |
| R8 | Persistent trace store — queryable/replayable history, not just live views |

---

## 3. Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                    DASHBOARD LAYER (build)                  │
│   Live agent roster · phase timeline · tool-call stream     │
│   per-agent transcripts · model/duration/cost per task      │
└──────────────────────────┬──────────────────────────────────┘
                           │ polls / SSE
┌──────────────────────────▼──────────────────────────────────┐
│                  TRACE STORE (build)                        │
│   SQLite (WAL) — ingests OMP JSONL session logs             │
│   tables: sessions, tasks, tool_calls, phases, agents       │
└──────────────────────────┬──────────────────────────────────┘
                           │ reads (tail -f / file watcher)
┌──────────────────────────▼──────────────────────────────────┐
│              ORCHESTRATION LAYER (OMP native)               │
│   OMP harness · hub tool · task fan-out · isolation         │
│   Agent Hub (Alt+A) · /collab · model roles                 │
└──────────────┬───────────────────────────┬──────────────────┘
               │                           │
┌──────────────▼──────────┐   ┌────────────▼──────────────────┐
│   PM COORDINATION       │   │   PROVIDERS                   │
│   Plane (MCP, :8080)    │   │   ollama-cloud · xiaomi       │
│   sprints/cycles/cards  │   │   openrouter · lm-studio      │
└─────────────────────────┘   └───────────────────────────────┘
```

### Layer responsibilities

| Layer | Tool | Status |
|---|---|---|
| PM coordination | Plane (localhost:8080) | ✅ Have |
| Orchestration | OMP (hub, task, isolation, Agent Hub) | ✅ Have |
| Live observability | OMP Agent Hub + /collab | ✅ Have (live only) |
| **Trace store** | SQLite WAL ingester | ❌ **Build** |
| **Dashboard** | Web UI over trace store | ❌ **Build** |

---

## 4. The Observability Pipeline (core deliverable)

### 4.1 Data source — OMP JSONL session logs

OMP already writes complete JSONL session logs to `~/.omp/agent/sessions/<project>/<timestamp>_<id>.jsonl`. Each line is a message event containing:

- `type: message` with role (user/assistant/toolResult)
- Tool calls (e.g. `hub` with task results)
- Task metadata: `resolvedModel`, `durationMs`, `status`, `label`
- Full task outputs (structured JSON from subagents)
- Timestamps

**This is the SSSF trace data — already being collected, no dashboard on top.**

### 4.2 Ingester

A small daemon (Python or Node) that:

1. Watches `~/.omp/agent/sessions/` for new/changed `.jsonl` files
2. Parses each line, extracts structured events
3. Writes to SQLite (WAL mode — reads never block writes, same as SSSF)
4. Tracks file offsets so restarts resume cleanly

### 4.3 Trace store schema

```sql
sessions    (id, project, started_at, ended_at, model, status)
tasks       (id, session_id, label, agent, model, status, duration_ms,
             started_at, ended_at, output_json)
tool_calls  (id, session_id, task_id, tool, input_json, output_json, ts)
phases      (id, run_id, name, agent, model, status, started_at, ended_at)
runs        (id, sprint_id, type, status, started_at, ended_at)  -- best-of-3 runs
```

### 4.4 Dashboard

A web UI (served locally) that polls or SSE-streams the trace store:

- **Live roster** — all active agents, current phase, model, elapsed time
- **Phase timeline** — SDLC phases (scout/plan/build/review/document) with status
- **Tool-call stream** — live feed of what each agent is doing
- **Per-agent transcripts** — drill into any agent's full session
- **Run comparison** — best-of-3 design runs side by side (model, duration, output)
- **Cost/usage** — per-model token/cost breakdown (from OMP logs)

---

## 5. Best-of-3 Design Sprints

Reserved for design work only (per user). Three single-agent teams, one model each:

| Team | Model | Provider |
|---|---|---|
| A | `deepseek-v4-pro` | ollama-cloud |
| B | `glm-5.2` | opencode-go |
| C | `mimo-v2.5-pro` | xiaomi |

**Flow:**
1. Sprint created in Plane (design sprint type)
2. Orchestrator fans out the same design brief to 3 isolated worktrees (`task.isolation`)
3. Each team works independently (scout → design → document)
4. Results harvested to `refs/sandbox/<run-id>` (git plumbing, no auto-merge)
5. Human picks the winner; winner's branch is merged
6. All three runs recorded in the trace store for comparison

**Why not best-of-N everywhere:** cost and waste. Single-agent teams for routine work; best-of-3 only where design quality justifies the 3x spend.

---

## 6. API Key Rotation (OpenCode Go subscriptions)

**Current state:** 4 OpenCode Go subscriptions exist, but only one key is in `auth.json`. Rotation requires the remaining keys.

**Design:**
- OMP supports **model fallback chains** — a list of models tried in order
- Wire `opencode-go/glm-5.2` with 4 keyed entries (one per subscription)
- When one subscription hits quota/rate-limit, OMP auto-fails over to the next
- Keys stored in `~/.omp/agent/models.yml` or env vars (never in the repo)

**Open question:** where are the other 3 subscription keys? (User's OpenCode account dashboard, or saved locally.)

---

## 7. Tech Stack

| Component | Choice | Why |
|---|---|---|
| Harness | **OMP** (Oh My Pi) | Native hub/task/isolation/Agent Hub; open source (MIT) |
| PM | **Plane** (self-hosted) | Open source, MCP server, sprints/cycles/Gantt |
| Trace store | **SQLite** (WAL) | Zero deps, WAL = non-blocking reads, same as SSSF |
| Ingester | Python or Node daemon | File watcher + JSONL parser + SQLite writer |
| Dashboard | Web UI (Vite/React or plain HTML+JS) | Poll/SSE over trace store; localhost only |
| Diagrams | Mermaid / D2 | Phase timelines, architecture views |
| Models | ollama-cloud, xiaomi, opencode-go, openrouter | All open-weights or subscribed |
| Sandboxing | OMP `task.isolation` (worktree/overlayfs) + optional Docker | Same-machine isolation; no VM tier needed |

---

## 8. Implementation Plan

### Phase 1 — Trace pipeline (half day)
1. Parse OMP JSONL format → extract sessions/tasks/tool_calls
2. SQLite schema + WAL
3. Ingester daemon (file watcher, offset tracking, resume)

### Phase 2 — Dashboard (half day)
1. Read-only web UI over trace store
2. Live roster + phase timeline + tool-call stream
3. Per-agent transcript drill-down

### Phase 3 — Best-of-3 runner (half day)
1. Plane sprint → fan-out 3 isolated teams
2. Git harvest to `refs/sandbox/<run-id>`
3. Run comparison view in dashboard

### Phase 4 — Key rotation + polish (half day)
1. Collect 4 OpenCode Go keys
2. Model fallback chains in OMP config
3. Cost/usage view; dashboard polish

**Total: ~2 days**

---

## 9. Open Questions

1. Where are the other 3 OpenCode Go subscription keys?
2. Dashboard tech preference: minimal (plain HTML+JS, zero build) vs React/Vite?
3. Should the ingester also capture Plane state (card moves) into the trace, or keep Plane separate?
4. Do we want `/collab`-style remote viewing of the dashboard (LAN/mobile), or localhost only?
5. Best-of-3: should the human pick be recorded in the trace (for later analysis of which model wins)?

---

## 10. Success Criteria

- [ ] Agents can be dispatched on a Plane sprint and watched live in the dashboard
- [ ] Every tool call, task, and phase is recorded and queryable
- [ ] Best-of-3 design runs produce comparable, harvestable results
- [ ] OpenCode Go subscriptions rotate automatically on quota exhaustion
- [ ] The whole stack is open source and self-hosted
