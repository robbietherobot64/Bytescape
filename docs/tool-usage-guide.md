# Bytescape — Tool Usage Guide

**Last updated:** 2026-08-12
**Primary CLI:** Oh My Pi (OMP) — see [omp-migration.md](./omp-migration.md) for the migration record.
**Companion doc:** [tool-stack-inventory.md](./tool-stack-inventory.md)

---

## 1. Oh My Pi (OMP) — the primary CLI

### Starting / resuming

```bash
omp                          # start in project dir
omp --continue               # resume most recent session
omp --session <id>           # resume specific session
omp --fork                   # fork a session
omp -p "message"             # one-shot (non-interactive)
omp --model xiaomi/mimo-v2.5-pro   # pick a model explicitly
```

### Model roles (per-task routing)

| Role | Model | When it's used |
|---|---|---|
| default | `ollama-cloud/deepseek-v4-flash:0731` | Main workhorse |
| smol | `ollama-cloud/deepseek-v4-flash:0731` | Lightweight tasks (titles, quick lookups) |
| slow | `ollama-cloud/glm-5.2` | Thorough analysis, hard problems |
| plan | `ollama-cloud/glm-5.2` | Architectural planning |
| designer | `ollama-cloud/glm-5.2` | UI/UX design |
| commit | `xiaomi/mimo-v2.5` | Commit message generation |
| task | `xiaomi/mimo-v2.5` | Subagent execution |
| advisor | `ollama-cloud/deepseek-v4-flash:0731` | Second-model review of every turn |

### Memory (mnemopi backend)

| Tool | What it does |
|---|---|
| `retain` | Store a durable fact ("we chose X over Y because...") |
| `recall` | Search memories — auto-runs on first turn of each session |
| `reflect` | Synthesize an answer across recalled memories |
| `memory_edit` | Update / forget / invalidate a memory by ID |
| `learn` | Capture a reusable lesson (auto-promoted to a skill if useful) |
| `/memory view` | Browse the memory DB |
| `/memory stats` | Memory usage stats |
| `/memory diagnose` | Check backend health |

**Config:** `~/.omp/agent/config.yml` → `memory.backend: mnemopi`, `scoping: per-project-tagged`.

### Subagents & orchestration

- `task` tool — fan out into isolated worktrees, schema-validated results
- `@agent` mentions — invoke a subagent directly
- **Agent Hub** (`Alt+A`) — live roster, transcripts, steering, revive/kill
- `orchestrate` / `workflowz` — parallel / deterministic multi-subagent runs
- `/vibe` — director mode driving persistent worker sessions

### Context management (native — no plugins needed)

- `/compact` — manual compaction (aliases: `/summarize`)
- **snapcompact** strategy — archives history as dense bitmap images
- **handoff** strategy — generates a handoff doc for a fresh session
- **Context promotion** — auto-switches to a larger model on overflow, no compaction
- 6 automatic triggers: manual, overflow, incomplete-output, threshold, mid-turn, idle

### Slash commands worth knowing

| Command | Purpose |
|---|---|
| `/model` | Switch model |
| `/review` | Code review with P0–P3 priorities + ship verdict |
| `/collab` | Live session sharing (link + QR, read-only or read-write) |
| `/fresh` | Reset provider stream state |
| `/jobs` | Async tool jobs |
| `/export` | Export session (HTML) |
| `/share` | E2E-encrypted collab link |

---

## 2. MCP Servers (all in `~/.omp/agent/mcp.json`)

### plane (project management)
**Web UI:** http://localhost:8080
**In-session:** `list_projects`, `create_work_item`, `list_cycles`, `create_cycle`, `list_states`, `create_state`, `list_work_items`, `update_work_item`, `search_work_items` — 139 tools.

**Gotchas:**
- `state` param needs a **state UUID** (from `list_states`), not a name
- `estimate_point` needs an **estimate point UUID**, not an int
- Workspace slug: `bytescape`
- The REST API does **not** accept issue identifiers in the URL (`/issues/BYTES-45/` → 404) — the factory sync resolves `BYTES-45` / `45` → UUID via a cached `sequence_id` lookup

**Factory ↔ Plane sync** (`software-factory/plane-sync.js`, best-effort — Plane being down never blocks a sprint):
- Launch a sprint with a `plane_story` (BYTES-45 / "45" / UUID, via the Add Sprint modal field) → story moves **In Progress**
- **The board is the brief:** the Add Sprint modal's "Load brief from Plane story" dropdown pulls the story's description straight into the brief box — no copy/paste; edit after loading if needed
- Merge (winner / solo / merge-all / draw-merge-best) → story moves **Review**
- Feedback iterations inherit the story and flip it back to In Progress; sign-off → **Done** is done manually on the board
- Credentials live in `software-factory/plane.local.json` (gitignored; env `PLANE_*` overrides)

**Troubleshooting:** `docker compose --env-file plane.env ps` in `/home/korendian/plane-selfhost/plane-app`. Port conflict → `LISTEN_HTTP_PORT` in plane.env.

### gitnexus (code knowledge graph)
**Web UI:** http://localhost:4747
**In-session:** `gitnexus_query` (find flows), `gitnexus_impact` (blast radius — run before editing symbols), `gitnexus_context` (360° symbol view), `gitnexus_detect_changes` (pre-commit), `gitnexus_rename` (safe multi-file rename).

**CLI:** `gitnexus analyze` (re-index after code changes), `gitnexus serve` (web UI), `gitnexus wiki` (generate wiki).

### codedebrief (workflow diagrams)
**In-session:** `codedebrief_agent_context` (ask about code logic), `codedebrief_snapshot_slice` (render visual), `codedebrief_explain_flow` / `explain_node` / `explain_edge` (drill in), `codedebrief_update_codedebrief` (refresh after code changes).

**CLI:** `codedebrief update` (refresh), `codedebrief view --no-open --port 8771` (viewer), `codedebrief doctor` (health).

**Flow:** code changes → `codedebrief update` → ask via `agent_context` → render via `snapshot_slice` → drill via `explain_*`.

### sequential-thinking
`sequential-thinking_sequentialthinking` — structured multi-step reasoning for complex problems.

---

## 3. Web UIs & Services

| Service | URL | Start command |
|---|---|---|
| **Plane** | http://localhost:8080 | `docker compose --env-file plane.env up -d` (in `/home/korendian/plane-selfhost/plane-app`) |
| **GitNexus** | http://localhost:4747 | `gitnexus serve --host 0.0.0.0` |
| **CodeDebrief viewer** | http://localhost:8771 | `codedebrief view --no-open --port 8771` |
| **OMP collab-web** | in-session `/collab` | native |
| **OMP omp-stats** | `omp-stats` | native |

---

## 4. Standalone Tools

### D2 (diagrams)
```
d2 input.d2 output.svg        # render
d2 --watch input.d2 out.svg   # live reload
```
Syntax: `a -> b: label` — see https://d2lang.com/tour

### Mermaid (inline in OMP)
Write fenced ```mermaid blocks in chat — OMP TUI renders them inline.

---

## 5. Quick Troubleshooting Reference

| Symptom | Fix |
|---|---|
| "No API key found for ollama-cloud" | `export OLLAMA_CLOUD_API_KEY=...` (persisted in ~/.bashrc) |
| Model not found | `omp models` — check provider; custom providers in `~/.omp/agent/models.yml` |
| MCP server not connecting | Check `~/.omp/agent/mcp.json`; `omp mcp list` in TUI |
| Plane proxy port conflict | `LISTEN_HTTP_PORT` in plane.env, restart compose |
| GitNexus stale index | `gitnexus analyze` |
| CodeDebrief stale diagrams | `codedebrief update` |
| Memory not recalling | `/memory diagnose`; check `memory.backend: mnemopi` in config.yml |
| Context filling up | `/compact` or rely on context promotion (auto-switch to larger model) |
