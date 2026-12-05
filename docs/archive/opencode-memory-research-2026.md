# OpenCode Persistent Memory Options — Research Report (2026-08-08)

Scope: local-first, open-source, OpenCode-compatible memory solutions, given context-mode (mksglu/context-mode) is already installed.

---

## 1. Candidate comparison table

| # | Tool | Repo | Stars | License | Last push | OpenCode support | How it works |
|---|------|------|-------|---------|-----------|------------------|--------------|
| — | **open-mem (current)** | clopca/open-mem | 25 | MIT | 2026-03-04 (stalled ~5 mo) | Native plugin | Session capture + AI compression + context injection |
| 1 | **@modelcontextprotocol/server-memory** | modelcontextprotocol/servers (monorepo) | 89,344 (monorepo) | MIT | 2026-08-05 | Yes — generic MCP, add to `opencode.json` `mcp` block | Knowledge-graph (entities/relations/observations) in JSON file. Manual tool calls only — no auto-capture, no embeddings. Reference implementation, deliberately minimal. npm `2026.7.4` |
| 2 | **Mem0** | mem0ai/mem0 | 62,805 | Apache-2.0 | 2026-08-07 | **Official plugin** `@mem0/opencode-plugin` v0.2.2 (npm, 2026-07-22) | 9 native memory tools + lifecycle hooks (auto-search on session start, error lookup, compaction context) + 9 skills. **Cloud-first**: OpenCode plugin requires `MEM0_API_KEY` (m0-…). Self-hosted exists but the plugin path is cloud |
| 3 | **Zep** | getzep/zep | 4,818 | Apache-2.0 | 2026-08-08 | No OpenCode-specific integration found | Main repo is now examples/integrations for **Zep Cloud** (managed platform). Python/TS/Go SDKs. Not local-first |
| 4 | **opencode-lcm** | Plutarch01/opencode-lcm | 65 | MIT | 2026-07-26 (npm 0.14.5) | **Native plugin** — `"plugin": ["opencode-lcm"]` | "Lossless Context Memory": SQLite + FTS, session grep/describe, resume notes on compaction, retention policies. **Only candidate with explicit context-mode interop** (`interop: {contextMode: true, neverOverrideCompactionPrompt, ignoreToolPrefixes: ["ctx_"]}`) |
| 5 | **basic-memory** | basicmachines-co/basic-memory | 3,605 | **AGPL-3.0** | 2026-08-06 | Generic MCP server (works via `mcp` config); no OpenCode-specific docs found | Markdown knowledge base + MCP server, Obsidian-compatible, local-first. Used by Kilo Code. AGPL is a copyleft consideration |
| 6 | **nocturne_memory** | Dataojitori/nocturne_memory | 1,307 | MIT | 2026-08-03 | Generic MCP server (stdio/SSE/HTTP) — works with OpenCode | Visual graph memory, rollbackable, "drop-in replacement for OpenClaw". Python (pip). Browser dashboard |
| 7 | **Mnemon** | mnemon-dev/mnemon | 398 | Apache-2.0 | 2026-08-06 | **Explicit native support**: `mnemon setup --target opencode --yes` → skill in `.opencode/skills/`, guide in opencode.json, native plugin in `.opencode/plugins/` that injects recall before chat + compaction guidance | Single binary, LLM-supervised graph-based recall, cross-session knowledge |
| 8 | **Marm Memory** | Lyellr88/marm-memory | 326 | Apache-2.0 | 2026-08-06 | Generic MCP (HTTP/STDIO); README lists Claude Code/Codex/Grok/Gemini/VS Code/Cursor — **OpenCode not explicitly listed** | Local-first 3-in-1: session history + codebase indexing + concept graphs in SQLite. Python (`pip install marm-mcp-server`) |
| 9a | **opencode-mem** ⭐ | tickernelz/opencode-mem | **1,293** | MIT | **2026-08-08 (today)** | **Native plugin** — `"plugin": ["opencode-mem"]` | Embedded Turso/libSQL with native vector indexes (`F32_BLOB`, `vector_top_k`) — no separate vector DB. Auto-capture + auto-injection, container tags, web UI. npm v2.24.3 |
| 9b | **opencode-plugin-simple-memory** | ApplauseLab/opencode-plugin-simple-memory | 135 | MIT | 2026-06-19 | Native plugin | Simple persistent memory across sessions |

---

## 2. Does context-mode alone cover memory?

**No — context-mode is a context-management layer, not a memory layer.** It covers:

- Context window optimization (tool-output routing, sandboxed execution)
- FTS5 knowledge base (BM25 keyword retrieval via `ctx_index`/`ctx_search`)
- Session memory persistence (auto-captured events: decisions, errors, plans, user prompts)
- Session continuity (search-before-ask on resume)

What it does **not** do:

- No semantic/vector search (FTS5 is keyword-based; no embeddings)
- No automatic memory extraction/consolidation (no entity extraction, no "dreaming")
- No proactive injection of relevant memories into prompts (the model must call `ctx_search`)
- No knowledge graph
- Memory is event/session-oriented, not a durable facts store

**Verdict:** context-mode solves the *context* half ("the other half of the context problem" — its own tagline). A dedicated memory tool adds automatic capture, semantic recall, and proactive injection. They are **complementary, not redundant** — which is why opencode-lcm ships an explicit `interop` block for context-mode.

---

## 3. What mature OpenCode setups actually use (2026)

1. **opencode-mem** (tickernelz) — the de-facto standard. 1,293 stars, MIT, pushed today, local-first embedded vector DB, auto-capture + auto-injection. The dominant OpenCode-native memory plugin.
2. **Mem0** — the ecosystem heavyweight (62.8k stars) with an official OpenCode plugin, but cloud-first (API key required for the plugin path).
3. **Mnemon** — single-binary graph memory with first-class OpenCode setup.
4. **opencode-lcm** — niche but purpose-built for context-mode users.

---

## 4. Recommendation

**Primary: `opencode-mem` (tickernelz/opencode-mem)** — install via `"plugin": ["opencode-mem"]` in `opencode.json`.

Rationale:
- Largest traction among OpenCode-native memory plugins (1,293 stars) and the most active (pushed 2026-08-08)
- MIT license, local-first: embedded Turso/libSQL vector search, no external services, no API keys
- Auto-capture + auto-injection = zero-effort cross-session memory
- No conflict with context-mode: different hooks, complementary roles (context-mode = context savings/retrieval; opencode-mem = memory capture/recall)

**If you want explicit context-mode synergy: `opencode-lcm`** — the only candidate with a documented `interop` block for context-mode (avoids hook conflicts, `ignoreToolPrefixes: ["ctx_"]`). Smaller (65 stars) and narrower scope (lossless session memory rather than semantic memory).

**Runner-up: Mnemon** — if you prefer a single binary + graph-based recall with native OpenCode plugin support.

**Avoid for this use case:** Mem0 (cloud-first plugin path), Zep (cloud platform), basic-memory (AGPL-3.0 copyleft + no OpenCode-specific support), Marm (no explicit OpenCode support), server-memory (reference-grade, manual-only, no auto-capture).

**Migration from open-mem:** open-mem is stalled (last push 2026-03-04, 25 stars). Both opencode-mem and opencode-lcm are drop-in OpenCode plugins — remove `open-mem` from the plugin list, add the new one. No data migration path exists between them (different storage formats); treat open-mem's stored sessions as archival.
