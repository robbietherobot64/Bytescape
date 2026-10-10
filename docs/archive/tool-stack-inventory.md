# Bytescape — Tool Stack Inventory

**Last updated:** 2026-08-09
**Primary CLI:** Oh My Pi (OMP) — OpenCode remains installed as fallback.
**Scope:** Every tool, MCP server, provider, agent, and skill in the current stack.

**Legend:** 🟢 = native to OMP · 🔧 = installed manually · 🔄 = carried over from OpenCode stack

---

## 1. Core CLI

| Tool | Purpose | Install | GitHub |
|---|---|---|---|
| **Oh My Pi (OMP)** | Primary agentic CLI — coding agent with IDE wired in: LSP, debuggers, browser, subagents, native compaction | 🔧 curl install | https://github.com/can1357/oh-my-pi |
| **OpenCode** | Fallback CLI (kept for reference) | 🔧 npm | https://github.com/sst/opencode |

---

## 2. MCP Servers (all in `~/.omp/agent/mcp.json`)

| Server | Purpose | Install | GitHub |
|---|---|---|---|
| **plane** | Project management — boards, sprints, cycles, work items, Gantt (self-hosted at localhost:8080) | 🔄 uvx | https://github.com/makeplane/plane-mcp-server |
| **gitnexus** | Code knowledge graph — impact analysis, call graphs, wiki generation (web UI at localhost:4747) | 🔄 npm -g | https://github.com/abhigyanpatwari/GitNexus |
| **codedebrief** | Source-grounded workflow flowcharts — maps code to Mermaid diagrams via MCP | 🔄 uv tool | https://github.com/ferdinandobons/CodeDebrief |
| **sequential-thinking** | Structured multi-step reasoning tool | 🔄 npx | https://github.com/modelcontextprotocol/servers |

---

## 3. Model Providers

| Provider | Models | Install | Notes |
|---|---|---|---|
| **ollama-cloud** | DeepSeek V4 Flash/Pro, GLM 5.1/5.2, Kimi K2.5/2.6/K3, MiniMax M3, Qwen 3.5, etc. (46) | 🟢 built-in | Primary provider — key via `OLLAMA_CLOUD_API_KEY` |
| **openrouter** | GLM 5.2, MiMo v2.5 Pro, Kimi K2.6, DeepSeek V4 Flash, etc. (447) | 🔧 models.yml | Fallback provider |
| **xiaomi** | MiMo V2.5, MiMo V2.5 Pro (6) | 🔧 models.yml | Your MiMo Token Plan (Singapore) |
| **lm-studio** | Ornith-1.0-9B/35B, Qwen, Gemma, embeddings (9) | 🟢 auto-discovered | Local GPU models |

---

## 4. OMP Model Roles (`~/.omp/agent/config.yml`)

| Role | Model | Purpose |
|---|---|---|
| default | `ollama-cloud/deepseek-v4-flash:0731` | Main workhorse |
| smol | `ollama-cloud/deepseek-v4-flash:0731` | Lightweight tasks |
| slow | `ollama-cloud/glm-5.2` | Thorough analysis |
| plan | `ollama-cloud/glm-5.2` | Architectural planning |
| designer | `ollama-cloud/glm-5.2` | UI/UX design |
| commit | `xiaomi/mimo-v2.5` | Commit messages |
| task | `xiaomi/mimo-v2.5` | Subagent work |
| advisor | `ollama-cloud/deepseek-v4-flash:0731` | Second-model review per turn |

---

## 5. Memory (mnemopi backend)

| Tool | Purpose |
|---|---|
| `retain` | Store a durable fact |
| `recall` | Search memories (auto-recalls on first turn) |
| `reflect` | Synthesize an answer across memories |
| `memory_edit` | Update/forget/invalidate memories |
| `learn` | Capture reusable lessons (autolearn) |
| `/memory view` / `stats` / `diagnose` | Manage the memory DB |

**Config:** `memory.backend: mnemopi` — local SQLite + embeddings (BAAI/bge-base-en-v1.5), per-project-tagged scoping.

---

## 6. Skills (auto-inherited from `.agents/`, `.claude/`, `.opencode/`)

| Source | Skills |
|---|---|
| **BMAD** (47) | PRD, sprint planning, architecture, code review, retrospectives, persona agents (PM/architect/dev/UX), testing (Murat), research, ideation |
| **WDS** (14) | Project setup, briefs, trigger mapping, scenarios, UX design, agentic development, asset generation, design systems, product evolution |
| **GitNexus** (6) | exploring, impact-analysis, debugging, refactoring, guide, cli |
| **OMO-slim bundled** | simplify, codemap, clonedeps, deepwork, reflect, verification-planning, worktrees |
| **OMP native** | `learn`/`manage_skill` for authoring new skills |

---

## 7. Web UIs & Services

| Service | URL | Purpose | Status |
|---|---|---|---|
| **Plane** (self-hosted) | http://localhost:8080 | Project management — boards, sprints, Gantt | ✅ Keep |
| **GitNexus** (web UI) | http://localhost:4747 | Code knowledge graph, dependency visualization | ✅ Keep |
| **CodeDebrief** (viewer) | `codedebrief view --no-open --port 8771` | Interactive workflow flowchart viewer | ✅ Keep |
| **OMP collab-web** | `/collab` in-session | Live session sharing (browser, QR) | 🟢 Native |
| **OMP omp-stats** | `omp-stats` | Usage/cost dashboard | 🟢 Native |
| **CloudCLI** | ~~localhost:3001~~ | Session dashboard | ❌ Abandoned (no Pi provider) |
| **opencode-mem** | ~~localhost:4748~~ | Memory dashboard | ❌ Abandoned (OpenCode plugin) |

---

## 8. Standalone Tools

| Tool | Purpose | Install | GitHub |
|---|---|---|---|
| **D2** (v0.7.1) | Architecture diagram scripting → SVG | 🔧 curl | https://github.com/d2lang/d2 |
| **Mermaid** | Diagram-as-code (rendered inline in OMP TUI) | 🟢 native | https://github.com/mermaid-js/mermaid |

---

## 9. Legacy / Archived

| Tool | Status | Notes |
|---|---|---|
| **Magic Context** | Removed | Replaced by opencode-mem → mnemopi |
| **DCP** | Removed | Replaced by OMP native compaction |
| **kanban-mcp** | Removed | Replaced by Plane |
| **opencode-codebase-index** | Removed | GitNexus covers |
| **opencode-plan-manager** | Removed | Plane + native plan mode |
| **opencode-skill-creator** | Removed | BMAD + native learn/manage_skill |
| **open-mem** | Removed | Replaced by opencode-mem → mnemopi |
| **opencode-mem** | Removed | Replaced by OMP mnemopi |
| **Mimo Code** | Abandoned | Experiment — OMP is the platform |
| **CloudCLI** | Abandoned | No Pi provider |
