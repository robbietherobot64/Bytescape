# Bytescape — Oh My Pi (OMP) Migration

**Date:** 2026-08-09
**Status:** Complete — OMP is the primary agentic CLI. OpenCode remains installed as fallback.

---

## Why we migrated

OpenCode required a bolt-on stack (context-mode, OMO-slim, opencode-mem, DCP) to reach parity with what OMP ships natively: superior context compaction (snapcompact, context promotion), first-class subagents with isolated worktrees, native memory (mnemopi), LSP-wired edits, real debuggers, and a Claude-Code-compatible plugin ecosystem. OMP: 23.3k★, MIT, actively maintained (pushed daily).

## What replaced what

| OpenCode stack | OMP equivalent |
|---|---|
| context-mode (context mgmt) | Native compaction: 6 triggers, 5 strategies (snapcompact, handoff, shake), context promotion |
| oh-my-opencode-slim (orchestration) | Native `task` subagents (isolated worktrees), Agent Hub, `orchestrate`/`workflowz`, advisor role |
| opencode-mem (vector memory) | **mnemopi** backend — local SQLite + embeddings, retain/recall/reflect/memory_edit |
| DCP (context pruning) | Built-in (see compaction above) |
| opencode-codebase-index | GitNexus MCP (kept) |
| opencode-plan-manager | Plane MCP (kept) + native plan mode |
| opencode-skill-creator | Native `learn`/`manage_skill` + inherited skills |
| kanban-mcp | Plane MCP (kept) |

## What carried over (harness-agnostic)

- **Plane MCP** (localhost:8080) — verified working via OMP
- **GitNexus MCP** (localhost:4747) — verified working (re-index with `gitnexus analyze` after code changes)
- **CodeDebrief MCP** — verified working (`codedebrief update` after code changes)
- **sequential-thinking MCP** — configured
- **All skills** — BMAD (47), WDS, GitNexus, OMO-slim bundled — auto-inherited from `.agents/`, `.claude/`, `.opencode/`
- **AGENTS.md** — read natively
- **Providers** — ollama-cloud (46 models), openrouter (447), xiaomi/MiMo (6), lm-studio (9)

## Abandoned

| Service | Reason |
|---|---|
| **CloudCLI** (3001) | No Pi provider — replaced by OMP collab-web + omp-stats |
| **opencode-mem** (4748) | OpenCode plugin — replaced by mnemopi |
| **OpenCode TUI** | Replaced by OMP TUI (still installed as fallback) |

## OMP config files

| File | Purpose |
|---|---|
| `~/.omp/agent/config.yml` | Memory backend (mnemopi), model roles |
| `~/.omp/agent/models.yml` | Custom providers (xiaomi, openrouter) |
| `~/.omp/agent/mcp.json` | MCP servers (plane, gitnexus, codedebrief, sequential-thinking) |
| `~/.bashrc` | `OLLAMA_CLOUD_API_KEY` env var |

## Model roles

| Role | Model |
|---|---|
| default / smol / advisor | `ollama-cloud/deepseek-v4-flash:0731` |
| slow / plan / designer | `ollama-cloud/glm-5.2` |
| commit / task | `xiaomi/mimo-v2.5` |

## Day-to-day

```bash
omp                          # start in project dir
omp --continue               # resume last session
omp -p "message"             # one-shot
omp --model xiaomi/mimo-v2.5-pro   # pick model
```

- **Memory:** `retain` (store fact), `recall` (search), `reflect` (synthesize), `learn` (lessons), `/memory view`
- **Subagents:** `task` tool, `@agent` mentions, Agent Hub (Alt+A)
- **Context:** `/compact`, snapcompact strategy, context promotion on overflow
- **MCP:** plane/gitnexus/codedebrief tools available in-session
- **Web:** Plane (8080), GitNexus (4747), CodeDebrief viewer (`codedebrief view`), collab-web (`/collab`)
