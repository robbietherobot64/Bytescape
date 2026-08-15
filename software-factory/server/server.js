/**
 * Bytescape Software Factory — API Server
 *
 * Read-only JSON API over the trace store (SQLite/WAL).
 * Serves the dashboard UI when ./dashboard/index.html exists.
 * No websocket, no SSE — the dashboard polls, same as SSSF.
 *
 * Usage:
 *   node server.js                              # default port 4600
 *   node server.js --db /path/to/trace.db       # custom db path
 *   PORT=4601 node server.js                    # custom port
 *
 * Endpoints:
 *   GET /api/health                  — db status, session count
 *   GET /api/sessions?limit=200       — recent sessions (L1 list)
 *   GET /api/sessions/:id             — session detail with phases/tasks
 *   GET /api/sessions/:id/messages    — full message transcript (paginated)
 *   GET /api/sessions/:id/tool-calls  — all tool calls in a session
 *   GET /api/sessions/:id/tasks       — all subagent dispatches in a session
 *   GET /api/tool-calls?limit=500     — recent tool calls (live stream)
 *   GET /api/models/usage             — per-model token/cost breakdown
 *   GET /api/runs                     — best-of-3 runs
 *   GET /api/runs/:id                 — run detail with all sessions
 *   GET /api/analytics/model-winrate  — model win-rate stats
 *   GET /api/analytics/phase-duration — phase duration by model
 *   GET /api/analytics/tool-usage     — tool usage patterns
 *   POST /api/sessions/:id/archive    — archive/unarchive a session
 *   POST /api/runs/:id/winner         — set the winner of a best-of-3 run
 */

import Database from "better-sqlite3";
import { existsSync, statSync, readFileSync, readdirSync, mkdirSync, writeFileSync, appendFileSync, copyFileSync } from "node:fs";
import { join, resolve, dirname, sep, basename } from "node:path";
import { homedir } from "node:os";
import { createServer } from "node:http";
import { createServer as netListen, connect as netConnect } from "node:net";
import { execFileSync, spawn } from "node:child_process";
import { planeFetch, loadConfig } from "../plane-sync.js";

// ── Config ───────────────────────────────────────────────────────────────────

const PORT = Number(process.env.PORT || 4600);
const DASHBOARD_DIR = resolve(dirname(new URL(import.meta.url).pathname), "..", "dashboard");
const DEFAULT_DB = resolve(dirname(new URL(import.meta.url).pathname), "..", "db", "trace.db");
// Provider key store — the live OMP config the factory resolves --provider
// through. GET reads it masked; PUT/DELETE write-through (backup before first
// write). Fallback to the factory's checked-in placeholder if missing.
const MODELS_YML = resolve(homedir(), ".omp", "agent", "models.yml");
const MODELS_YML_BAK = MODELS_YML + ".bak";

// run_id → last respawn timestamp, for the stale-synthesis watchdog dedupe.
const respawnedAt = new Map();

function resolveDbPath() {
    const args = process.argv;
    const flagIdx = args.indexOf("--db");
    const inline = args.find(a => a.startsWith("--db="));
    return (flagIdx !== -1 ? args[flagIdx + 1] : undefined) ??
        inline?.slice("--db=".length) ??
        process.env.TRACE_DB ??
        DEFAULT_DB;
}

// ── Database ──────────────────────────────────────────────────────────────────

const DB_PATH = resolveDbPath();
if (!existsSync(DB_PATH)) {
    console.error(`[api] trace.db not found at ${DB_PATH}`);
    console.error(`[api] run the ingester first: node ingester/ingester.js --backfill`);
    process.exit(1);
}

const db = new Database(DB_PATH, { readonly: true });
db.pragma("busy_timeout = 5000");

// Apply schema (idempotent) so tables like `synthesis` exist even before the
// runner has once. The main connection is read-only; use a writer briefly.
try {
    const schemaPath = resolve(dirname(new URL(import.meta.url).pathname), "..", "db", "schema.sql");
    const writer = new Database(DB_PATH);
    writer.pragma("busy_timeout = 5000");
    writer.exec(readFileSync(schemaPath, "utf8"));
    // previews v2: per-app rows (run_id, team, app). Rebuild if an old
    // (run_id, team) table is present, preserving live rows.
    // synthesis v2: base_commit (the pre-merge HEAD the sprint diffed against).
    // Required so merged-preview diffs survive correction commits on top of the
    // merge (HEAD^ would then point at the previous merge commit instead of the
    // launch base).
    try {
        const scols = writer.prepare("PRAGMA table_info(synthesis)").all().map(c => c.name);
        if (!scols.includes("base_commit")) {
            writer.exec("ALTER TABLE synthesis ADD COLUMN base_commit TEXT");
            console.log("[api] synthesis schema migrated (base_commit)");
        }
    } catch (e) {
        console.error(`[api] synthesis migration warning: ${e.message}`);
    }
    // synthesis v3: next-sprint suggestion + auto-launch. The review panel
    // shows the suggested next sprint from the Plane backlog; approving the
    // fusion with auto_launch kicks it off the moment the merged state lands.
    try {
        const scols = writer.prepare("PRAGMA table_info(synthesis)").all().map(c => c.name);
        if (!scols.includes("next_sprint_json")) {
            writer.exec("ALTER TABLE synthesis ADD COLUMN next_sprint_json TEXT");
            console.log("[api] synthesis schema migrated (next_sprint_json)");
        }
        if (!scols.includes("auto_launch")) {
            writer.exec("ALTER TABLE synthesis ADD COLUMN auto_launch INTEGER NOT NULL DEFAULT 0");
            console.log("[api] synthesis schema migrated (auto_launch)");
        }
        if (!scols.includes("next_sprint_launched_at")) {
            writer.exec("ALTER TABLE synthesis ADD COLUMN next_sprint_launched_at TEXT");
            console.log("[api] synthesis schema migrated (next_sprint_launched_at)");
        }
    } catch (e) {
        console.error(`[api] synthesis v3 migration warning: ${e.message}`);
    }
    try {
        const pcols = writer.prepare("PRAGMA table_info(previews)").all().map(c => c.name);
        if (pcols.length && !pcols.includes("app")) {
            const old = writer.prepare("SELECT * FROM previews").all();
            writer.exec("DROP TABLE previews");
            writer.exec(`CREATE TABLE previews (
                run_id TEXT NOT NULL, team TEXT NOT NULL, app TEXT NOT NULL DEFAULT 'backend',
                kind TEXT NOT NULL DEFAULT 'none', label TEXT, port INTEGER, url TEXT, pid INTEGER,
                status TEXT NOT NULL DEFAULT 'stopped', error TEXT, log_file TEXT,
                created_at TEXT, updated_at TEXT, PRIMARY KEY (run_id, team, app))`);
            const ins = writer.prepare("INSERT OR IGNORE INTO previews (run_id, team, app, kind, label, port, url, pid, status, error, log_file, created_at, updated_at) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?)");
            const now = new Date().toISOString();
            for (const r of old) {
                const app = r.kind === "vite" ? "frontend" : r.kind === "docs" ? "docs" : "backend";
                ins.run(r.run_id, r.team, app, r.kind, r.label, r.port, r.url, r.pid, r.status, r.error, r.log_file, r.created_at || now, r.updated_at || now);
            }
            console.log(`[api] previews schema migrated to per-app rows (${old.length} rows preserved)`);
        }
    } catch (e) {
        console.error(`[api] previews migration warning: ${e.message}`);
    }
    writer.close();
} catch (e) {
    console.error(`[api] schema apply warning: ${e.message}`);
}

const journalMode = db.pragma("journal_mode", { simple: true });
console.log(`[api] db: ${DB_PATH} [journal_mode=${journalMode}]`);

// ── Helpers ──────────────────────────────────────────────────────────────────

function json(data, status = 200) {
    return { status, headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" }, body: JSON.stringify(data) };
}

function notFound(msg) {
    return json({ error: msg }, 404);
}

// Minimal HTML escaping for server-rendered pages (dashboard has its own).
function escHtml(s) {
    return String(s ?? "").replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

function intQuery(url, key, fallback) {
    const raw = url.searchParams.get(key);
    if (!raw || raw.trim() === "") return fallback;
    const n = parseInt(raw, 10);
    return Number.isFinite(n) ? n : fallback;
}

const SAFE_SEGMENT = /^[A-Za-z0-9._-]+$/;

// Strip Plane rich-text HTML into a plain-text brief (paragraphs → newlines).
function htmlToText(html) {
    if (!html) return "";
    return String(html)
        .replace(/<br\s*\/?\s*>/gi, "\n")
        .replace(/<\/(p|div|li|h[1-6]|pre|blockquote|ol|ul)>/gi, "\n")
        .replace(/<li[^>]*>/gi, "- ")
        .replace(/<[^>]+>/g, "")
        .replace(/&nbsp;/g, " ")
        .replace(/&amp;/g, "&")
        .replace(/&lt;/g, "<")
        .replace(/&gt;/g, ">")
        .replace(/&quot;/g, '"')
        .replace(/&#39;/g, "'")
        .replace(/\n{3,}/g, "\n\n")
        .trim();
}

// ── Provider config (models.yml) ─────────────────────────────────────────────
// The dashboard's Providers screen manages ~/.omp/agent/models.yml — OMP's live
// provider registry. Read is masked; write-through preserves the leading comment
// block and only touches the `providers:` section. Backed up before first write.

function maskKey(key) {
    if (!key) return "";
    if (key.length <= 8) return key.slice(0, 2) + "…";
    return key.slice(0, 4) + "…" + key.slice(-4);
}

// Parse models.yml into { header: string (leading # comment lines + blank lines
// before `providers:`), providers: { name: { baseUrl, api, apiKey, models: [id] } } }.
// Tolerant of the existing file's exact format; falls back to the checked-in
// placeholder if the live file is missing.
function readModelsYml() {
    let text;
    try {
        text = readFileSync(MODELS_YML, "utf8");
    } catch {
        try {
            text = readFileSync(resolve(dirname(new URL(import.meta.url).pathname), "..", "models-placeholder.yml"), "utf8");
        } catch { text = "providers: {}\n"; }
    }
    const lines = text.split("\n");
    const providers = {};
    let header = [];
    let i = 0;
    // Collect header: comment lines and blank lines before the first non-# content.
    while (i < lines.length) {
        const ln = lines[i];
        if (ln.trim() === "" || ln.trim().startsWith("#")) { header.push(ln); i++; continue; }
        break;
    }
    // Skip any other top-level keys until we hit `providers:`.
    while (i < lines.length && !/^providers:/.test(lines[i])) { i++; }
    i++; // consume "providers:"
    let current = null;
    let provIndent = -1; // indent level of provider-name lines (e.g. 2 for "  xiaomi:")
    const trailing = []; // comment lines after the last provider (preserved on write)
    let sawProvider = false;
    for (; i < lines.length; i++) {
        const ln = lines[i];
        const trimmed = ln.trim();
        if (trimmed === "" || trimmed.startsWith("#")) { if (!sawProvider) continue; trailing.push(ln); continue; }
        const indent = ln.match(/^\s*/)[0].length;
        // provider name: "  name:" — indented but followed by deeper indented keys.
        if (/^[A-Za-z0-9_-]+:\s*$/.test(trimmed) && indent > 0 && provIndent === -1) {
            provIndent = indent;
            current = trimmed.slice(0, -1);
            providers[current] = { baseUrl: "", api: "openai-completions", apiKey: "", models: [] };
            sawProvider = true;
            continue;
        }
        // Handle the rare column-0 "providers:" children? Not here — providers are always indented.
        if (!current) continue;
        if (indent <= provIndent && /^[A-Za-z0-9_-]+:\s*$/.test(trimmed)) {
            // A new sibling provider at the same indent as the current one.
            current = trimmed.slice(0, -1);
            providers[current] = { baseUrl: "", api: "openai-completions", apiKey: "", models: [] };
            sawProvider = true;
            continue;
        }
        if (indent <= provIndent) continue; // dedent or unrelated
        const idm = ln.match(/^(\s*)-\s*id:\s*(.+)$/);
        if (idm) { providers[current].models.push(idm[2].trim()); continue; }
        const m = ln.match(/^(\s+)([A-Za-z0-9_./-]+):(?:\s*(.*))?$/);
        if (!m) continue;
        const key = m[2], val = (m[3] || "").trim();
        if (key === "baseUrl") providers[current].baseUrl = val;
        else if (key === "api") providers[current].api = val || "openai-completions";
        else if (key === "apiKey") providers[current].apiKey = val;
        else if (key === "models") { /* - id: lines handled above */ }
    }
    // Collapse the trailing-comment list to skip blank lines already handled and
    // keep only the comment block between the last provider and EOF.
    return { header, providers, trailing };
}

// Serialize { header, providers } back to models.yml text. Emits the header
// block verbatim, then a `providers:` section with each provider's
// baseUrl/api/apiKey/models. Deterministic ordering by insertion order.
function writeModelsYml({ header, providers, trailing = [] }) {
    // First write: back up the original once so a bad rewrite is recoverable.
    if (!existsSync(MODELS_YML_BAK) && existsSync(MODELS_YML)) {
        try { copyFileSync(MODELS_YML, MODELS_YML_BAK); } catch {}
    }
    const out = [];
    for (const l of header) out.push(l);
    if (out.length && out[out.length - 1].trim() !== "") out.push("");
    out.push("providers:");
    for (const [name, p] of Object.entries(providers)) {
        out.push(`  ${name}:`);
        if (p.baseUrl) out.push(`    baseUrl: ${p.baseUrl}`);
        if (p.api) out.push(`    api: ${p.api}`);
        out.push(`    apiKey: ${p.apiKey}`);
        if (p.models && p.models.length) {
            out.push("    models:");
            for (const mid of p.models) out.push(`      - id: ${mid}`);
        }
    }
    // Preserve interspersed/trailing comment blocks (e.g. the OpenCode Go key
    // rotation docs) so a write-through never destroys documentation.
    if (trailing.length) {
        out.push("");
        for (const l of trailing) out.push(l);
    }
    out.push("");
    writeFileSync(MODELS_YML, out.join("\n"));
    return out.join("\n");
}

// ── Query helpers ─────────────────────────────────────────────────────────────

function getSessionAggregates(sessionId) {
    return db.prepare(`
        SELECT
            COALESCE(SUM(total_tokens), 0) as totalTokens,
            COALESCE(SUM(total_cost), 0) as totalCost,
            COALESCE(SUM(input_tokens), 0) as inputTokens,
            COALESCE(SUM(output_tokens), 0) as outputTokens,
            COALESCE(SUM(cache_read), 0) as cacheRead,
            COALESCE(SUM(cache_write), 0) as cacheWrite,
            COALESCE(SUM(reasoning_tokens), 0) as reasoningTokens,
            COALESCE(SUM(duration_ms), 0) as durationMs
        FROM messages WHERE session_id = ?
    `).get(sessionId);
}

// ── Route handlers ────────────────────────────────────────────────────────────

const routes = [];

function route(method, pattern, handler) {
    routes.push({ method, pattern: new RegExp(`^${pattern}$`), handler });
}

// GET /api/health
route("GET", "/api/health", () => {
    const count = db.prepare("SELECT COUNT(*) as c FROM sessions").get();
    return json({
        ok: true,
        db: DB_PATH,
        journal_mode: String(journalMode),
        sessions: count.c,
        dashboard_dir: DASHBOARD_DIR,
        dashboard_built: existsSync(join(DASHBOARD_DIR, "index.html")),
    });
});

// GET /api/sessions?limit=200&status=running
route("GET", "/api/sessions", (req, url) => {
    const limit = Math.min(intQuery(url, "limit", 200), 1000);
    const statusFilter = url.searchParams.get("status");
    const rows = db.prepare(`
        SELECT id, project, title, started_at, ended_at, model, provider, cwd,
               status, total_tokens, total_cost, duration_ms, run_id, is_archived
        FROM sessions
        WHERE COALESCE(is_archived, 0) = 0
          AND (? IS NULL OR status = ?)
        ORDER BY started_at DESC
        LIMIT ?
    `).all(statusFilter, statusFilter, limit);

    // Embed task summaries for each session
    if (rows.length > 0) {
        const ids = rows.map(r => r.id);
        const placeholders = ids.map(() => "?").join(", ");
        const tasks = db.prepare(`
            SELECT session_id, id, label, agent_type, status, started_at, ended_at, model, subagent_count
            FROM tasks WHERE session_id IN (${placeholders})
            ORDER BY started_at
        `).all(...ids);

        const taskMap = new Map();
        for (const t of tasks) {
            if (!taskMap.has(t.session_id)) taskMap.set(t.session_id, []);
            taskMap.get(t.session_id).push(t);
        }

        for (const row of rows) {
            row.tasks = taskMap.get(row.id) || [];
            row.task_count = row.tasks.length;
        }
    }

    return json(rows);
});

// GET /api/sessions/:id
route("GET", "/api/sessions/([^/]+)", (req, url, params) => {
    const id = params[1];
    if (!SAFE_SEGMENT.test(id)) return json({ error: "invalid id" }, 400);

    const session = db.prepare(`
        SELECT * FROM sessions WHERE id = ?
    `).get(id);
    if (!session) return notFound(`no session ${id}`);

    // Tasks with their tool calls
    const tasks = db.prepare(`
        SELECT * FROM tasks WHERE session_id = ? ORDER BY started_at
    `).all(id);

    // Model changes
    const modelChanges = db.prepare(`
        SELECT model, is_fallback, timestamp FROM model_changes WHERE session_id = ? ORDER BY timestamp
    `).all(id);

    // Aggregate usage
    const usage = getSessionAggregates(id);

    return json({ session, usage, tasks, model_changes: modelChanges });
});

// GET /api/sessions/:id/messages?limit=500&offset=0
route("GET", "/api/sessions/([^/]+)/messages", (req, url, params) => {
    const id = params[1];
    if (!SAFE_SEGMENT.test(id)) return json({ error: "invalid id" }, 400);
    const limit = Math.min(intQuery(url, "limit", 500), 5000);
    const offset = intQuery(url, "offset", 0);

    const rows = db.prepare(`
        SELECT seq, role, provider, model, content_json,
               input_tokens, output_tokens, total_tokens, total_cost,
               duration_ms, ttff_ms, timestamp
        FROM messages WHERE session_id = ?
        ORDER BY seq LIMIT ? OFFSET ?
    `).all(id, limit, offset);

    return json({ messages: rows, offset, limit });
});

// GET /api/sessions/:id/tool-calls
route("GET", "/api/sessions/([^/]+)/tool-calls", (req, url, params) => {
    const id = params[1];
    if (!SAFE_SEGMENT.test(id)) return json({ error: "invalid id" }, 400);

    const rows = db.prepare(`
        SELECT tc.*, NULL as timestamp
        FROM tool_calls tc
        WHERE tc.session_id = ?
        ORDER BY tc.id
    `).all(id);

    return json(rows);
});

// GET /api/sessions/:id/tasks
route("GET", "/api/sessions/([^/]+)/tasks", (req, url, params) => {
    const id = params[1];
    if (!SAFE_SEGMENT.test(id)) return json({ error: "invalid id" }, 400);

    const rows = db.prepare(`
        SELECT * FROM tasks WHERE session_id = ? ORDER BY started_at
    `).all(id);

    return json(rows);
});

// GET /api/sessions/:id/live — recent messages + tool calls for live stream view
route("GET", "/api/sessions/([^/]+)/live", (req, url, params) => {
    const id = params[1];
    if (!SAFE_SEGMENT.test(id)) return json({ error: "invalid id" }, 400);

    const session = db.prepare("SELECT id, model, provider, status, cwd, run_id, total_tokens, total_cost FROM sessions WHERE id = ?").get(id);
    if (!session) return notFound(`no session ${id}`);

    const messages = db.prepare(`
        SELECT seq, role, model, provider,
               total_tokens, total_cost, duration_ms, ttff_ms,
               timestamp,
               CASE
                 WHEN content_json LIKE '%toolCall%' THEN 'tool_call'
                 WHEN content_json LIKE '%"type":"text"%' THEN 'text'
                 WHEN content_json LIKE '%"type":"thinking"%' THEN 'thinking'
                 WHEN content_json LIKE '%"type":"toolResult"%' THEN 'tool_result'
                 ELSE 'other'
               END as content_type,
               content_json
        FROM messages WHERE session_id = ?
        ORDER BY seq DESC LIMIT 20
    `).all(id);

    const toolCalls = db.prepare(`
        SELECT tool_call_id, tool_name, intent, started_at, duration_ms,
               CASE WHEN result_json IS NOT NULL THEN 1 ELSE 0 END as has_result
        FROM tool_calls WHERE session_id = ?
        ORDER BY started_at DESC LIMIT 50
    `).all(id);

    const counts = db.prepare(`
        SELECT
            (SELECT COUNT(*) FROM messages WHERE session_id = ?) as message_count,
            (SELECT COUNT(*) FROM tool_calls WHERE session_id = ?) as tool_call_count
    `).get(id, id);

    return json({
        session,
        messages: messages.map(m => ({
            ...m,
            content_json: m.content_json ? m.content_json.substring(0, 2000) : null,
        })),
        toolCalls,
        counts,
    });
});

// GET /api/tool-calls?limit=500
route("GET", "/api/tool-calls", (req, url) => {
    const limit = Math.min(intQuery(url, "limit", 500), 5000);
    const rows = db.prepare(`
        SELECT tc.id, tc.session_id, tc.task_id, tc.tool_call_id, tc.tool_name,
               tc.intent, tc.started_at, tc.ended_at, tc.duration_ms, tc.is_subagent,
               s.title as session_title, s.model as session_model
        FROM tool_calls tc
        JOIN sessions s ON s.id = tc.session_id
        ORDER BY tc.id DESC
        LIMIT ?
    `).all(limit);

    return json(rows);
});

// GET /api/models/usage
route("GET", "/api/models/usage", () => {
    const rows = db.prepare(`
        SELECT
            model,
            provider,
            COUNT(DISTINCT session_id) as session_count,
            SUM(total_tokens) as total_tokens,
            SUM(total_cost) as total_cost,
            SUM(input_tokens) as input_tokens,
            SUM(output_tokens) as output_tokens,
            SUM(cache_read) as cache_read,
            SUM(cache_write) as cache_write,
            SUM(reasoning_tokens) as reasoning_tokens,
            SUM(duration_ms) as duration_ms,
            COUNT(*) as message_count
        FROM messages
        WHERE model IS NOT NULL
        GROUP BY model, provider
        ORDER BY total_cost DESC
    `).all();

    return json(rows);
});

// GET /api/runs
route("GET", "/api/runs", async () => {
    const rows = db.prepare(`
        SELECT r.*,
               (SELECT COUNT(*) FROM sessions s WHERE s.run_id = r.id) as session_count,
               (SELECT GROUP_CONCAT(model, ', ') FROM sessions s WHERE s.run_id = r.id) as models
        FROM runs r
        ORDER BY r.started_at DESC
    `).all();

    // Auto-trigger the synthesis review: a run whose sessions are ALL finished
    // (still 'running' in the runs table, not yet merged/cancelled) gets an
    // orchestrator review. INSERT OR IGNORE on the synthesis row makes this
    // race-safe across concurrent polls — only the first poll spawns.
    autoTriggerSynthesis();

    staleSynthesisWatchdog();

    // Auto-launch: fusion approved with auto_launch + merged → start the next
    // sprint from the backlog suggestion. Also driven by a 15s server timer.
    try {
        await autoLaunchPendingSprints();
    } catch (e) {
        console.error(`[api] auto-launch check failed: ${e.message}`);
    }

    return json(rows);
});

// GET /api/feedback — feedback loop history (run → iteration chain)
route("GET", "/api/feedback", () => {
    const rows = db.prepare(`
        SELECT f.*, r.status as run_status, r.winner_model
        FROM feedback f
        JOIN runs r ON r.id = f.iteration_run_id
        ORDER BY f.created_at DESC
    `).all();
    return json(rows);
});

// GET /api/feedback/tickets — ALL feedback tickets, newest first. Each row
// carries a derived state: 'pending' (iteration_run_id NULL — attachable to a
// new sprint) or 'iterating' (linked to an iteration run). Consumed tickets
// stay visible so the dashboard shows the full ticket history.
route("GET", "/api/feedback/tickets", () => {
    const rows = db.prepare(`
        SELECT f.*, r.brief as source_brief,
               it.status as iter_run_status, it.winner_model as iter_winner,
               CASE WHEN f.iteration_run_id IS NULL THEN 'pending' ELSE 'iterating' END as state
        FROM feedback f
        LEFT JOIN runs r ON r.id = f.run_id
        LEFT JOIN runs it ON it.id = f.iteration_run_id
        ORDER BY f.created_at DESC
    `).all();
    return json(rows);
});

// ── Issues ────────────────────────────────────────────────────────────────────

// GET /api/issues — all tracked issues, newest first
route("GET", "/api/issues", () => {
    const rows = db.prepare(`
        SELECT * FROM issues
        ORDER BY CASE status WHEN 'created' THEN 0 WHEN 'in_progress' THEN 1 ELSE 2 END, created_at DESC
    `).all();
    return json(rows);
});

// POST /api/issues — create an issue from the Issues screen feedback box
route("POST", "/api/issues", async (req, url, params) => {
    const body = await readBody(req);
    const feedback = (body.feedback || "").trim();
    const sourceRunId = body.source_run_id || null;
    if (!feedback) return json({ error: "feedback required" }, 400);
    if (sourceRunId && !SAFE_SEGMENT.test(sourceRunId)) return json({ error: "invalid source_run_id" }, 400);

    const writerDb = new Database(DB_PATH);
    writerDb.pragma("busy_timeout = 5000");
    const now = new Date().toISOString();
    const result = writerDb.prepare(`
        INSERT INTO issues (feedback, status, source_run_id, created_at, updated_at)
        VALUES (?, 'created', ?, ?, ?)
    `).run(feedback, sourceRunId, now, now);
    writerDb.close();

    return json({ id: result.lastInsertRowid, feedback, status: "created", created_at: now }, 201);
});

// POST /api/issues/:id/status — set status: created | in_progress | fixed
route("POST", "/api/issues/([^/]+)/status", async (req, url, params) => {
    const id = params[1];
    if (!/^\d+$/.test(id)) return json({ error: "invalid issue id" }, 400);
    const body = await readBody(req);
    const status = (body.status || "").trim();
    if (!["created", "in_progress", "fixed"].includes(status)) {
        return json({ error: "status must be created, in_progress, or fixed" }, 400);
    }

    const writerDb = new Database(DB_PATH);
    writerDb.pragma("busy_timeout = 5000");
    const result = writerDb.prepare(`
        UPDATE issues SET status = ?, updated_at = ? WHERE id = ?
    `).run(status, new Date().toISOString(), Number(id));
    writerDb.close();

    return result.changes > 0
        ? json({ id: Number(id), status })
        : notFound(`no issue ${id}`);
});

// GET /api/models — catalog of models the Add Sprint screen can choose from.
// Derived live from ~/.omp/agent/models.yml (the provider registry) so dead
// models (deprecated providers, out-of-compute routes) never appear — the
// catalog always reflects what OMP can actually dial.
route("GET", "/api/models", () => {
    const { providers } = readModelsYml();
    const out = [];
    for (const [name, p] of Object.entries(providers)) {
        const label = p.baseUrl ? shortProviderLabel(name) : name;
        if (p.models && p.models.length) {
            for (const mid of p.models) {
                out.push({ id: `${name}/${mid}`, label: `${label} · ${mid}`, provider: name, model: mid });
            }
        } else {
            out.push({ id: name, label: `${label} (no models)`, provider: name, model: "" });
        }
    }
    return json(out);
});

// Short, human-friendly provider label from baseURL for catalog listing.
function shortProviderLabel(name) {
    const map = { xiaomi: "MiMo", nvidia: "GLM (Nvidia)", zai: "GLM (Z.ai)", openrouter: "OpenRouter" };
    return map[name] || name;
}

// GET /api/plane/stories — stories from the Plane board, one-click brief loading.
// Each story carries its plain-text description (the brief) + identifier, so the
// Add Sprint modal can fill the brief box without copy/paste. Best-effort: on
// failure returns an empty list so the modal still works with manual entry.
route("GET", "/api/plane/stories", async () => {
    const { projectPrefix } = loadConfig();
    const [issuesR, statesR] = await Promise.all([
        planeFetch("/issues/?per_page=200"),
        planeFetch("/states/"),
    ]);
    if (!issuesR.ok || !statesR.ok) {
        return json({ stories: [], error: `plane unavailable: ${issuesR.error || statesR.error || "unknown"}` });
    }
    const states = {};
    for (const s of statesR.data?.results || []) states[s.id] = s.name;
    const EXCLUDE = new Set(["Done", "Cancelled"]);
    const stories = (issuesR.data?.results || [])
        .filter(i => !EXCLUDE.has(states[i.state] || ""))
        .map(i => ({
            id: i.id,
            identifier: `${projectPrefix}-${i.sequence_id}`,
            sequence_id: i.sequence_id,
            name: i.name || "",
            priority: i.priority || "none",
            state: states[i.state] || "unknown",
            description: htmlToText(i.description_html),
        }))
        .sort((a, b) => a.state.localeCompare(b.state) || a.name.localeCompare(b.name));
    return json({ stories });
});

// GET /api/runs/:id
route("GET", "/api/runs/([^/]+)", (req, url, params) => {
    const id = params[1];
    const run = db.prepare("SELECT * FROM runs WHERE id = ?").get(id);
    if (!run) return notFound(`no run ${id}`);

    const sessions = db.prepare(`
        SELECT id, project, title, started_at, ended_at, model, provider,
               status, total_tokens, total_cost, duration_ms
        FROM sessions WHERE run_id = ?
        ORDER BY started_at
    `).all(id);

    return json({ run, sessions });
});

// GET /api/runs/:id/sessions/live — session tracker: every agent for this run
// (team worktrees + the synthesis orchestrator, found by cwd match) with the
// latest ingested activity. The ingester streams omp jsonl → trace.db, so
// last_tool_call / last_message are live (seconds-old) without touching the
// session files here.
route("GET", "/api/runs/([^/]+)/sessions/live", (req, url, params) => {
    const id = params[1];
    if (!SAFE_SEGMENT.test(id)) return json({ error: "invalid id" }, 400);
    const run = db.prepare("SELECT id, status, started_at FROM runs WHERE id = ?").get(id);
    if (!run) return notFound(`no run ${id}`);

    const sessions = db.prepare(`
        SELECT id, title, cwd, model, provider, status, started_at, ended_at,
               total_tokens, total_cost, duration_ms
        FROM sessions
        WHERE run_id = ? OR cwd LIKE ?
        ORDER BY started_at
    `).all(id, `%${id}%`);

    const out = [];
    for (const s of sessions) {
        const tm = /\/team-([A-Z])(?:\/|$)/.exec(s.cwd || "");
        const isRunDir = (s.cwd || "").includes(id) && !tm;
        const lastTc = db.prepare(`
            SELECT tool_name, intent, started_at FROM tool_calls
            WHERE session_id = ? ORDER BY id DESC LIMIT 1
        `).get(s.id);
        const lastMsg = db.prepare(`
            SELECT role, content_json FROM messages
            WHERE session_id = ? ORDER BY seq DESC LIMIT 1
        `).get(s.id);
        out.push({
            id: s.id,
            role: tm ? "team" : (isRunDir ? "orchestrator" : "other"),
            letter: tm ? tm[1] : null,
            model: s.model, provider: s.provider, status: s.status,
            started_at: s.started_at, ended_at: s.ended_at,
            total_tokens: s.total_tokens, total_cost: s.total_cost, duration_ms: s.duration_ms,
            tool_call_count: db.prepare("SELECT COUNT(*) AS c FROM tool_calls WHERE session_id = ?").get(s.id).c,
            message_count: db.prepare("SELECT COUNT(*) AS c FROM messages WHERE session_id = ?").get(s.id).c,
            last_tool_call: lastTc || null,
            last_message: lastMsg ? {
                role: lastMsg.role,
                excerpt: String(lastMsg.content_json || "").replace(/\\n/g, " ").slice(0, 300),
            } : null,
        });
    }
    return json({ run: { id: run.id, status: run.status, started_at: run.started_at }, sessions: out });
});

// POST /api/runs/:id/winner
route("POST", "/api/runs/([^/]+)/winner", async (req, url, params) => {
    const id = params[1];
    const body = await readBody(req);
    const sessionId = body.session_id;
    const reason = body.reason || null;

    if (!sessionId) return json({ error: "session_id required" }, 400);

    const session = db.prepare("SELECT model FROM sessions WHERE id = ?").get(sessionId);
    if (!session) return json({ error: "session not found" }, 404);

    // Open a writer connection (the main connection is readonly)
    const writerDb = new Database(DB_PATH);
    writerDb.pragma("busy_timeout = 5000");
    writerDb.prepare(`
        UPDATE runs SET winner_session_id = ?, winner_model = ?, winner_reason = ?, ended_at = COALESCE(ended_at, datetime('now'))
        WHERE id = ?
    `).run(sessionId, session.model, reason, id);
    writerDb.close();

    return json({ run_id: id, winner_session_id: sessionId, winner_model: session.model });
});

// POST /api/runs/:id/winner-and-iterate — pick winner + feedback, launch next iteration
// Spawns the runner detached (merge winner → record → launch iteration) and
// returns immediately. The dashboard polls /api/runs to see the new run appear.
route("POST", "/api/runs/([^/]+)/winner-and-iterate", async (req, url, params) => {
    const id = params[1];
    const body = await readBody(req);
    const teamLetter = (body.team_letter || "").toUpperCase();
    const feedback = (body.feedback || "").trim();

    if (!teamLetter || !feedback) {
        return json({ error: "team_letter and feedback required" }, 400);
    }
    if (!/^[A-Z]$/.test(teamLetter)) {
        return json({ error: "team_letter must be A-Z (D = draw)" }, 400);
    }

    const run = db.prepare("SELECT id, status FROM runs WHERE id = ?").get(id);
    if (!run) return json({ error: `no run ${id}` }, 404);
    if (run.status === "completed") return json({ error: `run ${id} already completed` }, 409);

    // Spawn the runner detached — it merges the winner, records it, and
    // launches the next iteration. Detached so it survives this server.
    const { spawn } = await import("node:child_process");
    const runnerPath = resolve(dirname(new URL(import.meta.url).pathname), "..", "best-of-3.js");
    const child = spawn("node", [runnerPath, "--winner-and-iterate", id, teamLetter, feedback, "--no-previews"], {
        cwd: resolve(dirname(new URL(import.meta.url).pathname), ".."),
        detached: true,
        stdio: "ignore",
        env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
    });
    child.unref();

    return json({ run_id: id, team_letter: teamLetter, feedback, status: "launched" });
});

// POST /api/runs/:id/winner-and-merge — pick winner + merge, store feedback as a
// ticket, NO new iteration. Spawns the runner detached (merge winner → record →
// insert feedback ticket with iteration_run_id NULL) and returns immediately.
// The ticket can be kicked off later via node best-of-3.js --iterate-ticket <id>.
route("POST", "/api/runs/([^/]+)/winner-and-merge", async (req, url, params) => {
    const id = params[1];
    const body = await readBody(req);
    const teamLetter = (body.team_letter || "").toUpperCase();
    const feedback = (body.feedback || "").trim();

    if (!teamLetter) {
        return json({ error: "team_letter required" }, 400);
    }
    if (!/^[A-Z]$/.test(teamLetter)) {
        return json({ error: "team_letter must be A-Z (D = draw)" }, 400);
    }

    const run = db.prepare("SELECT id, status FROM runs WHERE id = ?").get(id);
    if (!run) return json({ error: `no run ${id}` }, 404);
    if (run.status === "completed") return json({ error: `run ${id} already completed` }, 409);

    // Spawn the runner detached — merges winner, records it, stores feedback
    // as a ticket. Feedback is optional; without it no ticket is created.
    // Output is captured to a log file so failures are visible.
    const { spawn } = await import("node:child_process");
    const { mkdirSync, appendFileSync } = await import("node:fs");
    const runnerPath = resolve(dirname(new URL(import.meta.url).pathname), "..", "best-of-3.js");
    const runnerArgs = ["--winner-and-store", id, teamLetter];
    if (feedback) runnerArgs.push(feedback);
    const logDir = resolve(dirname(new URL(import.meta.url).pathname), "..", "logs");
    mkdirSync(logDir, { recursive: true });
    const logFile = `${logDir}/winner-and-store-${id}.log`;
    appendFileSync(logFile, `\n===== ${new Date().toISOString()} — ${teamLetter} — ${feedback?.substring(0, 60) || "(no feedback)"} =====\n`);
    const child = spawn("node", [runnerPath, ...runnerArgs], {
        cwd: resolve(dirname(new URL(import.meta.url).pathname), ".."),
        detached: true,
        stdio: ["ignore", "pipe", "pipe"],
        env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
    });
    child.stdout.on("data", d => appendFileSync(logFile, d));
    child.stderr.on("data", d => appendFileSync(logFile, `[stderr] ${d}`));
    child.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));
    child.unref();

    return json({ run_id: id, team_letter: teamLetter, feedback, status: "merged", log: logFile });
});

// POST /api/runs/:id/draw-merge-best — draw outcome: all teams good enough, no
// model wins. Merge the team whose model has the highest win rate (ties broken
// by lowest session cost) and launch the next iteration with feedback.
// Spawns the runner detached (--winner-and-iterate) and returns immediately.
route("POST", "/api/runs/([^/]+)/draw-merge-best", async (req, url, params) => {
    const id = params[1];
    const body = await readBody(req);
    const feedback = (body.feedback || "").trim();
    if (!feedback) return json({ error: "feedback required" }, 400);

    const run = db.prepare("SELECT id, status FROM runs WHERE id = ?").get(id);
    if (!run) return json({ error: `no run ${id}` }, 404);
    if (run.status === "completed") return json({ error: `run ${id} already completed` }, 409);

    // Teams = the run's sessions, mapped to letters from their worktree cwd
    const sessions = db.prepare(`
        SELECT model, provider, total_cost, cwd
        FROM sessions WHERE run_id = ? ORDER BY started_at
    `).all(id);
    if (sessions.length === 0) return json({ error: `run ${id} has no sessions` }, 409);
    const teams = sessions.map((s, i) => {
        const m = /\/team-([A-Z])(?:\/|$)/.exec(s.cwd || "");
        return {
            letter: m ? m[1] : String.fromCharCode(65 + i),
            model: s.model || "?",
            cost: Number(s.total_cost) || 0,
        };
    });

    // Win counts per model (bare names, draws + solo excluded — same basis as
    // the analytics win-rate chart)
    const winRows = db.prepare(`
        SELECT winner_model as model, COUNT(*) as wins
        FROM runs WHERE winner_model IS NOT NULL AND winner_model != 'draw' AND solo IS NOT 1
        GROUP BY winner_model
    `).all();
    const wins = Object.fromEntries(winRows.map(w => [w.model, w.wins]));

    // Pick: highest win count; tie → lowest session cost; tie → earliest letter
    teams.forEach(t => t.wins = wins[t.model] || 0);
    teams.sort((a, b) => b.wins - a.wins || a.cost - b.cost || a.letter.localeCompare(b.letter));
    const best = teams[0];

    const { spawn } = await import("node:child_process");
    const { mkdirSync, appendFileSync } = await import("node:fs");
    const runnerPath = resolve(dirname(new URL(import.meta.url).pathname), "..", "best-of-3.js");
    const logDir = resolve(dirname(new URL(import.meta.url).pathname), "..", "logs");
    mkdirSync(logDir, { recursive: true });
    const logFile = `${logDir}/winner-and-iterate-${id}.log`;
    appendFileSync(logFile, `\n===== ${new Date().toISOString()} — draw-merge-best → ${best.letter} (${best.model}, ${best.wins} wins, $${best.cost}) =====\n`);
    const child = spawn("node", [runnerPath, "--winner-and-iterate", id, best.letter, feedback, "--no-previews"], {
        cwd: resolve(dirname(new URL(import.meta.url).pathname), ".."),
        detached: true,
        stdio: ["ignore", "pipe", "pipe"],
        env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
    });
    child.stdout.on("data", d => appendFileSync(logFile, d));
    child.stderr.on("data", d => appendFileSync(logFile, `[stderr] ${d}`));
    child.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));
    child.unref();

    return json({ run_id: id, team_letter: best.letter, model: best.model, wins: best.wins, cost: best.cost, status: "merged-best-and-iterate" });
});

// POST /api/runs/:id/draw-redo — draw outcome: rerun the same sprint (same
// models + same brief) as a fresh run. The old run is recorded as a draw (no
// merge); optional feedback is stored as a pending ticket.
route("POST", "/api/runs/([^/]+)/draw-redo", async (req, url, params) => {
    const id = params[1];
    const body = await readBody(req);
    const feedback = (body.feedback || "").trim();

    const run = db.prepare("SELECT * FROM runs WHERE id = ?").get(id);
    if (!run) return json({ error: `no run ${id}` }, 404);
    if (run.status === "completed") return json({ error: `run ${id} already completed` }, 409);

    const sessions = db.prepare(`
        SELECT model, provider FROM sessions WHERE run_id = ? ORDER BY started_at
    `).all(id);
    if (sessions.length === 0) return json({ error: `run ${id} has no sessions` }, 409);

    // Reconstruct the model lineup: provider/model (full ids the runner expects)
    const models = sessions.map(s => ({ id: `${s.provider || "deepseek"}/${s.model}` }));
    if (models.length > 26) return json({ error: "too many teams" }, 400);

    // Finalize the old run as a draw (no merge)
    const writerDb = new Database(DB_PATH);
    writerDb.pragma("busy_timeout = 5000");
    writerDb.prepare(`
        UPDATE runs SET winner_model = 'draw', winner_reason = ?, status = 'completed', ended_at = ?
        WHERE id = ?
    `).run(feedback ? `Draw — redo launched: ${feedback.substring(0, 120)}` : "Draw — redo launched", new Date().toISOString(), id);
    writerDb.close();

    // Compose the new brief: the original prompt + any redo feedback, so the
    // teams see what to improve on the rerun.
    const newBrief = feedback
        ? `${run.brief}\n\n════════════════════════════\n\nREDO FEEDBACK (from the draw):\n\n${feedback}`
        : run.brief;

    // Write sprint config (same shape as /api/sprints) and spawn the runner
    const { mkdirSync, writeFileSync } = await import("node:fs");
    const { spawn } = await import("node:child_process");
    const logDir = resolve(dirname(new URL(import.meta.url).pathname), "..", "logs");
    mkdirSync(logDir, { recursive: true });
    const configFile = `${logDir}/sprint-config-${Date.now()}.json`;
    writeFileSync(configFile, JSON.stringify({ models, brief: newBrief, attachments: [], ticket_ids: [], plane_story: run.sprint_id || undefined }, null, 2));
    const runnerPath = resolve(dirname(new URL(import.meta.url).pathname), "..", "best-of-3.js");
    const child = spawn("node", [runnerPath, "--sprint-config", configFile], {
        cwd: resolve(dirname(new URL(import.meta.url).pathname), ".."),
        detached: true,
        stdio: ["ignore", "pipe", "pipe"],
        env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
    });
    const logFile = `${logDir}/sprint-${Date.now()}.log`;
    const { appendFileSync } = await import("node:fs");
    appendFileSync(logFile, `===== ${new Date().toISOString()} — draw-redo of ${id} =====\n`);
    child.stdout.on("data", d => appendFileSync(logFile, d));
    child.stderr.on("data", d => appendFileSync(logFile, `[stderr] ${d}`));
    child.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));
    child.unref();

    return json({ run_id: id, status: "redo-launched", models: models.map(m => m.id), feedback_included: !!feedback });
});

// POST /api/runs/:id/cancel — kill the run's agent processes, clean up its
// worktrees, mark the run + sessions cancelled, and revert a linked Plane story
// to Backlog. Delegates to the runner's --cancel mode (detached), same as the
// other merge/iterate actions.
route("POST", "/api/runs/([^/]+)/cancel", async (req, url, params) => {
    const id = params[1];
    const run = db.prepare("SELECT id, status FROM runs WHERE id = ?").get(id);
    if (!run) return json({ error: `no run ${id}` }, 404);
    if (run.status === "completed" || run.status === "cancelled") {
        return json({ error: `run ${id} already ${run.status}` }, 409);
    }
    const { spawn } = await import("node:child_process");
    const runnerPath = resolve(dirname(new URL(import.meta.url).pathname), "..", "best-of-3.js");
    const child = spawn("node", [runnerPath, "--cancel", id], {
        cwd: resolve(dirname(new URL(import.meta.url).pathname), ".."),
        detached: true,
        stdio: ["ignore", "pipe", "pipe"],
    });
    const logFile = resolve(dirname(new URL(import.meta.url).pathname), "..", "logs", `cancel-${id}.log`);
    const { mkdirSync, appendFileSync } = await import("node:fs");
    mkdirSync(dirname(logFile), { recursive: true });
    appendFileSync(logFile, `===== ${new Date().toISOString()} — cancel ${id} =====\n`);
    child.stdout.on("data", d => appendFileSync(logFile, d));
    child.stderr.on("data", d => appendFileSync(logFile, `[stderr] ${d}`));
    child.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));
    child.unref();
    return json({ status: "cancelling", run_id: id });
});

// POST /api/runs/:id/merge-solo — merge a single-model sprint's only team into
// main. No winner picking (no competition). Spawns the runner detached
// (--merge-solo), which merges the branch, marks the run completed with solo=1
// (excluded from win analytics), and logs output for visibility.
route("POST", "/api/runs/([^/]+)/merge-solo", async (req, url, params) => {
    const id = params[1];

    const run = db.prepare("SELECT id, status FROM runs WHERE id = ?").get(id);
    if (!run) return json({ error: `no run ${id}` }, 404);
    if (run.status === "completed") return json({ error: `run ${id} already completed` }, 409);

    const { spawn } = await import("node:child_process");
    const { mkdirSync, appendFileSync } = await import("node:fs");
    const runnerPath = resolve(dirname(new URL(import.meta.url).pathname), "..", "best-of-3.js");
    const logDir = resolve(dirname(new URL(import.meta.url).pathname), "..", "logs");
    mkdirSync(logDir, { recursive: true });
    const logFile = `${logDir}/merge-solo-${id}.log`;
    appendFileSync(logFile, `\n===== ${new Date().toISOString()} — merge-solo ${id} =====\n`);
    const child = spawn("node", [runnerPath, "--merge-solo", id], {
        cwd: resolve(dirname(new URL(import.meta.url).pathname), ".."),
        detached: true,
        stdio: ["ignore", "pipe", "pipe"],
        env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
    });
    child.stdout.on("data", d => appendFileSync(logFile, d));
    child.stderr.on("data", d => appendFileSync(logFile, `[stderr] ${d}`));
    child.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));
    child.unref();

    return json({ run_id: id, status: "merged", solo: true, log: logFile });
});

// ── Synthesis (orchestrator review + fusion approval) ─────────────────────────

// Spawn the synthesis review runner detached. Callers must INSERT OR IGNORE a
// synthesis row first — that row is the dedupe guard for concurrent polls.
async function spawnSynthesis(id) {
    const { spawn } = await import("node:child_process");
    const { mkdirSync, appendFileSync } = await import("node:fs");
    const runnerPath = resolve(dirname(new URL(import.meta.url).pathname), "..", "best-of-3.js");
    const logDir = resolve(dirname(new URL(import.meta.url).pathname), "..", "logs");
    mkdirSync(logDir, { recursive: true });
    const logFile = `${logDir}/synthesize-${id}.log`;
    appendFileSync(logFile, `\n===== ${new Date().toISOString()} — synthesize ${id} =====\n`);
    const child = spawn("node", [runnerPath, "--synthesize", id], {
        cwd: resolve(dirname(new URL(import.meta.url).pathname), ".."),
        detached: true,
        stdio: ["ignore", "pipe", "pipe"],
        env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
    });
    child.stdout.on("data", d => appendFileSync(logFile, d));
    child.stderr.on("data", d => appendFileSync(logFile, `[stderr] ${d}`));
    child.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));
    child.unref();
}

// GET /api/runs/:id/synthesis — the synthesis report for a run (or the empty
// pending state). The dashboard polls this to render the review panel. Also
// carries next_sprint: the suggested next sprint from the Plane backlog
// (computed once per run, cached on the row).
route("GET", "/api/runs/([^/]+)/synthesis", async (req, url, params) => {
    const id = params[1];
    const row = db.prepare("SELECT * FROM synthesis WHERE run_id = ?").get(id);
    if (!row) return json({ run_id: id, status: "pending", report_json: null, selections_json: null });
    const out = { ...row };
    if (row.next_sprint_json) {
        try { out.next_sprint = JSON.parse(row.next_sprint_json); } catch {}
    } else if (row.status === "awaiting_approval" || row.status === "merged") {
        out.next_sprint = await ensureNextSprint(id);
    }
    return json(out);
});

// POST /api/runs/:id/synthesize — trigger the orchestrator synthesis review.
// Insert-or-ignore means only the first trigger (manual or auto) spawns.
route("POST", "/api/runs/([^/]+)/synthesize", async (req, url, params) => {
    const id = params[1];
    const run = db.prepare("SELECT id, status FROM runs WHERE id = ?").get(id);
    if (!run) return json({ error: `no run ${id}` }, 404);
    if (run.status === "cancelled") return json({ error: `run ${id} cancelled — nothing to review` }, 409);

    const writerDb = new Database(DB_PATH);
    writerDb.pragma("busy_timeout = 5000");
    const now = new Date().toISOString();
    const ins = writerDb.prepare(`
        INSERT OR IGNORE INTO synthesis (run_id, status, created_at, updated_at)
        VALUES (?, 'pending', ?, ?)
    `).run(id, now, now);
    const status = writerDb.prepare("SELECT status FROM synthesis WHERE run_id = ?").get(id);
    writerDb.close();

    if (ins.changes === 0) {
        return json({ run_id: id, status: status?.status || "exists", triggered: false });
    }
    spawnSynthesis(id);
    return json({ run_id: id, status: "triggered", triggered: true });
});

// ── Next-sprint suggestion + auto-launch ─────────────────────────────────────
// After a fusion approval the factory can automatically kick off the next
// sprint from the Plane backlog. The suggestion is computed from the LIVE
// backlog (highest-priority unstarted story whose ancestor chain is not in
// flight), cached on the synthesis row so the review panel shows it, and —
// when the approval carries auto_launch — launched the moment the merged
// state lands. Launch-once is guarded by synthesis.next_sprint_launched_at.

const BACKLOG_STATE_NAMES = ["Backlog", "Unstarted"];
const IN_FLIGHT_STATE_NAMES = ["In Progress", "Review", "Done"];
const PRIO_RANK = { urgent: 4, high: 3, medium: 2, low: 1, none: 0 };

function defaultTeamModels() {
    // Read the runner's TEAMS at call time so model changes apply without restart.
    try {
        const src = readFileSync(resolve(dirname(new URL(import.meta.url).pathname), "..", "best-of-3.js"), "utf8");
        const m = src.match(/const TEAMS = \[([\s\S]*?)\];/);
        if (m) {
            const ids = [...m[1].matchAll(/model:\s*"([^"]+)"/g)].map(x => x[1]);
            if (ids.length) return ids.map(id => ({ id }));
        }
    } catch {}
    return [{ id: "xiaomi/mimo-v2.5-pro" }, { id: "deepseek/deepseek-v4-flash" }, { id: "deepseek/deepseek-v4-pro" }];
}

function stripHtml(html) {
    return String(html || "")
        .replace(/<[^>]+>/g, " ")
        .replace(/&amp;/g, "&").replace(/&lt;/g, "<").replace(/&gt;/g, ">")
        .replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&#x27;/g, "'")
        .replace(/\s+/g, " ").trim();
}

// Pick the next sprint from the Plane backlog. Returns { story_id, story_seq,
// story_name, epic_id, epic_name, priority, brief } or null when the backlog
// holds no unstarted story that isn't already being worked.
async function computeNextSprint() {
    const r = await planeFetch("/issues/?per_page=200");
    if (!r.ok || !Array.isArray(r.data?.results)) return null;
    const items = r.data.results;
    const byId = new Map(items.map(i => [i.id, i]));
    const isEpic = i => /^\[Epic\]/.test(i.name || "");
    const isContainer = i => /^\[Sprint\]/.test(i.name || "");
    const statesRes = await planeFetch("/states/");
    const stateNameById = new Map();
    for (const s of statesRes.ok ? (statesRes.data?.results || []) : []) stateNameById.set(s.id, s.name);
    const stateOf = i => (i.state && typeof i.state === "object" && i.state.name)
        ? i.state.name
        : stateNameById.get(i.state) || null;

    // Walk ancestors: the story's epic, and whether any [Sprint] container in
    // the chain is in flight (its work is being done → not a candidate).
    const epicOf = (item) => {
        let cur = item;
        for (let hops = 0; cur && hops < 8; hops++) {
            const parent = cur.parent ? byId.get(cur.parent) : null;
            if (!parent) return null;
            if (isEpic(parent)) return { epicId: parent.id, epicName: parent.name.replace(/^\[Epic\]\s*/, "") };
            cur = parent;
        }
        return null;
    };
    const blockedInFlight = (item) => {
        let cur = item;
        for (let hops = 0; cur && hops < 8; hops++) {
            const parent = cur.parent ? byId.get(cur.parent) : null;
            if (!parent) return false;
            if (isContainer(parent)) {
                const st = stateOf(parent);
                if (st && IN_FLIGHT_STATE_NAMES.includes(st)) return true;
            }
            cur = parent;
        }
        return false;
    };

    // Stories already run by this factory are never candidates — finished
    // work (or an auto-launch duplicate of it, e.g. BYTES-77 re-stating
    // BYTES-43) must not be re-picked. Matched by Plane story id AND by
    // normalized story name, since auto-launch creates fresh story rows whose
    // briefs restate the original.
    const ran = db.prepare("SELECT sprint_id, brief FROM runs").all();
    const ranStoryIds = new Set(ran.filter(r => r.sprint_id).map(r => String(r.sprint_id)));
    const normName = s => String(s || "")
        .toLowerCase()
        .replace(/^sprint brief\s*[-—–]\s*/, "")
        .replace(/\s*\(bytes-\d+\)[\s\S]*$/, "")
        .replace(/\s+/g, " ")
        .trim();
    const ranNames = new Set(ran.map(r => normName(r.brief)).filter(Boolean));

    const candidates = [];
    for (const i of items) {
        if (isEpic(i) || isContainer(i)) continue;
        const name = i.name || "";
        if (/^\[UI\]/.test(name)) continue;        // screen specs are not sprints
        if (/^Sprint \d/.test(name)) continue;      // v1-era sprint labels (stale)
        if (ranStoryIds.has(String(i.id))) continue;               // already run
        if (ranNames.has(normName(name))) continue;                // already run (dup story row)
        const st = stateOf(i);
        if (!st || IN_FLIGHT_STATE_NAMES.includes(st)) continue;
        if (blockedInFlight(i)) continue;           // story belongs to a sprint being worked
        const epic = epicOf(i);
        candidates.push({
            story_id: i.id,
            story_seq: i.sequence_id,
            story_name: name,
            priority: i.priority || "none",
            prio: PRIO_RANK[i.priority] ?? 0,
            epic_id: epic?.epicId || null,
            epic_name: epic?.epicName || "(no epic)",
            description: stripHtml(i.description_html),
        });
    }
    if (!candidates.length) return null;
    candidates.sort((a, b) => (b.prio - a.prio) || (a.story_seq - b.story_seq));
    const top = candidates[0];
    const brief = [
        `Sprint brief — ${top.story_name} (BYTES-${top.story_seq}).`,
        ``,
        `Source: Plane backlog — epic: ${top.epic_name}${top.priority !== "none" ? `, priority ${top.priority}` : ""}.`,
        `Work from the story's acceptance criteria below; read the repo (wiki/architecture/decisions.md, code comments) for current state and conventions.`,
        ``,
        top.description,
    ].join("\n");
    return { ...top, brief };
}

// Cache the suggestion on the synthesis row (Plane call is once per run).
async function ensureNextSprint(runId) {
    const row = db.prepare("SELECT next_sprint_json FROM synthesis WHERE run_id = ?").get(runId);
    if (row?.next_sprint_json) {
        try { return JSON.parse(row.next_sprint_json); } catch { return null; }
    }
    const sug = await computeNextSprint();
    if (sug) {
        const w = new Database(DB_PATH);
        w.pragma("busy_timeout = 5000");
        w.prepare(`UPDATE synthesis SET next_sprint_json = ?, updated_at = ? WHERE run_id = ?`)
            .run(JSON.stringify(sug), new Date().toISOString(), runId);
        w.close();
    }
    return sug;
}

// Launch a sprint run detached (shared by /api/sprints and the auto-launch).
async function launchSprintRun({ models, brief, plane_story, attachments = [], ticket_ids = [], logTag }) {
    const { mkdirSync, writeFileSync, appendFileSync } = await import("node:fs");
    const { spawn } = await import("node:child_process");
    const configDir = resolve(dirname(new URL(import.meta.url).pathname), "..", "logs");
    mkdirSync(configDir, { recursive: true });
    const configFile = `${configDir}/sprint-config-${Date.now()}.json`;
    writeFileSync(configFile, JSON.stringify({ models, brief, attachments, ticket_ids, plane_story: plane_story || undefined }, null, 2));
    const runnerPath = resolve(dirname(new URL(import.meta.url).pathname), "..", "best-of-3.js");
    const child = spawn("node", [runnerPath, "--sprint-config", configFile], {
        cwd: resolve(dirname(new URL(import.meta.url).pathname), ".."),
        detached: true,
        stdio: ["ignore", "pipe", "pipe"],
        env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
    });
    const logFile = `${configDir}/sprint-${basename(configFile).replace(/[^0-9]/g, "")}.log`;
    appendFileSync(logFile, `===== ${new Date().toISOString()} — sprint launch${logTag ? ` (${logTag})` : ""} =====\n`);
    child.stdout.on("data", d => appendFileSync(logFile, d));
    child.stderr.on("data", d => appendFileSync(logFile, `[stderr] ${d}`));
    child.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));
    child.unref();
    return { configFile, logFile };
}

// Kick off the queued next sprint for any fusion approved with auto_launch that
// has since merged. Guarded by next_sprint_launched_at; runs on dashboard polls
// AND a server-side timer so the factory stays autonomous without a dashboard.

// ── Parity checklist ─────────────────────────────────────────────────────────
// The v1 reference ("what we already have" in _ref/) mapped to v2 probe paths.
// The sprint loop converges on this: YOLO mode keeps auto-launching sprints
// until every feature is ported, then the loop stops. Presence = fs probe.
const PARITY_FEATURES = [
    // frontend screens
    { name: "Feed screen", v1: "_ref/bytescape-frontend/src/screens/FeedScreen.tsx", v2: ["bytescape-frontend/src/screens/FeedScreen.tsx"] },
    { name: "Profile screen", v1: "_ref/bytescape-frontend/src/screens/ProfileScreen.tsx", v2: ["bytescape-frontend/src/screens/ProfileScreen.tsx"] },
    { name: "Login / OAuth flow", v1: "_ref/bytescape-frontend/src/screens/LoginFlow.tsx", v2: ["bytescape-frontend/src/pages/Login.tsx", "bytescape-frontend/src/pages/OAuthCallback.tsx"] },
    { name: "Accounts screen", v1: "_ref/bytescape-frontend/src/screens/AccountsScreen.tsx", v2: ["bytescape-frontend/src/screens/AccountsScreen.tsx"] },
    { name: "Following screen", v1: "_ref/bytescape-frontend/src/screens/FollowingScreen.tsx", v2: ["bytescape-frontend/src/screens/FollowingScreen.tsx"] },
    { name: "Vault screen", v1: "_ref/bytescape-frontend/src/screens/VaultScreen.tsx", v2: ["bytescape-frontend/src/screens/VaultScreen.tsx"] },
    { name: "Events screen", v1: "_ref/bytescape-frontend/src/screens/EventsScreen.tsx", v2: ["bytescape-frontend/src/screens/EventsScreen.tsx"] },
    { name: "Exchange screen", v1: "_ref/bytescape-frontend/src/screens/ExchangeScreen.tsx", v2: ["bytescape-frontend/src/screens/ExchangeScreen.tsx"] },
    { name: "Forums screen", v1: "_ref/bytescape-frontend/src/screens/ForumsScreen.tsx", v2: ["bytescape-frontend/src/screens/ForumsScreen.tsx"] },
    { name: "Chat screen", v1: "_ref/bytescape-frontend/src/screens/ChatScreen.tsx", v2: ["bytescape-frontend/src/screens/ChatScreen.tsx"] },
    // frontend components
    { name: "Feed layout (FeedLayout/FeedColumn/PostCard)", v1: "_ref/bytescape-frontend/src/components/FeedLayout.tsx", v2: ["bytescape-frontend/src/components/feed/FeedLayout.tsx", "bytescape-frontend/src/components/feed/PostCard.tsx"] },
    { name: "Mobile nav", v1: "_ref/bytescape-frontend/src/components/MobileNav.tsx", v2: ["bytescape-frontend/src/components/feed/MobileNav.tsx"] },
    { name: "Onboarding tour", v1: "_ref/bytescape-frontend/src/components/OnboardingTour.tsx", v2: ["bytescape-frontend/src/components/onboarding/OnboardingTour.tsx"] },
    { name: "Coach marks", v1: "_ref/bytescape-frontend/src/components/CoachMark.tsx", v2: ["bytescape-frontend/src/components/onboarding/CoachMark.tsx"] },
    { name: "Profile widgets (VisitorCounter etc.)", v1: "_ref/bytescape-frontend/src/components/profile", v2: ["bytescape-frontend/src/components/profile/VisitorCounter.tsx", "bytescape-frontend/src/components/profile/widgetRegistry.ts"] },
    // backend
    { name: "did:web identity + DID hosting", v1: "_ref/bytescape-server/src", v2: ["bytescape-server/src/api/did_doc.rs"] },
    { name: "Native account creation", v1: "_ref/bytescape-server/src", v2: ["bytescape-server/src/api/pds.rs"] },
    { name: "PDS repo storage (MST)", v1: "_ref/bytescape-server/src", v2: ["bytescape-server/src/pds/mst.rs", "bytescape-server/src/pds/storage.rs"] },
    { name: "AppView + firehose", v1: "_ref/bytescape-server/src", v2: ["bytescape-server/src/appview/firehose_consumer.rs"] },
    { name: "Bluesky OAuth (DPoP + PKCE)", v1: "_ref/bytescape-server/src", v2: ["bytescape-server/src/bluesky/dpop.rs", "bytescape-server/src/oauth"] },
    { name: "Feed API", v1: "_ref/bytescape-server/src", v2: ["bytescape-server/src/api/feed.rs"] },
    { name: "Profile API", v1: "_ref/bytescape-server/src", v2: ["bytescape-server/src/api/profile.rs"] },
];

function parityStatus() {
    const items = PARITY_FEATURES.map(f => ({
        name: f.name,
        ref: existsSync(join(REPO_ROOT, f.v1)),
        done: f.v2.every(p => existsSync(join(REPO_ROOT, p))),
    }));
    const done = items.filter(i => i.done).length;
    return { total: items.length, done, complete: done === items.length, items };
}

// GET /api/parity — the v1→v2 parity checklist (drives loop termination).
route("GET", "/api/parity", (req, url, params) => {
    return json(parityStatus());
});

// GET /api/settings — factory settings (yolo mode, …). PUT /api/settings toggles.
route("GET", "/api/settings", () => {
    const rows = db.prepare("SELECT key, value FROM settings ORDER BY key").all();
    return json(Object.fromEntries(rows.map(r => [r.key, r.value])));
});

route("PUT", "/api/settings", async (req, url, params) => {
    const body = await readBody(req);
    const w = new Database(DB_PATH);
    w.pragma("busy_timeout = 5000");
    for (const [k, v] of Object.entries(body || {})) {
        if (typeof k === "string" && k && (typeof v === "string" || typeof v === "number" || typeof v === "boolean")) {
            w.prepare("INSERT INTO settings (key, value) VALUES (?, ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
                .run(k, String(v));
        }
    }
    w.close();
    return json({ ok: true });
});

// ── Providers + Team model configuration ─────────────────────────────────────
// GET /api/providers — masked key store read from ~/.omp/agent/models.yml.
route("GET", "/api/providers", () => {
    const { providers } = readModelsYml();
    const out = {};
    for (const [name, p] of Object.entries(providers)) {
        out[name] = {
            name,
            baseUrl: p.baseUrl,
            api: p.api || "openai-completions",
            apiKeyMasked: maskKey(p.apiKey),
            hasKey: !!p.apiKey,
            models: p.models || [],
        };
    }
    return json(out);
});

// PUT /api/providers — upsert a provider (write-through to models.yml).
// Body: { name, baseUrl?, api?, apiKey?, models?: string[], clearKey?: bool }.
// apiKey omitted → keep existing; apiKey:"" or clearKey → remove (masked).
route("PUT", "/api/providers", async (req, url, params) => {
    const body = await readBody(req);
    const name = String(body?.name || "").trim();
    if (!name || !/^[A-Za-z0-9_-]{1,64}$/.test(name)) {
        return json({ error: "provider name must be 1-64 chars of [A-Za-z0-9_-]" }, 400);
    }
    const { header, providers, trailing } = readModelsYml();
    const existing = providers[name] || { baseUrl: "", api: "openai-completions", apiKey: "", models: [] };
    const next = { ...existing };
    if (typeof body.baseUrl === "string") next.baseUrl = body.baseUrl.trim();
    if (typeof body.api === "string") next.api = body.api.trim() || "openai-completions";
    next.models = Array.isArray(body.models)
        ? body.models.map(String).map(s => s.trim()).filter(Boolean)
        : (existing.models || []);
    if (body.clearKey === true) next.apiKey = "";
    else if (typeof body.apiKey === "string" && body.apiKey.trim() !== "") next.apiKey = body.apiKey.trim();
    providers[name] = next;
    try {
        writeModelsYml({ header, providers, trailing });
    } catch (e) {
        return json({ error: `could not write ${MODELS_YML}: ${e.message}` }, 500);
    }
    return json({ ok: true, provider: { name, baseUrl: next.baseUrl, api: next.api, apiKeyMasked: maskKey(next.apiKey), hasKey: !!next.apiKey, models: next.models } });
});

// DELETE /api/providers/:name — remove a provider from models.yml.
route("DELETE", "/api/providers/([^/]+)", (req, url, params) => {
    const name = decodeURIComponent(params[1]);
    const { header, providers, trailing } = readModelsYml();
    if (!(name in providers)) return json({ error: `no provider "${name}"` }, 404);
    delete providers[name];
    try { writeModelsYml({ header, providers, trailing }); }
    catch (e) { return json({ error: `could not write ${MODELS_YML}: ${e.message}` }, 500); }
    return json({ ok: true, removed: name });
});

// GET /api/teams — the factory's Team A/B/C model assignment. Stored in the
// settings table (teams_json); falls back to the standard 3-team default.
route("GET", "/api/teams", () => {
    const row = db.prepare("SELECT value FROM settings WHERE key = 'teams_json'").get();
    if (row && row.value) {
        try { return json(JSON.parse(row.value)); } catch {}
    }
    return json([
        { letter: "A", model: "xiaomi/mimo-v2.5-pro", provider: "xiaomi", label: "MiMo V2.5 Pro" },
        { letter: "B", model: "nvidia/z-ai/glm-5.2", provider: "nvidia", label: "GLM 5.2 (Nvidia)" },
        { letter: "C", model: "zai/glm-5.2", provider: "zai", label: "GLM 5.2 (Z.ai)" },
    ]);
});

// PUT /api/teams — persist Team A/B/C model assignment (settings.teams_json).
route("PUT", "/api/teams", async (req, url, params) => {
    const body = await readBody(req);
    if (!Array.isArray(body)) return json({ error: "body must be an array of team objects" }, 400);
    const cleaned = body.map(t => ({
        letter: String(t.letter || "").slice(0, 1).toUpperCase(),
        model: String(t.model || "").trim(),
        provider: String(t.provider || "").trim(),
        label: String(t.label || (t.model || "").split("/").pop() || "").trim(),
    })).filter(t => t.letter && t.model);
    if (!cleaned.length) return json({ error: "at least one team with letter+model required" }, 400);
    const w = new Database(DB_PATH);
    w.pragma("busy_timeout = 5000");
    w.prepare("INSERT INTO settings (key, value) VALUES ('teams_json', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
        .run(JSON.stringify(cleaned));
    w.close();
    return json({ ok: true, teams: cleaned });
});

async function autoLaunchPendingSprints() {
    // Loop termination: once every v2 parity feature is present, stop
    // auto-launching. The final sprint's merge still lands; no new sprint
    // starts. Log once per server run.
    const parity = parityStatus();
    if (parity.complete) {
        if (!globalThis.__sfParityLogged) {
            console.log(`[api] PARITY REACHED — ${parity.done}/${parity.total} features ported; auto-launch loop stopping`);
            globalThis.__sfParityLogged = true;
        }
        return;
    }
    const pending = db.prepare(`
        SELECT run_id, next_sprint_json FROM synthesis
        WHERE status = 'merged' AND auto_launch = 1
          AND next_sprint_launched_at IS NULL
    `).all();
    for (const row of pending) {
        let sug = null;
        try { sug = JSON.parse(row.next_sprint_json); } catch {}
        if (!sug || !sug.story_id) {
            // YOLO merges (runner --merge-fusion --auto-launch) never cached a
            // suggestion — compute one lazily from the Plane backlog.
            try {
                await ensureNextSprint(row.run_id);
                const fresh = db.prepare("SELECT next_sprint_json FROM synthesis WHERE run_id = ?").get(row.run_id);
                sug = fresh ? (() => { try { return JSON.parse(fresh.next_sprint_json); } catch { return null; } })() : null;
            } catch (e) {
                console.error(`[api] auto-launch: ensureNextSprint failed for ${row.run_id}: ${e.message}`);
            }
        }
        if (!sug || !sug.story_id) {
            console.log(`[api] auto-launch: ${row.run_id} has no usable suggestion — closing`);
            const w = new Database(DB_PATH);
            w.pragma("busy_timeout = 5000");
            w.prepare(`UPDATE synthesis SET next_sprint_launched_at = ? WHERE run_id = ?`).run(new Date().toISOString(), row.run_id);
            w.close();
            continue;
        }
        try {
            console.log(`[api] auto-launch next sprint after ${row.run_id}: BYTES-${sug.story_seq} ${sug.story_name}`);
            // Create a [Sprint] container under the story's epic, nest the story.
            let planeStory = sug.story_id;
            if (sug.epic_id) {
                const c = await planeFetch("/issues/", {
                    method: "POST",
                    body: JSON.stringify({
                        name: `[Sprint] ${sug.story_name}`.slice(0, 200),
                        description_html: `<p>Sprint brief — ${escHtml(sug.story_name)} (BYTES-${sug.story_seq}). Auto-launched from fusion approval.</p>`,
                        priority: sug.priority === "none" ? "medium" : sug.priority,
                        parent: sug.epic_id,
                    }),
                });
                if (c.ok && c.data?.id) {
                    planeStory = c.data.id;
                    await planeFetch(`/issues/${sug.story_id}/`, { method: "PATCH", body: JSON.stringify({ parent: planeStory }) });
                }
            }
            await launchSprintRun({ models: defaultTeamModels(), brief: sug.brief, plane_story: planeStory, logTag: `auto after ${row.run_id}` });
            const w = new Database(DB_PATH);
            w.pragma("busy_timeout = 5000");
            w.prepare(`UPDATE synthesis SET next_sprint_launched_at = ? WHERE run_id = ?`).run(new Date().toISOString(), row.run_id);
            w.close();
        } catch (e) {
            console.error(`[api] auto-launch failed for ${row.run_id}: ${e.message}`);
        }
    }
}
// Auto-trigger synthesis for runs whose sessions are all finished. Runs on
// dashboard polls AND a server timer so the factory is fully autonomous.
function autoTriggerSynthesis() {
    try {
        const busy = new Set(
            db.prepare("SELECT DISTINCT run_id FROM sessions WHERE status = 'running' AND run_id IS NOT NULL")
                .all().map(r => r.run_id)
        );
        const running = db.prepare("SELECT id FROM runs WHERE status = 'running'").all();
        const writerDb = new Database(DB_PATH);
        writerDb.pragma("busy_timeout = 5000");
        const now = new Date().toISOString();
        for (const r of running) {
            const sessionCount = db.prepare("SELECT COUNT(*) AS c FROM sessions WHERE run_id = ?").get(r.id).c;
            if (!sessionCount || busy.has(r.id)) continue;
            const ins = writerDb.prepare(`
                INSERT OR IGNORE INTO synthesis (run_id, status, created_at, updated_at)
                VALUES (?, 'pending', ?, ?)
            `).run(r.id, now, now);
            if (ins.changes > 0) {
                console.log(`[api] all sessions complete for ${r.id} — auto-triggering synthesis review`);
                spawnSynthesis(r.id);
            }
        }
        writerDb.close();
    } catch (e) {
        console.error(`[api] synthesis auto-trigger failed: ${e.message}`);
    }
}
// Stale-synthesis watchdog: a synthesis stuck in pending/running/failed whose
// runner process is DEAD (e.g. the server was restarted mid-review, which
// SIGTERMs the direct-child runner, or the orchestrator model hit a hard
// provider error) gets reset and re-triggered. A 'failed' status with a dead
// runner is a crashed review, not a verdict — re-running it is the recovery.
// Rows younger than 60s and live runners are left alone; the in-memory
// respawned-map prevents double-spawns within a grace window.
function staleSynthesisWatchdog() {
    try {
        const stale = db.prepare("SELECT run_id, created_at FROM synthesis WHERE status IN ('pending','running','failed')").all();
        const cutoff = Date.now() - 60000;
        for (const s of stale) {
            if (new Date(s.created_at || 0).getTime() > cutoff) continue;
            if ((respawnedAt.get(s.run_id) || 0) > Date.now() - 60000) continue;
            let alive = false;
            try {
                const pidFile = resolve(dirname(new URL(import.meta.url).pathname), "..", "logs", `synthesize-${s.run_id}.pid`);
                const pid = Number(String(readFileSync(pidFile, "utf8")).trim());
                // pid 0/empty/NaN would make process.kill(0, 0) succeed (process
                // group 0 always exists) — treat those as not-alive.
                if (Number.isInteger(pid) && pid > 0) {
                    process.kill(pid, 0);
                    alive = true;
                }
            } catch {}
            if (alive) continue;
            const wr = new Database(DB_PATH);
            wr.pragma("busy_timeout = 5000");
            const now = new Date().toISOString();
            wr.prepare(`UPDATE synthesis SET status = 'pending', created_at = ?, updated_at = ?, report_json = NULL WHERE run_id = ?`)
                .run(now, now, s.run_id);
            wr.close();
            respawnedAt.set(s.run_id, Date.now());
            console.log(`[api] stale synthesis for ${s.run_id} (runner dead) — re-triggering review`);
            spawnSynthesis(s.run_id);
        }
    } catch (e) {
        console.error(`[api] synthesis watchdog failed: ${e.message}`);
    }
}

// Live-site auto-redeploy: when git HEAD advanced past the last deployed
// commit and the factory is idle (no sessions/synthesis in flight), rebuild
// and restart the :8090 test backend so test.bytescape.social tracks merged
// sprints. Idle-gated to avoid competing with team runs for CPU/RAM.
let lastLiveDeployAt = 0;
function maybeRedeployLive() {
    try {
        const sfDir = resolve(dirname(new URL(import.meta.url).pathname), "..");
        const repoRoot = resolve(sfDir, "..");
        const marker = resolve(sfDir, "logs", ".live-deployed-commit");
        const head = execFileSync("git", ["rev-parse", "HEAD"], { cwd: repoRoot, encoding: "utf8" }).trim();
        let deployed = "";
        try { deployed = readFileSync(marker, "utf8").trim(); } catch {}
        if (deployed === head) return;
        if (Date.now() - lastLiveDeployAt < 120000) return; // throttle
        const busy = db.prepare("SELECT COUNT(*) c FROM sessions WHERE status IN ('running','pending','interrupted')").get().c
            + db.prepare("SELECT COUNT(*) c FROM synthesis WHERE status IN ('running','pending')").get().c;
        if (busy > 0) return;
        lastLiveDeployAt = Date.now();
        console.log(`[api] live redeploy: HEAD ${head.slice(0, 8)} != deployed ${(deployed || "none").slice(0, 8)} — deploying`);
        const child = spawn("bash", [resolve(sfDir, "deploy-live.sh")], { cwd: repoRoot, detached: true, stdio: "ignore" });
        child.unref();
    } catch (e) {
        console.error(`[api] live redeploy check failed: ${e.message}`);
    }
}

setInterval(() => {
    autoTriggerSynthesis();
    staleSynthesisWatchdog();
    autoLaunchPendingSprints().catch(e => console.error(`[api] auto-launch timer: ${e.message}`));
    maybeRedeployLive();
}, 15000);

// POST /api/runs/:id/merge-fusion — approve the synthesis report and spawn the
// selective merge. Body may carry `selections` (the human's edited fusion plan:
// [{file, team}]); without it the report's own selections are used. Returns
// immediately; the runner does the checkout-based merge on the current branch.
route("POST", "/api/runs/([^/]+)/merge-fusion", async (req, url, params) => {
    const id = params[1];
    const run = db.prepare("SELECT id, status FROM runs WHERE id = ?").get(id);
    if (!run) return json({ error: `no run ${id}` }, 404);
    const synth = db.prepare("SELECT status FROM synthesis WHERE run_id = ?").get(id);
    if (!synth || synth.status !== "awaiting_approval") {
        return json({ error: `synthesis for ${id} not awaiting approval (${synth?.status || "none"})` }, 409);
    }
    const body = await readBody(req);
    const selections = Array.isArray(body?.selections) ? body.selections : null;
    if (selections) {
        for (const s of selections) {
            if (!s || typeof s.file !== "string" || typeof s.team !== "string") {
                return json({ error: "selections must be [{file, team}, ...]" }, 400);
            }
        }
    }
    // auto_launch: after this merge lands, automatically kick off the next
    // sprint from the Plane backlog (the suggestion shown on the review panel).
    const autoLaunch = body?.auto_launch === true || body?.auto_launch === "true" || body?.auto_launch === 1;
    if (autoLaunch) {
        await ensureNextSprint(id); // compute + cache the suggestion now if missing
    }

    const writerDb = new Database(DB_PATH);
    writerDb.pragma("busy_timeout = 5000");
    writerDb.prepare(`UPDATE synthesis SET status = 'merging', selections_json = ?, auto_launch = ?, updated_at = ? WHERE run_id = ?`)
        .run(selections ? JSON.stringify(selections) : null, autoLaunch ? 1 : 0, new Date().toISOString(), id);
    writerDb.close();

    const runnerPath = resolve(dirname(new URL(import.meta.url).pathname), "..", "best-of-3.js");
    const runnerArgs = [runnerPath, "--merge-fusion", id];
    let tmpFile = null;
    if (selections) {
        const { writeFileSync } = await import("node:fs");
        tmpFile = `/tmp/sf-selections-${id}.json`;
        writeFileSync(tmpFile, JSON.stringify(selections));
        runnerArgs.push("--selections", tmpFile);
    }
    const { spawn } = await import("node:child_process");
    const { mkdirSync, appendFileSync } = await import("node:fs");
    const logDir = resolve(dirname(new URL(import.meta.url).pathname), "..", "logs");
    mkdirSync(logDir, { recursive: true });
    const logFile = `${logDir}/merge-fusion-${id}.log`;
    appendFileSync(logFile, `\n===== ${new Date().toISOString()} — merge-fusion ${id} =====\n`);
    const child = spawn("node", runnerArgs, {
        cwd: resolve(dirname(new URL(import.meta.url).pathname), ".."),
        detached: true,
        stdio: ["ignore", "pipe", "pipe"],
        env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
    });
    child.stdout.on("data", d => appendFileSync(logFile, d));
    child.stderr.on("data", d => appendFileSync(logFile, `[stderr] ${d}`));
    child.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));
    child.unref();

    return json({ run_id: id, status: "merging", selections: selections ? "custom" : "report", log: logFile });
});

// ── Sandbox Previews (per-team + fused-merge live views) ─────────────────────
// Content-aware: a preview reflects what the sprint's agents actually changed —
// a backend (Rust), a frontend (Vite), or design specs (markdown rendered by
// the factory). One row per (run, team, app). Backend/frontend rows build+run
// on unique localhost ports, started on demand (builds are the memory spike);
// docs rows are file views and never need a process.

const SANDBOX_ROOT = "/tmp/sf-sandbox";
const REPO_ROOT = resolve(dirname(new URL(import.meta.url).pathname), "..", "..");

// Diff base for a worktree. Team worktrees fork off the dev branch (merge-base
// gives the fork point). The MERGED worktree's HEAD is the merge commit itself
// — it sits ON the dev branch, so merge-base HEAD rewrite/v2 = HEAD (empty
// diff). Diff against the merge commit's first parent instead, which IS the
// sprint's launch base.
function changedBase(wt, isMerged, runId) {
    try {
        if (isMerged) {
            // The merged worktree diff must be against the SPRINT's launch base
            // (pre-merge HEAD), not HEAD^ — once a correction commit lands on
            // top of the merge, HEAD^ is the previous merge commit and the diff
            // collapses to the correction delta. The runner stores base_commit.
            if (runId) {
                const row = db.prepare("SELECT base_commit FROM synthesis WHERE run_id = ?").get(runId);
                if (row?.base_commit) return row.base_commit;
            }
            return execFileSync("git", ["-C", wt, "rev-parse", "--verify", "HEAD^"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim() || null;
        }
        return execFileSync("git", ["-C", wt, "merge-base", "HEAD", "rewrite/v2"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim() || null;
    } catch { return null; }
}

// Files the team changed vs its launch base. The worktree holds the WHOLE
// repo, so "what changed" is the only honest signal of what the team delivered.
function gitChangedPaths(wt, isMerged = false, runId = null) {
    try {
        const paths = new Set();
        const base = changedBase(wt, isMerged, runId);
        if (base) {
            const out = execFileSync("git", ["-C", wt, "diff", "--name-only", base, "HEAD"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
            for (const p of out.split("\n").filter(Boolean)) paths.add(p);
        }
        if (!isMerged) {
            // LIVE work-in-progress: teams work without committing until the
            // sprint ends, so the committed diff alone shows nothing mid-run.
            // Union in the working tree (modified + untracked) so previews
            // reflect what the team is building right now.
            const st = execFileSync("git", ["-C", wt, "status", "--porcelain"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] });
            for (const line of st.split("\n")) {
                if (!line || line.length < 4) continue;
                let p = line.slice(3).trim();
                if (p.includes(" -> ")) p = p.split(" -> ")[1].trim(); // rename target
                if (p.startsWith('"')) { try { p = JSON.parse(p); } catch {} } // quoted paths
                if (p) paths.add(p);
            }
        }
        return [...paths];
    } catch { return []; }
}

// Which apps can be previewed in a worktree, based on what changed.
function detectApps(wt, isMerged = false, runId = null) {
    const apps = [];
    if (!existsSync(wt)) return apps;
    const changed = gitChangedPaths(wt, isMerged, runId);
    const mdFiles = changed.filter(p => p.endsWith(".md") && !p.startsWith("software-factory/"));
    if (mdFiles.length) {
        apps.push({ app: "docs", kind: "docs", label: `Design Specs (${mdFiles.length} md)`, files: mdFiles });
    }
    const serverDir = join(wt, "bytescape-server");
    if (existsSync(join(serverDir, "Cargo.toml")) && changed.some(p => p.startsWith("bytescape-server/") && !p.includes("target/"))) {
        apps.push({ kind: "cargo", app: "backend", dir: serverDir, cmd: "cargo", args: ["run"], label: "Backend (Rust API)" });
    }
    const feDir = join(wt, "bytescape-frontend");
    try {
        if (existsSync(join(feDir, "package.json")) && changed.some(p => p.startsWith("bytescape-frontend/") && !p.includes("node_modules/"))) {
            const pkg = JSON.parse(readFileSync(join(feDir, "package.json"), "utf8"));
            if (pkg.scripts && pkg.scripts.dev) {
                apps.push({ kind: "vite", app: "frontend", dir: feDir, cmd: "npm", args: ["run", "dev", "--", "--host", "127.0.0.1"], label: "Frontend (Vite)" });
            }
        }
    } catch {}
    return apps;
}

// Allocate the first free localhost port at/above `from`.
function findFreePort(from = 8110, tries = 40) {
    return new Promise((resolve) => {
        const attempt = (p) => {
            if (p >= from + tries) return resolve(null);
            const srv = netListen();
            srv.once("error", () => { srv.close(); attempt(p + 1); });
            srv.listen(p, "127.0.0.1", () => {
                const port = srv.address().port;
                srv.close(() => resolve(port));
            });
        };
        attempt(from);
    });
}

// The frontend preview must proxy API calls to the sprint's backend port — the
// committed vite.config.ts targets the local dev stack (8080 = the Plane proxy
// on this box), not the sandbox backend. Generate a config beside the
// worktree's node_modules (auto-gitignored) so plugin imports still resolve.
function writeVitePreviewConfig(feDir, backendPort) {
    const cacheDir = join(feDir, "node_modules", ".cache");
    mkdirSync(cacheDir, { recursive: true });
    const cfgPath = join(cacheDir, "vite-preview.config.mjs");
    let proxyPaths = ["/api", "/xrpc", "/oauth", "/.well-known", "/uploads"];
    try {
        const base = readFileSync(join(feDir, "vite.config.ts"), "utf8");
        const found = [...base.matchAll(/"(\/[^"]+)":/g)].map(m => m[1]);
        if (found.length) proxyPaths = [...new Set(found)];
    } catch {}
    const proxy = Object.fromEntries(proxyPaths.map(p => [p, `http://127.0.0.1:${backendPort}`]));
    writeFileSync(cfgPath,
`// Generated by the Software Factory sandbox (play) — do not edit.
// Proxies API routes to the sprint's backend preview instead of the local dev stack.
import react from "@vitejs/plugin-react";
export default {
  root: ${JSON.stringify(feDir)},
  appType: "spa",
  plugins: [react()],
  server: {
    host: "127.0.0.1",
    strictPort: true,
    proxy: ${JSON.stringify(proxy, null, 2)}
  }
};
`);
    return cfgPath;
}

// Backend preview port for a team/merged worktree, for wiring the frontend
// proxy. Prefers a live backend; falls back to one still binding (its port is
// already allocated) so a restarting pair stays wired.
function resolveBackendPort(runId, team) {
    const row = db.prepare(
        "SELECT port FROM previews WHERE run_id = ? AND team = ? AND app = 'backend' AND port IS NOT NULL ORDER BY (status = 'running') DESC, updated_at DESC LIMIT 1"
    ).get(runId, team);
    return row?.port || null;
}

// Last ~1.4 KB of a preview log, so a failed build shows the real error in the
// dashboard instead of a dead "see log" pointer.
function readLogTail(logFile, maxChars = 1400) {
    try {
        const full = readFileSync(logFile, "utf8");
        if (full.length <= maxChars) return full;
        const tail = full.slice(-maxChars);
        const nl = tail.indexOf("\n");
        return `\n— log tail —\n${nl === -1 ? tail : tail.slice(nl + 1)}`;
    } catch { return ""; }
}

// npm ci (or npm install when no lockfile) for a fresh worktree — worktrees
// check out the repo without node_modules, so the first frontend play installs.
function installFrontendDeps(feDir, logFile) {
    return new Promise((resolve) => {
        const hasLock = existsSync(join(feDir, "package-lock.json"));
        const args = hasLock
            ? ["ci", "--no-audit", "--no-fund", "--loglevel", "error"]
            : ["install", "--no-audit", "--no-fund", "--loglevel", "error"];
        const child = spawn("npm", args, { cwd: feDir, stdio: ["ignore", "pipe", "pipe"] });
        child.stdout.on("data", d => appendFileSync(logFile, d));
        child.stderr.on("data", d => appendFileSync(logFile, `[stderr] ${d}`));
        child.once("exit", code => resolve(code === 0));
    });
}

// Ensure the merged-preview worktree for a run exists at the merge commit.
function ensureMergedWorktree(runId, commit) {
    const wt = `${SANDBOX_ROOT}/${runId}/merged`;
    if (existsSync(wt)) {
        // Sync an existing worktree to the recorded merge commit: the merged
        // head can move after creation (e.g. a correction commit landed on top
        // of the merge) and the worktree should follow the authoritative state.
        try {
            const head = execFileSync("git", ["-C", wt, "rev-parse", "HEAD"], { encoding: "utf8" }).trim();
            if (head !== commit) execFileSync("git", ["-C", wt, "checkout", "-q", commit], { stdio: "pipe" });
        } catch {}
        return wt;
    }
    execFileSync("git", ["worktree", "add", "--detach", wt, commit], { cwd: REPO_ROOT, stdio: "pipe" });
    return wt;
}

// Upsert preview rows for every (team, app) that exists for a run, plus the
// merged worktree when the run has a merge commit. Read-then-write so the
// dashboard's poll loop doesn't hammer the DB. Docs rows are always 'running'
// (file views — no process). The merged worktree is created lazily here so the
// merged rows are real, not placeholders.
function refreshPreviewRows(id) {
    const base = `${SANDBOX_ROOT}/${id}`;
    const wr = new Database(DB_PATH);
    wr.pragma("busy_timeout = 5000");
    const now = new Date().toISOString();
    try {
        const upsert = wr.prepare(`
            INSERT INTO previews (run_id, team, app, kind, label, status, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(run_id, team, app) DO UPDATE SET kind = excluded.kind, label = excluded.label, updated_at = excluded.updated_at
        `);
        const docsUrl = wr.prepare("UPDATE previews SET url = ?, pid = NULL, error = NULL, updated_at = ? WHERE run_id = ? AND team = ? AND app = 'docs'");
        const reconcile = (t, apps) => {
            // Drop rows whose app is no longer detected (e.g. a backend preview
            // started before a spec sprint's detection ran) — stop the process
            // so nothing leaks, then delete. Docs rows are re-upserted below.
            const detected = new Set(apps.map(a => a.app));
            const existing = wr.prepare("SELECT app, status, pid FROM previews WHERE run_id = ? AND team = ?").all(id, t);
            for (const r of existing) {
                if (detected.has(r.app)) continue;
                if (r.pid && (r.status === "running" || r.status === "starting")) {
                    try { process.kill(-r.pid, "SIGTERM"); } catch {}
                    setTimeout(() => { try { process.kill(-r.pid, "SIGKILL"); } catch {} }, 3000).unref?.();
                }
                wr.prepare("DELETE FROM previews WHERE run_id = ? AND team = ? AND app = ?").run(id, t, r.app);
            }
        };
        let teams = [];
        try {
            teams = readdirSync(base, { withFileTypes: true })
                .filter(d => d.isDirectory() && /^team-[A-Z]$/.test(d.name))
                .map(d => d.name.slice(5));
        } catch {}
        for (const t of teams.sort()) {
            const apps = detectApps(join(base, `team-${t}`), false, id);
            reconcile(t, apps);
            for (const app of apps) {
                const st = app.kind === "docs" ? "running" : "stopped";
                upsert.run(id, t, app.app, app.kind, app.label, st, now, now);
                if (app.kind === "docs") docsUrl.run(`/preview/${id}/${t}/docs`, now, id, t);
            }
        }
        const merged = wr.prepare("SELECT merge_commit FROM synthesis WHERE run_id = ?").get(id);
        if (merged && merged.merge_commit) {
            const mwt = `${base}/merged`;
            if (!existsSync(mwt)) {
                try { ensureMergedWorktree(id, merged.merge_commit); } catch (e) { console.error(`[api] merged worktree create failed: ${e.message}`); }
            }
            if (existsSync(mwt)) {
                const apps = detectApps(mwt, true, id);
                reconcile("merged", apps);
                for (const app of apps) {
                    const st = app.kind === "docs" ? "running" : "stopped";
                    upsert.run(id, "merged", app.app, app.kind, app.label, st, now, now);
                    if (app.kind === "docs") docsUrl.run(`/preview/${id}/merged/docs`, now, id, "merged");
                }
            }
        }
        // Stale rows: team worktrees are removed after a fused merge (runner
        // cleanup) — drop stopped/failed rows whose worktree no longer exists.
        const knownTeams = new Set(teams);
        const stale = wr.prepare("SELECT team, status FROM previews WHERE run_id = ? AND team != 'merged'").all(id);
        for (const r of stale) {
            if (!knownTeams.has(r.team) && (r.status === "stopped" || r.status === "failed")) {
                wr.prepare("DELETE FROM previews WHERE run_id = ? AND team = ?").run(id, r.team);
            }
        }
    } finally {
        wr.close();
    }
}

// Serialize preview starts: findFreePort + spawn must not interleave across
// concurrent POSTs, or two previews can grab the same port (observed: team B
// crashed with EADDRINUSE on A's port).
let previewStartChain = Promise.resolve();
function withPreviewStartLock(fn) {
    const run = previewStartChain.then(fn, fn);
    previewStartChain = run.catch(() => {});
    return run;
}

// run:team:app → last auto-restart timestamp, 90s grace so a restart storm
// (server restarts in quick succession) doesn't hot-loop spawns.
const previewRestartedAt = new Map();

// Called from the GET /previews poll: any preview marked running/starting whose
// process is DEAD gets handled — running → auto-restart (a factory-server
// restart kills the preview tree, and the user's Start intent should survive
// that), starting → failed (boot crash; retrying would hot-loop).
async function autoRestartDeadPreviews(id) {
    // Backend first per team so a restarted backend's fresh port is in place
    // before its frontend restarts (the frontend's proxy needs that port).
    const rows = db.prepare(
        "SELECT team, app, pid, status FROM previews WHERE run_id = ? AND status IN ('starting','running') AND pid IS NOT NULL ORDER BY team, CASE app WHEN 'backend' THEN 0 ELSE 1 END"
    ).all(id);
    const handled = new Set();
    for (const r of rows) {
        const key = `${id}:${r.team}:${r.app}`;
        if (handled.has(key)) continue;
        let alive = true;
        try { process.kill(r.pid, 0); } catch { alive = false; }
        if (alive) continue;
        if (r.status === "starting") {
            const wr = new Database(DB_PATH);
            wr.pragma("busy_timeout = 5000");
            const logTail = readLogTail(`${resolve(dirname(new URL(import.meta.url).pathname), "..", "logs")}/preview-${id}-${r.team}-${r.app}.log`);
            wr.prepare("UPDATE previews SET status = 'failed', pid = NULL, error = ?, updated_at = ? WHERE run_id = ? AND team = ? AND app = ?")
                .run("process exited during startup — see log" + logTail, new Date().toISOString(), id, r.team, r.app);
            wr.close();
            continue;
        }
        previewRestartedAt.set(key, Date.now());
        console.log(`[api] preview ${id} ${r.team}/${r.app} died (pid ${r.pid}) — auto-restarting`);
        // A dead backend leaves its frontend's proxy pointing at a stale port —
        // restart the frontend too, after the backend has its new port.
        let fe = null;
        if (r.app === "backend") {
            fe = db.prepare("SELECT pid FROM previews WHERE run_id = ? AND team = ? AND app = 'frontend' AND status = 'running' AND pid IS NOT NULL").get(id, r.team);
            if (fe?.pid) {
                handled.add(`${id}:${r.team}:frontend`);
                await stopPreview(id, r.team, "frontend");
            }
        }
        try {
            await withPreviewStartLock(() => startPreview(id, r.team, r.app, r.app === "frontend" ? { backendPort: resolveBackendPort(id, r.team) } : {}));
        } catch (e) {
            console.error(`[api] preview auto-restart ${id} ${r.team}/${r.app} failed: ${e.message}`);
        }
        if (fe?.pid) {
            try {
                await withPreviewStartLock(() => startPreview(id, r.team, "frontend", { backendPort: resolveBackendPort(id, r.team) }));
            } catch (e) {
                console.error(`[api] preview auto-restart ${id} ${r.team}/frontend failed: ${e.message}`);
            }
        }
    }
}

// Spawn a preview app in the team worktree (or the merged worktree) and poll
// its port until it accepts connections. Long-running and detached — but a
// factory-server restart STILL kills the tree on this box, so the watchdog
// (autoRestartDeadPreviews) brings it back on the next poll.
async function startPreview(runId, team, app, opts = {}) {
    const base = `${SANDBOX_ROOT}/${runId}`;
    let wt;
    let isMerged = false;
    if (team === "merged") {
        const synth = db.prepare("SELECT merge_commit FROM synthesis WHERE run_id = ?").get(runId);
        if (!synth || !synth.merge_commit) return { error: `run ${runId} has no merge commit yet` };
        wt = ensureMergedWorktree(runId, synth.merge_commit);
        isMerged = true;
    } else {
        if (!/^[A-Z]$/.test(team)) return { error: `invalid team ${team}` };
        wt = `${base}/team-${team}`;
        if (!existsSync(wt)) return { error: `worktree ${wt} does not exist` };
    }
    const entry = detectApps(wt, isMerged, runId).find(a => a.app === app);
    if (!entry) return { error: `no '${app}' deliverable in this worktree (the sprint's agents didn't change those files)` };
    if (entry.kind === "docs") return { error: "docs are already live — open them from the panel" };

    const { spawn } = await import("node:child_process");
    const { copyFileSync } = await import("node:fs");
    const logDir = resolve(dirname(new URL(import.meta.url).pathname), "..", "logs");
    mkdirSync(logDir, { recursive: true });

    // Cargo servers read PORT from the environment (dotenvy does not override
    // existing env). Ensure a .env exists so DB/JWT/etc. defaults are present.
    if (entry.kind === "cargo" && !existsSync(join(entry.dir, ".env"))) {
        const example = join(REPO_ROOT, ".env.example");
        try {
            copyFileSync(example, join(entry.dir, ".env"));
            console.log(`[api] preview ${runId} ${team}/${app}: copied .env.example -> ${join(entry.dir, ".env")}`);
        } catch (e) {
            console.error(`[api] preview ${runId} ${team}/${app}: .env copy failed: ${e.message}`);
        }
    }

    // Frontend: fresh worktrees have no node_modules (gitignored, not checked
    // out) — install once before spawning. Then generate the proxy config so
    // the app talks to THIS sprint's backend preview, not the dev-stack 8080.
    let viteCfg = null;
    if (entry.kind === "vite") {
        if (!existsSync(join(entry.dir, "node_modules"))) {
            const logFile = `${resolve(dirname(new URL(import.meta.url).pathname), "..", "logs")}/preview-${runId}-${team}-${app}.log`;
            appendFileSync(logFile, `\n[frontend] node_modules missing — installing deps…\n`);
            const ok = await installFrontendDeps(entry.dir, logFile);
            if (!ok) {
                const err = "npm install failed — see log" + readLogTail(logFile);
                const wr = new Database(DB_PATH);
                wr.pragma("busy_timeout = 5000");
                wr.prepare("UPDATE previews SET status = 'failed', pid = NULL, error = ?, updated_at = ? WHERE run_id = ? AND team = ? AND app = ?")
                    .run(err, new Date().toISOString(), runId, team, app);
                wr.close();
                return { run_id: runId, team, app, status: "failed", error: err };
            }
        }
        const backendPort = opts.backendPort ?? resolveBackendPort(runId, team);
        if (backendPort) viteCfg = writeVitePreviewConfig(entry.dir, backendPort);
    }

    const port = opts.port || (await findFreePort(8110));
    if (!port) return { error: "no free port found above 8110" };

    const spawnEnv = { ...process.env, PORT: String(port), PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" };
    if (entry.kind === "cargo" && !existsSync(join(entry.dir, ".env"))) {
        // Last resort: point at the local dev Postgres so the server can boot.
        spawnEnv.DATABASE_URL = "postgres://bytescape:bytescape@localhost:5432/bytescape";
    }

    const logFile = `${logDir}/preview-${runId}-${team}-${app}.log`;
    writeFileSync(logFile, `===== ${new Date().toISOString()} — preview ${runId} ${team}/${app} (${entry.label}) on port ${port} =====\n`);

    const args = entry.kind === "vite"
        ? [...entry.args, ...(viteCfg ? ["--config", viteCfg] : []), "--port", String(port)]
        : entry.args;
    const child = spawn(entry.cmd, args, {
        cwd: entry.dir,
        detached: true,
        stdio: ["ignore", "pipe", "pipe"],
        env: spawnEnv,
    });
    child.stdout.on("data", d => appendFileSync(logFile, d));
    child.stderr.on("data", d => appendFileSync(logFile, `[stderr] ${d}`));
    let exited = false;
    child.once("exit", (code, sig) => { exited = true; appendFileSync(logFile, `\n[exit ${code ?? sig}]\n`); });

    const now = new Date().toISOString();
    const wr = new Database(DB_PATH);
    wr.pragma("busy_timeout = 5000");
    wr.prepare(`UPDATE previews SET status = 'starting', pid = ?, port = ?, url = ?, log_file = ?, error = NULL, kind = ?, label = ?, updated_at = ? WHERE run_id = ? AND team = ? AND app = ?`)
        .run(child.pid, port, `http://127.0.0.1:${port}`, logFile, entry.kind, entry.label, now, runId, team, app);
    wr.close();

    // Poll the port (cargo builds take a while). State transitions happen
    // server-side; the dashboard just reads the row.
    (async () => {
        const deadline = Date.now() + 900000;
        while (Date.now() < deadline) {
            await new Promise(r => setTimeout(r, 2000));
            if (exited) break;
            const open = await new Promise((resolve) => {
                const sock = netConnect({ port, host: "127.0.0.1" });
                sock.once("connect", () => { sock.destroy(); resolve(true); });
                sock.once("error", () => resolve(false));
                setTimeout(() => { sock.destroy(); resolve(false); }, 1200).unref?.();
            });
            if (open) {
                const w2 = new Database(DB_PATH);
                w2.pragma("busy_timeout = 5000");
                w2.prepare("UPDATE previews SET status = 'running', error = NULL, updated_at = ? WHERE run_id = ? AND team = ? AND app = ?")
                    .run(new Date().toISOString(), runId, team, app);
                w2.close();
                return;
            }
        }
        const w3 = new Database(DB_PATH);
        w3.pragma("busy_timeout = 5000");
        const row = w3.prepare("SELECT pid FROM previews WHERE run_id = ? AND team = ? AND app = ?").get(runId, team, app);
        const tail = readLogTail(logFile);
        const err = (exited ? "process exited before the port opened" : "timed out waiting for the app to bind its port") + tail;
        w3.prepare("UPDATE previews SET status = 'failed', error = ?, updated_at = ? WHERE run_id = ? AND team = ? AND app = ?")
            .run(err, new Date().toISOString(), runId, team, app);
        w3.close();
        if (row?.pid) { try { process.kill(-row.pid, "SIGKILL"); } catch {} }
    })();
    child.unref();
    return { run_id: runId, team, app, status: "starting", port, log: logFile };
}

// Stop a preview by killing its process GROUP (cargo spawns the server binary
// as a child — killing only cargo would orphan it).
async function stopPreview(runId, team, app) {
    const wr = new Database(DB_PATH);
    wr.pragma("busy_timeout = 5000");
    const row = wr.prepare("SELECT pid FROM previews WHERE run_id = ? AND team = ? AND app = ?").get(runId, team, app);
    const now = new Date().toISOString();
    if (!row || !row.pid) {
        wr.prepare("UPDATE previews SET status = 'stopped', pid = NULL, error = NULL, updated_at = ? WHERE run_id = ? AND team = ? AND app = ?")
            .run(now, runId, team, app);
        wr.close();
        return { run_id: runId, team, app, status: "stopped" };
    }
    try { process.kill(-row.pid, "SIGTERM"); } catch {}
    setTimeout(() => {
        try { process.kill(-row.pid, "SIGKILL"); } catch {}
    }, 3000).unref?.();
    wr.prepare("UPDATE previews SET status = 'stopped', pid = NULL, error = NULL, updated_at = ? WHERE run_id = ? AND team = ? AND app = ?")
        .run(now, runId, team, app);
    wr.close();
    return { run_id: runId, team, app, status: "stopped" };
}

// GET /api/runs/:id/previews — all sandbox preview rows for the run.
const lastPreviewRefresh = new Map();
route("GET", "/api/runs/([^/]+)/previews", (req, url, params) => {
    const id = params[1];
    // Git-diff detection is per-request and heavy-ish; the dashboard's 2s poll
    // re-renders from the same rows, so refresh at most every 10s per run.
    const last = lastPreviewRefresh.get(id) || 0;
    if (Date.now() - last > 10000) {
        try { refreshPreviewRows(id); } catch (e) { console.error(`[api] preview refresh failed: ${e.message}`); }
        lastPreviewRefresh.set(id, Date.now());
    }
    const rows = db.prepare("SELECT * FROM previews WHERE run_id = ? ORDER BY team, app").all(id);
    // Fire-and-forget: dead running previews get brought back, which also
    // flips any stale 'running' rows the user would otherwise see.
    void autoRestartDeadPreviews(id);
    return json(rows);
});

// POST /api/runs/:id/preview/:team/:app/start — spawn the team's own live copy.
route("POST", "/api/runs/([^/]+)/preview/([A-Za-z]+)/([a-z]+)/start", async (req, url, params) => {
    const out = await withPreviewStartLock(() => startPreview(params[1], params[2], params[3]));
    if (out.error) return json(out, 409);
    return json(out);
});

// POST /api/runs/:id/preview/:team/play — the one-click sandbox. Builds the
// backend and frontend together (parallel spawns; port allocation serialized
// by the start lock), wires the frontend's API proxy to the backend preview,
// and reports the URLs the dashboard opens once both are ready. Idempotent:
// apps already running/starting are reused, not restarted.
async function playPreview(runId, team) {
    const base = `${SANDBOX_ROOT}/${runId}`;
    let wt, isMerged = false;
    if (team === "merged") {
        const synth = db.prepare("SELECT merge_commit FROM synthesis WHERE run_id = ?").get(runId);
        if (!synth || !synth.merge_commit) return { error: `run ${runId} has no merge commit yet` };
        wt = ensureMergedWorktree(runId, synth.merge_commit);
        isMerged = true;
    } else {
        if (!/^[A-Z]$/.test(team)) return { error: `invalid team ${team}` };
        wt = `${base}/team-${team}`;
        if (!existsSync(wt)) return { error: `worktree ${wt} does not exist` };
    }
    const runnable = detectApps(wt, isMerged, runId).filter(a => a.app === "backend" || a.app === "frontend");
    if (!runnable.length) return { error: "nothing to run — this worktree produced only design specs (docs are already live)" };

    const row = (app) => db.prepare("SELECT status, port FROM previews WHERE run_id = ? AND team = ? AND app = ?").get(runId, team, app);

    // Backend first: reuse a live one — its port becomes the frontend proxy target.
    let backendPort = null;
    const tasks = [];
    if (runnable.some(a => a.app === "backend")) {
        const beRow = row("backend");
        if (beRow && (beRow.status === "running" || beRow.status === "starting") && beRow.port) {
            backendPort = beRow.port;
        } else {
            backendPort = await findFreePort(8110);
            tasks.push({ app: "backend", port: backendPort });
        }
    }
    if (runnable.some(a => a.app === "frontend")) {
        const feRow = row("frontend");
        if (!feRow || (feRow.status !== "running" && feRow.status !== "starting")) {
            const fePort = await findFreePort(backendPort ? backendPort + 1 : 8110);
            tasks.push({ app: "frontend", port: fePort });
        }
    }
    const results = await Promise.all(tasks.map(t => startPreview(runId, team, t.app, { port: t.port, backendPort })));
    const be = results.find(r => r.app === "backend") || row("backend");
    const fe = results.find(r => r.app === "frontend") || row("frontend");
    return {
        run_id: runId, team,
        status: tasks.length ? "starting" : "already",
        backend: be || null,
        frontend: fe || null,
        backend_url: be?.port ? `http://127.0.0.1:${be.port}` : null,
        frontend_url: fe?.port ? `http://127.0.0.1:${fe.port}` : null,
        open_url: fe?.port ? `http://127.0.0.1:${fe.port}` : (be?.port ? `/preview/${runId}/${team}/backend` : null),
    };
}

route("POST", "/api/runs/([^/]+)/preview/([A-Za-z]+)/play", async (req, url, params) => {
    const out = await withPreviewStartLock(() => playPreview(params[1], params[2]));
    if (out.error) return json(out, 409);
    return json(out);
});

// POST /api/runs/:id/preview/:team/:app/stop — stop the team's preview.
// app='all' stops every runnable app (backend + frontend) for the team.
route("POST", "/api/runs/([^/]+)/preview/([A-Za-z]+)/([a-z]+)/stop", async (req, url, params) => {
    const [id, team, app] = [params[1], params[2], params[3]];
    if (app === "all") {
        const targets = db.prepare("SELECT app FROM previews WHERE run_id = ? AND team = ? AND kind IN ('cargo','vite') AND status IN ('running','starting')").all(id, team);
        const outs = [];
        for (const t of targets) outs.push(await stopPreview(id, team, t.app));
        return json(outs);
    }
    return json(await stopPreview(id, team, app));
});

// GET /api/previews/:id/:team/:app/health — server-side probe of a running
// preview (the app itself sends no CORS headers, so the browser can't probe
// it directly; the factory proxies instead).
route("GET", "/api/previews/([^/]+)/([A-Za-z]+)/([a-z]+)/health", async (req, url, params) => {
    const [id, team, app] = [params[1], params[2], params[3]];
    const row = db.prepare("SELECT port, status FROM previews WHERE run_id = ? AND team = ? AND app = ?").get(id, team, app);
    if (!row || row.status !== "running" || !row.port) return json({ status: "not_running" });
    const probePath = app === "frontend" ? "/" : "/api/health";
    try {
        const res = await fetch(`http://127.0.0.1:${row.port}${probePath}`, { signal: AbortSignal.timeout(3000) });
        const body = await res.text();
        return json({ status: "ok", http: res.status, body: body.slice(0, 2000) });
    } catch (e) {
        return json({ status: "error", error: String(e.message || e) });
    }
});

// GET /api/previews/:id/:team/docs — a spec file from the team worktree,
// rendered to HTML. ?file= is repo-root-relative; guarded against traversal.
route("GET", "/api/previews/([^/]+)/([A-Za-z]+)/docs", (req, url, params) => {
    const [id, team] = [params[1], params[2]];
    const isMerged = team === "merged";
    const wt = isMerged ? `${SANDBOX_ROOT}/${id}/merged` : `${SANDBOX_ROOT}/${id}/team-${team}`;
    if (!existsSync(wt)) return notFound(`no worktree for ${id} ${team}`);
    const files = gitChangedPaths(wt, isMerged, id).filter(p => p.endsWith(".md") && !p.startsWith("software-factory/"));
    const requested = url.searchParams.get("file");
    let file = requested && files.includes(requested) ? requested : (files[0] || null);
    if (!file) return json({ file: null, files, html: "<p><i>no spec files on this branch yet</i></p>" });
    try {
        const abs = resolve(wt, file);
        if (!abs.startsWith(resolve(wt) + sep)) return json({ error: "bad path" }, 400);
        const md = readFileSync(abs, "utf8");
        return json({ file, files, html: mdToHtml(md) });
    } catch (e) {
        return json({ error: String(e.message || e) }, 500);
    }
});

// Minimal markdown → HTML for the docs preview (specs are structured md:
// headings, lists, code fences, tables, bold/italic/inline code, links).
function mdToHtml(md) {
    const esc = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
    const inline = (s) => s
        .replace(/`([^`]+)`/g, (m, c) => `<code>${esc(c)}</code>`)
        .replace(/\*\*([^*]+)\*\*/g, (m, b) => `<b>${b}</b>`)
        .replace(/\*([^*]+)\*/g, (m, i) => `<i>${i}</i>`)
        .replace(/\[([^\]]+)\]\(([^)]+)\)/g, (m, t, u) => `<a href="${esc(u)}" target="_blank" rel="noopener">${t}</a>`);
    const lines = md.replace(/\r\n/g, "\n").split("\n");
    const out = [];
    let list = null, code = null, inTable = false, tableHead = false;
    const closeList = () => { if (list) { out.push(`</${list}>`); list = null; } };
    const closeTable = () => { if (inTable) { out.push("</table>"); inTable = false; } };
    for (const raw of lines) {
        if (code) {
            if (/^```/.test(raw)) { out.push("</code></pre>"); code = null; }
            else out.push(esc(raw));
            continue;
        }
        if (/^```/.test(raw)) { closeList(); closeTable(); out.push("<pre><code>"); code = true; continue; }
        const h = /^(#{1,6})\s+(.*)$/.exec(raw);
        if (h) { closeList(); closeTable(); const n = h[1].length; out.push(`<h${n}>${inline(h[2])}</h${n}>`); continue; }
        if (/^> ?/.test(raw)) { closeList(); closeTable(); out.push(`<blockquote>${inline(raw.replace(/^> ?/, ""))}</blockquote>`); continue; }
        if (raw.trim().startsWith("|")) {
            closeList();
            if (!inTable) { inTable = true; tableHead = true; out.push("<table>"); }
            const cells = raw.trim().replace(/^\||\|$/g, "").split("|").map(c => c.trim());
            if (tableHead && cells.every(c => /^:?-+:?$/.test(c))) { tableHead = false; continue; }
            const tag = tableHead ? "th" : "td";
            out.push(`<tr>${cells.map(c => `<${tag}>${inline(c)}</${tag}>`).join("")}</tr>`);
            tableHead = false;
            continue;
        }
        if (inTable) { out.push("</table>"); inTable = false; }
        const li = /^\s*[-*]\s+(.*)$/.exec(raw) || /^\s*\d+\.\s+(.*)$/.exec(raw);
        if (li) {
            if (list !== "ul") { closeList(); out.push("<ul>"); list = "ul"; }
            out.push(`<li>${inline(li[1])}</li>`);
            continue;
        }
        if (/^\s*$/.test(raw)) { closeList(); out.push(""); continue; }
        out.push(`<p>${inline(raw)}</p>`);
    }
    if (code) out.push("</code></pre>");
    closeList();
    closeTable();
    return out.join("\n");
}

// GET /preview/:id/:team/:app — human-facing landing page per deliverable.
// Backend-only previews 404 at the root, so the raw port is a dead end; the
// landing is the view (live status, endpoints). Frontend embeds the app.
// Docs renders the team's spec files.
route("GET", "/preview/([^/]+)/([A-Za-z]+)/([a-z]+)", (req, url, params) => {
    const [id, team, app] = [params[1], params[2], params[3]];
    const row = db.prepare("SELECT * FROM previews WHERE run_id = ? AND team = ? AND app = ?").get(id, team, app);
    const port = row?.port || "?";
    const runName = db.prepare("SELECT sprint_name, sprint_id FROM runs WHERE id = ?").get(id);
    const story = runName?.sprint_id ? ` · ${runName.sprint_id}` : "";
    const head = (body) => ({
        status: 200,
        headers: { "content-type": "text/html; charset=utf-8" },
        body: `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>${escHtml(id)} · Team ${escHtml(team)} — ${escHtml(app)}</title>
<style>
:root { --bg:#0d1117; --panel:#161b22; --border:#30363d; --text:#e6edf3; --dim:#8b949e; --green:#3fb950; --red:#e84848; --yellow:#d29922; --accent:#58a6ff; --mono:ui-monospace,SFMono-Regular,Menlo,monospace; }
body { margin:0; background:var(--bg); color:var(--text); font-family:var(--mono); }
.top { padding:16px 24px; border-bottom:1px solid var(--border); display:flex; justify-content:space-between; align-items:center; gap:12px; flex-wrap:wrap; }
.top h1 { font-size:15px; margin:0; } .top .sub { color:var(--dim); font-size:11px; margin-top:2px; }
.chip { font-size:11px; padding:3px 8px; border-radius:4px; border:1px solid var(--border); }
.chip.ok { color:var(--green); border-color:var(--green); } .chip.bad { color:var(--red); border-color:var(--red); } .chip.wait { color:var(--yellow); border-color:var(--yellow); }
a { color:var(--accent); text-decoration:none; } a:hover { text-decoration:underline; }
.btn { display:inline-block; padding:6px 12px; border-radius:4px; font-size:12px; border:1px solid var(--green); color:var(--green); }
pre { background:#0a0e14; border:1px solid var(--border); border-radius:6px; padding:10px; font-size:11px; overflow:auto; color:#7ee787; white-space:pre-wrap; }
table { border-collapse:collapse; } td, th { text-align:left; padding:6px 8px; border-bottom:1px solid var(--border); font-size:12px; }
.docs { display:flex; min-height:calc(100vh - 60px); }
.side { width:260px; border-right:1px solid var(--border); padding:12px 0; overflow:auto; flex-shrink:0; }
.side a { display:block; padding:6px 16px; font-size:12px; color:var(--text-dim); border-left:2px solid transparent; }
.side a.on { color:var(--text); background:rgba(88,166,255,0.08); border-left-color:var(--accent); }
.content { flex:1; padding:24px 32px; max-width:900px; font-family:var(--sans); line-height:1.6; }
.content h1,h2,h3 { font-family:var(--mono); }
.content code { background:#161b22; padding:1px 5px; border-radius:4px; font-size:12px; }
.content pre code { background:none; padding:0; }
.content blockquote { border-left:3px solid var(--border); margin:0; padding-left:12px; color:var(--dim); }
iframe.frame { width:100%; height:calc(100vh - 60px); border:0; background:#fff; }
</style></head><body>
${body}</body></html>`
    });
    if (app === "docs") {
        return head(`<div class="docs">
<div class="side" id="side">loading…</div>
<div class="content" id="content"><i>loading specs…</i></div>
</div>
<script>
async function load(file) {
    const q = file ? "?file=" + encodeURIComponent(file) : "";
    const r = await fetch("/api/previews/${id}/${team}/docs" + q);
    const j = await r.json();
    document.getElementById("side").innerHTML =
        (j.files || []).map(f => '<a href="/preview/${id}/${team}/docs?file=' + encodeURIComponent(f) + '" class="' + (f === j.file ? "on" : "") + '">' + f.split("/").pop() + "</a>").join("") || "<div style='padding:0 16px;color:var(--dim);font-size:11px'>no specs yet</div>";
    document.getElementById("content").innerHTML = j.html || "<p>no content</p>";
}
load("${escHtml(url.searchParams.get("file") || "")}");
</script>`);
    }
    if (app === "frontend") {
        return head(`<div class="top">
<div><h1>🖥 Sandbox Preview — ${escHtml(id)} · Team ${escHtml(team)} · Frontend${story}</h1>
<div class="sub">Vite dev server · port :${port} · <span id="chip" class="chip wait">checking…</span></div></div>
<div style="display:flex;gap:10px;align-items:center"><a href="/preview/${id}/${team}" style="font-size:11px">← team</a><a class="btn" href="http://127.0.0.1:${port}" target="_blank" rel="noopener">↗ Open in new tab</a></div>
</div>
<iframe class="frame" src="http://127.0.0.1:${port}" sandbox="allow-scripts allow-same-origin allow-forms allow-popups" title="frontend preview"></iframe>
<script>
setInterval(async () => {
    try {
        const r = await fetch("/api/previews/${id}/${team}/frontend/health");
        const j = await r.json();
        const c = document.getElementById("chip");
        c.textContent = j.status === "ok" ? "● running" : "○ stopped";
        c.className = "chip " + (j.status === "ok" ? "ok" : "");
    } catch {}
}, 3000);
</script>`);
    }
    // backend landing
    return head(`<div class="top">
<div><h1>🖥 Sandbox Preview — ${escHtml(id)} · Team ${escHtml(team)} · Backend${story}</h1>
<div class="sub">${escHtml(row?.label || "Bytescape Server")} · port :${port} · <span id="chip" class="chip wait">checking…</span></div></div>
<div style="display:flex;gap:10px;align-items:center"><a href="/preview/${id}/${team}" style="font-size:11px">← team</a><a class="btn" id="open" href="http://127.0.0.1:${port}" target="_blank" rel="noopener">↗ Open at :${port}</a></div>
</div>
<div style="padding:16px 24px">
<pre id="health">—</pre>
<b style="font-size:12px">This preview is the Bytescape backend (API only — no web UI yet).</b>
<table style="margin-top:8px">
<tr><th>Endpoint</th><th>Purpose</th></tr>
<tr><td><a href="http://127.0.0.1:${port}/api/health" target="_blank" rel="noopener">GET /api/health</a></td><td>server + database status</td></tr>
<tr><td><a href="http://127.0.0.1:${port}/.well-known/did.json" target="_blank" rel="noopener">GET /{handle}/.well-known/did.json</a></td><td>resolve a did:web DID document (404 for unknown handles)</td></tr>
<tr><td><code>POST /api/accounts</code> <span style="color:var(--dim)">{"username":"alice","email":"alice@x.dev"}</span></td><td>create a native user → did:web identity (key material never returned)</td></tr>
</table>
<div style="color:var(--dim);font-size:11px;margin-top:8px">A frontend preview appears here when a sprint changes <code>bytescape-frontend/</code> files; design-spec sprints get a rendered docs view instead.</div>
</div>
<script>
async function poll() {
    try {
        const r = await fetch("/api/previews/${id}/${team}/backend/health");
        const j = await r.json();
        const chip = document.getElementById("chip");
        if (j.status === "ok") { chip.textContent = "● healthy"; chip.className = "chip ok"; document.getElementById("health").textContent = j.body; }
        else if (j.status === "not_running") { chip.textContent = "○ stopped"; chip.className = "chip"; document.getElementById("health").textContent = "preview not running — start it from the dashboard"; }
        else { chip.textContent = "✗ error"; chip.className = "chip bad"; document.getElementById("health").textContent = j.error || "unreachable"; }
    } catch (e) { document.getElementById("chip").textContent = "✗ unreachable"; }
}
poll(); setInterval(poll, 3000);
</script>`);
});

// GET /preview/:id/:team — app chooser for a team's sandbox.
route("GET", "/preview/([^/]+)/([A-Za-z]+)", (req, url, params) => {
    const [id, team] = [params[1], params[2]];
    const rows = db.prepare("SELECT app, label, status, port FROM previews WHERE run_id = ? AND team = ? ORDER BY app").all(id, team);
    const runName = db.prepare("SELECT sprint_name FROM runs WHERE id = ?").get(id);
    const list = rows.length
        ? rows.map(r => `<div style="display:flex;justify-content:space-between;align-items:center;padding:10px 14px;border:1px solid var(--border);border-radius:6px;margin-bottom:8px">
            <div><b style="font-size:13px">${escHtml(r.label || r.app)}</b>
            <div style="color:var(--dim);font-size:11px;margin-top:2px">status: ${escHtml(r.status)}${r.port ? ` · port :${r.port}` : ""}</div></div>
            <a href="/preview/${id}/${team}/${r.app}" style="color:var(--accent);font-size:12px">Open →</a></div>`).join("")
        : `<div style="color:var(--dim);font-size:12px">No deliverables detected yet — the agents are still working or changed nothing.</div>`;
    return {
        status: 200,
        headers: { "content-type": "text/html; charset=utf-8" },
        body: `<!doctype html><html lang="en"><head><meta charset="utf-8"><title>${escHtml(id)} · Team ${escHtml(team)}</title>
<style>:root{--bg:#0d1117;--panel:#161b22;--border:#30363d;--text:#e6edf3;--dim:#8b949e;--accent:#58a6ff;--mono:ui-monospace,SFMono-Regular,Menlo,monospace}body{margin:0;background:var(--bg);color:var(--text);font-family:var(--mono);padding:32px}h1{font-size:16px;margin:0 0 4px}.sub{color:var(--dim);font-size:12px;margin-bottom:20px}a{color:var(--accent);text-decoration:none}</style></head><body>
<h1>🖥 Sandbox — ${escHtml(id)} · Team ${escHtml(team)}</h1>
<div class="sub">${escHtml(runName?.sprint_name || "")} — the team's deliverables (detected from what they changed)</div>
${list}
<div style="margin-top:16px;font-size:11px;color:var(--dim)"><a href="/">← back to dashboard</a></div>
</body></html>`
    };
});

// POST /api/sprints — launch a new sprint with chosen models, an optional issue
// list, and optional attachments. Writes a config file the runner consumes via
// --sprint-config, then spawns the runner detached. Returns immediately; the
// dashboard polls /api/runs to see the new run appear.
route("POST", "/api/sprints", async (req, url, params) => {
    const body = await readBody(req);

    // models: array of { id, label? } — one entry per team instance (duplicates
    // allowed for quantity). Require at least one, cap at 26 (team letters A-Z).
    const models = Array.isArray(body.models) ? body.models.filter(m => m && m.id) : [];
    for (const m of models) {
        if (typeof m.id !== "string") {
            return json({ error: `model id must be a string, got ${JSON.stringify(m.id)}` }, 400);
        }
    }
    if (models.length === 0) return json({ error: "at least one model required" }, 400);
    if (models.length > 26) return json({ error: "max 26 teams per sprint (letters A-Z)" }, 400);

    // brief: new description text (optional if issues are selected)
    const brief = (body.brief || "").trim();

    // plane_story: optional Plane issue reference ("BYTES-45", "45", or UUID).
    // Syncs the board: launch → In Progress, merge → Review.
    let planeStory = (body.plane_story || "").toString().trim();
    if (planeStory && !/^[A-Za-z0-9-]+$/.test(planeStory)) {
        return json({ error: "plane_story must be an identifier like BYTES-45 or a UUID" }, 400);
    }
    planeStory = planeStory || null;

    // issues: array of issue ids to include in the brief
    const issueIds = Array.isArray(body.issue_ids)
        ? body.issue_ids.map(Number).filter(n => Number.isInteger(n) && n > 0)
        : [];
    const issues = issueIds.length
        ? db.prepare(`SELECT id, feedback FROM issues WHERE id IN (${issueIds.map(() => "?").join(",")})`).all(...issueIds)
        : [];
    const issueText = issues.map(i => `- ISSUE #${i.id}: ${i.feedback.trim()}`).join("\n");

    // tickets: pending feedback tickets (iteration_run_id IS NULL) to attach
    const ticketIds = Array.isArray(body.ticket_ids)
        ? body.ticket_ids.map(Number).filter(n => Number.isInteger(n) && n > 0)
        : [];
    const tickets = ticketIds.length
        ? db.prepare(`SELECT id, feedback FROM feedback WHERE iteration_run_id IS NULL AND id IN (${ticketIds.map(() => "?").join(",")})`).all(...ticketIds)
        : [];
    const ticketText = tickets.map(t => `- TICKET #${t.id}: ${t.feedback.trim()}`).join("\n");

    if (!brief && !issueText && !ticketText) {
        return json({ error: "brief, at least one issue, or at least one ticket required" }, 400);
    }

    // attachments: array of { name, data (base64) } — cap total size at 8 MB
    const attachments = Array.isArray(body.attachments) ? body.attachments : [];
    const MAX_ATTACH = 8 * 1024 * 1024;
    let totalBytes = 0;
    for (const a of attachments) {
        if (!a.name || typeof a.data !== "string") return json({ error: "attachment must have name and base64 data" }, 400);
        if (!/^[A-Za-z0-9._ -]+$/.test(a.name)) return json({ error: `invalid attachment name: ${a.name}` }, 400);
        totalBytes += a.data.length * 0.75;
    }
    if (totalBytes > MAX_ATTACH) return json({ error: "attachments total exceeds 8 MB" }, 400);

    // Compose the full brief: new text first, then selected issues + tickets
    const fullBrief = [brief, issueText, ticketText].filter(Boolean)
        .join("\n\n════════════════════════════\n\nSELECTED ITEMS TO FIX:\n\n");

    // Write sprint config file for the runner and launch it detached.
    await launchSprintRun({ models, brief: fullBrief, attachments, ticket_ids: ticketIds, plane_story: planeStory });

    return json({
        status: "launched",
        models: models.map(m => m.id),
        issue_count: issues.length,
        ticket_count: tickets.length,
        attachment_count: attachments.length,
        plane_story: planeStory,
        brief: fullBrief,
    });
});

// POST /api/sessions/:id/archive
route("POST", "/api/sessions/([^/]+)/archive", async (req, url, params) => {
    const id = params[1];
    if (!SAFE_SEGMENT.test(id)) return json({ error: "invalid id" }, 400);
    const body = await readBody(req);
    const archived = body.archived === undefined ? true : Boolean(body.archived);

    const writerDb = new Database(DB_PATH);
    writerDb.pragma("busy_timeout = 5000");
    const result = writerDb.prepare("UPDATE sessions SET is_archived = ? WHERE id = ?").run(archived ? 1 : 0, id);
    writerDb.close();

    return result.changes > 0
        ? json({ id, archived })
        : notFound(`no session ${id}`);
});

// GET /api/analytics/model-winrate
route("GET", "/api/analytics/model-winrate", () => {
    const rows = db.prepare(`
        SELECT
            r.winner_model as model,
            COUNT(*) as wins,
            (SELECT COUNT(*) FROM runs r2 WHERE r2.winner_model IS NOT NULL AND r2.winner_model != 'draw' AND r2.solo IS NOT 1) as total_decided,
            (SELECT COUNT(DISTINCT s.id) FROM sessions s
             JOIN runs r3 ON r3.id = s.run_id
             WHERE r3.winner_model IS NOT NULL AND r3.winner_model != 'draw' AND r3.solo IS NOT 1 AND s.model = r.winner_model) as total_runs
        FROM runs r
        WHERE r.winner_model IS NOT NULL AND r.winner_model != 'draw' AND r.solo IS NOT 1
        GROUP BY r.winner_model
        ORDER BY wins DESC
    `).all();
    return json(rows);
});

// GET /api/analytics/phase-duration
route("GET", "/api/analytics/phase-duration", () => {
    const rows = db.prepare(`
        SELECT
            model,
            agent_type,
            AVG(duration_ms) as avg_duration_ms,
            MIN(duration_ms) as min_duration_ms,
            MAX(duration_ms) as max_duration_ms,
            COUNT(*) as count
        FROM tasks
        WHERE model IS NOT NULL AND duration_ms > 0
        GROUP BY model, agent_type
        ORDER BY model, agent_type
    `).all();
    return json(rows);
});

// GET /api/analytics/tool-usage
// Cached 30s: data changes slowly, and these aggregations scan ~1M tool_call
// rows — a repeat tab switch must not re-block the event loop.
const analyticsCache = new Map(); // path -> { at, data }
const ANALYTICS_TTL_MS = 30_000;
const analyticsRefreshing = new Set(); // paths with a background refresh pending
// Stale-while-revalidate: a fresh hit returns immediately; a stale hit
// returns the old value and schedules a background recompute (so the event
// loop never blocks on the request path); a miss computes inline (only the
// very first request per process — boot warm-up covers that too).
function analyticsCached(path, fn) {
    const hit = analyticsCache.get(path);
    if (hit && Date.now() - hit.at < ANALYTICS_TTL_MS) return hit.data;
    if (hit) {
        if (!analyticsRefreshing.has(path)) {
            analyticsRefreshing.add(path);
            setTimeout(() => {
                try {
                    analyticsCache.set(path, { at: Date.now(), data: fn() });
                } catch (e) {
                    console.error(`[api] analytics background refresh failed for ${path}:`, e);
                } finally {
                    analyticsRefreshing.delete(path);
                }
            }, 20);
        }
        return hit.data;
    }
    const data = fn();
    analyticsCache.set(path, { at: Date.now(), data });
    return data;
}
route("GET", "/api/analytics/tool-usage", () => {
    const rows = analyticsCached("tool-usage", () => db.prepare(`
        SELECT
            tool_name,
            COUNT(*) as call_count,
            AVG(duration_ms) as avg_duration_ms,
            COUNT(DISTINCT session_id) as session_count
        FROM tool_calls
        GROUP BY tool_name
        ORDER BY call_count DESC
    `).all());
    return json(rows);
});

// GET /api/analytics/cost-per-quality — cost per win, total spend per model
route("GET", "/api/analytics/cost-per-quality", () => {
    const rows = db.prepare(`
        SELECT
            m.model,
            m.provider,
            SUM(m.total_cost) as total_spend,
            SUM(m.total_tokens) as total_tokens,
            COUNT(DISTINCT m.session_id) as session_count,
            (SELECT COUNT(*) FROM runs r WHERE r.winner_model = m.model AND r.solo IS NOT 1) as wins,
            (SELECT COUNT(*) FROM runs r WHERE r.winner_model IS NOT NULL AND r.winner_model != 'draw' AND r.solo IS NOT 1) as total_decided
        FROM messages m
        WHERE m.model IS NOT NULL
        GROUP BY m.model, m.provider
        ORDER BY total_spend DESC
    `).all();
    // Calculate cost-per-win
    for (const row of rows) {
        row.cost_per_win = row.wins > 0 ? row.total_spend / row.wins : null;
        row.win_rate = row.total_decided > 0 ? (row.wins / row.total_decided) * 100 : 0;
    }
    return json(rows);
});

// GET /api/analytics/token-efficiency — output tokens per dollar
route("GET", "/api/analytics/token-efficiency", () => {
    const rows = db.prepare(`
        SELECT
            model,
            provider,
            SUM(output_tokens) as output_tokens,
            SUM(total_cost) as total_cost,
            SUM(total_tokens) as total_tokens,
            SUM(input_tokens) as input_tokens,
            CASE WHEN SUM(total_cost) > 0
                THEN SUM(output_tokens) / SUM(total_cost)
                ELSE 0 END as tokens_per_dollar,
            CASE WHEN SUM(total_tokens) > 0
                THEN SUM(output_tokens) * 100.0 / SUM(total_tokens)
                ELSE 0 END as output_ratio
        FROM messages
        WHERE model IS NOT NULL
        GROUP BY model, provider
        ORDER BY tokens_per_dollar DESC
    `).all();
    return json(rows);
});

// GET /api/analytics/session-timeline — sessions over time for timeline view
route("GET", "/api/analytics/session-timeline", () => {
    const limit = 100;
    const rows = db.prepare(`
        SELECT
            id, title, model, provider, status,
            started_at, ended_at, duration_ms,
            total_tokens, total_cost
        FROM sessions
        ORDER BY started_at DESC
        LIMIT ?
    `).all(limit);
    return json(rows);
});

// GET /api/tasks/active — all running tasks with subagent tool-call activity
route("GET", "/api/tasks/active", () => {
    const tasks = db.prepare(`
        SELECT t.*, s.title as session_title, s.model as session_model, s.provider as session_provider
        FROM tasks t
        JOIN sessions s ON s.id = t.session_id
        WHERE t.status = 'running' AND s.status = 'running'
        ORDER BY t.started_at DESC
    `).all();

    for (const task of tasks) {
        // Parse team names from the originating task tool call's args_json
        const taskCall = db.prepare(`
            SELECT args_json FROM tool_calls
            WHERE tool_call_id = ? AND args_json IS NOT NULL
            LIMIT 1
        `).get(task.id);

        task.teams = [];
        if (taskCall?.args_json) {
            try {
                const args = JSON.parse(taskCall.args_json);
                if (Array.isArray(args.tasks)) {
                    task.teams = args.tasks.map((t2, i) => ({
                        name: t2.name || `Agent ${i + 1}`,
                        agent: t2.agent || "task",
                        effort: t2.effort || "med",
                    }));
                }
            } catch {}
        }

        // Recent subagent tool calls for this task (last 50)
        const subCalls = db.prepare(`
            SELECT tool_name, intent, started_at, ended_at, duration_ms, is_subagent
            FROM tool_calls
            WHERE task_id = ? AND is_subagent = 1
            ORDER BY id DESC
            LIMIT 50
        `).all(task.id);

        task.recent_tool_calls = subCalls.reverse();
        task.tool_call_count = subCalls.length;
    }

    return json(tasks);
});

// GET /api/analytics/model-latency — TTFF and duration stats per model
route("GET", "/api/analytics/model-latency", () => {
    const rows = db.prepare(`
        SELECT
            model,
            COUNT(*) as message_count,
            AVG(duration_ms) as avg_duration_ms,
            MAX(duration_ms) as max_duration_ms,
            AVG(ttff_ms) as avg_ttff_ms,
            SUM(CASE WHEN ttff_ms > 0 THEN 1 ELSE 0 END) as ttff_samples,
            SUM(reasoning_tokens) as reasoning_tokens,
            SUM(total_tokens) as total_tokens
        FROM messages
        WHERE model IS NOT NULL AND role = 'assistant'
        GROUP BY model
        ORDER BY avg_duration_ms DESC
    `).all();
    return json(rows);
});

// GET /api/analytics/over-time — sessions per day with cost/tokens/duration
route("GET", "/api/analytics/over-time", () => {
    const rows = db.prepare(`
        SELECT
            DATE(started_at) as date,
            COUNT(*) as session_count,
            SUM(total_tokens) as total_tokens,
            SUM(total_cost) as total_cost,
            AVG(duration_ms) as avg_duration_ms,
            SUM(CASE WHEN status = 'completed' THEN 1 ELSE 0 END) as completed,
            SUM(CASE WHEN status = 'error' THEN 1 ELSE 0 END) as errors,
            SUM(CASE WHEN status = 'running' THEN 1 ELSE 0 END) as running
        FROM sessions
        WHERE started_at IS NOT NULL
        GROUP BY DATE(started_at)
        ORDER BY date ASC
    `).all();
    return json(rows);
});

// GET /api/analytics/model-over-time — model performance trends per day
route("GET", "/api/analytics/model-over-time", () => {
    const rows = db.prepare(`
        SELECT
            DATE(m.timestamp) as date,
            m.model,
            m.provider,
            COUNT(DISTINCT m.session_id) as session_count,
            SUM(m.total_tokens) as total_tokens,
            SUM(m.total_cost) as total_cost,
            AVG(m.duration_ms) as avg_duration_ms,
            SUM(m.input_tokens) as input_tokens,
            SUM(m.output_tokens) as output_tokens,
            SUM(m.reasoning_tokens) as reasoning_tokens,
            SUM(m.cache_read) as cache_read,
            SUM(m.cache_write) as cache_write
        FROM messages m
        WHERE m.model IS NOT NULL AND m.role = 'assistant' AND m.timestamp IS NOT NULL
        GROUP BY DATE(m.timestamp), m.model, m.provider
        ORDER BY date ASC, total_cost DESC
    `).all();
    return json(rows);
});

// GET /api/analytics/tool-sequences — common tool call sequences per session
route("GET", "/api/analytics/tool-sequences", () => {
    // Single ordered pass over all tool calls (covering index
    // idx_tool_calls_sid_id_name), bigrams counted with a Map — O(n) total,
    // vs the old N+1 loop (one query per session + O(n²) array scan).
    // Cached 30s: scans ~1M rows; repeat tab switches must not re-scan.
    const sequences = analyticsCached("tool-sequences", () => {
        // Bounded scan: the LAST 250k tool calls (by rowid). Reading only
        // session_id/id/tool_name means SQLite never touches the large
        // args_json/result_json blob overflow pages; the subquery's PK
        // backward scan stops at the LIMIT, and the outer sort is a temp
        // B-tree over ~250k rows. Bounds the JS bigram pass forever,
        // regardless of trace.db growth. (A session-window bound is a no-op
        // while total sessions < the window.)
        const counts = new Map();
        let prevSession = null;
        let prevTool = null;
        for (const r of db.prepare(`
            SELECT session_id, tool_name FROM (
                SELECT session_id, id, tool_name FROM tool_calls
                ORDER BY id DESC LIMIT 250000
            ) ORDER BY session_id, id
        `).all()) {
            if (r.session_id === prevSession && prevTool !== null) {
                const pair = `${prevTool} → ${r.tool_name}`;
                counts.set(pair, (counts.get(pair) || 0) + 1);
            }
            prevSession = r.session_id;
            prevTool = r.tool_name;
        }
        return [...counts.entries()]
            .map(([pair, count]) => ({ pair, count }))
            .sort((a, b) => b.count - a.count);
    });
    return json(sequences.slice(0, 50));
});

// GET /api/analytics/error-rate — error and retry rates per model
route("GET", "/api/analytics/error-rate", () => {
    const rows = db.prepare(`
        SELECT
            model,
            provider,
            COUNT(*) as total_messages,
            SUM(CASE WHEN role = 'assistant' THEN 1 ELSE 0 END) as assistant_messages,
            COUNT(DISTINCT session_id) as session_count,
            (SELECT COUNT(*) FROM sessions s2
             WHERE s2.model = messages.model AND s2.status = 'error') as error_sessions
        FROM messages
        WHERE model IS NOT NULL
        GROUP BY model, provider
        ORDER BY error_sessions DESC
    `).all();
    for (const row of rows) {
        row.error_rate = row.total_messages > 0
            ? (row.error_sessions / row.session_count * 100)
            : 0;
    }
    return json(rows);
});

// GET /api/runs/:id/compare — run detail with all team sessions for comparison
route("GET", "/api/runs/([^/]+)/compare", (req, url, params) => {
    const id = params[1];
    const run = db.prepare("SELECT * FROM runs WHERE id = ?").get(id);
    if (!run) return notFound(`no run ${id}`);

    // Find all sessions — they might be in different session dirs based on worktree cwd
    // Sessions linked by run_id OR by matching the run ID in their title/cwd
    const sessions = db.prepare(`
        SELECT id, project, title, cwd, model, provider, status,
               total_tokens, total_cost, duration_ms, started_at, ended_at,
               input_tokens, output_tokens, reasoning_tokens
        FROM sessions
        WHERE run_id = ? OR cwd LIKE ?
        ORDER BY started_at
    `).all(id, `%${id}%`);

    // For each session, get tool call counts
    for (const s of sessions) {
        const tc = db.prepare(`
            SELECT tool_name, COUNT(*) as count
            FROM tool_calls WHERE session_id = ?
            GROUP BY tool_name ORDER BY count DESC
        `).all(s.id);
        s.tool_calls = tc;
        s.tool_call_count = tc.reduce((sum, t) => sum + t.count, 0);
    }

    return json({ run, sessions });
});

// ── Static file serving (dashboard) ───────────────────────────────────────────

function serveStatic(pathname) {
    const candidate = resolve(join(DASHBOARD_DIR, pathname === "/" ? "index.html" : pathname));

    // Prevent traversal
    if (!candidate.startsWith(DASHBOARD_DIR) && candidate !== DASHBOARD_DIR) {
        return notFound("not found");
    }

    if (existsSync(candidate) && statSync(candidate).isFile()) {
        const ext = candidate.split(".").pop();
        const types = {
            html: "text/html; charset=utf-8",
            js: "application/javascript; charset=utf-8",
            css: "text/css; charset=utf-8",
            json: "application/json; charset=utf-8",
            svg: "image/svg+xml",
            png: "image/png",
            ico: "image/x-icon",
        };
        const content = readFileSync(candidate);
        return { status: 200, headers: { "content-type": types[ext] || "application/octet-stream" }, body: content };
    }

    // SPA fallback
    const indexPath = join(DASHBOARD_DIR, "index.html");
    if (existsSync(indexPath)) {
        return { status: 200, headers: { "content-type": "text/html; charset=utf-8" }, body: readFileSync(indexPath) };
    }

    return { status: 200, headers: { "content-type": "text/plain" }, body:
        `Bytescape Software Factory API\n\n` +
        `Dashboard not built yet. Run the ingester first:\n` +
        `  node ingester/ingester.js --backfill\n\n` +
        `API endpoints: GET /api/health, /api/sessions, /api/models/usage\n`
    };
}

// ── Request handling ───────────────────────────────────────────────────────────

function readBody(req) {
    return new Promise((resolve) => {
        let data = "";
        req.on("data", c => data += c);
        req.on("end", () => {
            try { resolve(JSON.parse(data || "{}")); }
            catch { resolve({}); }
        });
    });
}

const server = createServer(async (req, res) => {
    const url = new URL(req.url, `http://localhost:${PORT}`);
    const pathname = url.pathname;

    // API routes
    if (pathname.startsWith("/api/")) {
        if (req.method === "POST") {
            console.log(`[api] POST ${pathname}`);
        }
        for (const r of routes) {
            if (r.method !== req.method) continue;
            const match = r.pattern.exec(pathname);
            if (match) {
                try {
                    const result = await r.handler(req, url, match);
                    res.writeHead(result.status, result.headers);
                    res.end(result.body);
                } catch (e) {
                    console.error(`[api] ${req.method} ${pathname}:`, e);
                    res.writeHead(500, { "content-type": "application/json" });
                    res.end(JSON.stringify({ error: e.message }));
                }
                return;
            }
        }
        res.writeHead(404, { "content-type": "application/json" });
        res.end(JSON.stringify({ error: `no route ${pathname}` }));
        return;
    }

    // Non-API routes (e.g. the /preview landing page) — matched before the
    // dashboard static fallback, which would otherwise swallow them.
    for (const r of routes) {
        if (r.method !== req.method) continue;
        const match = r.pattern.exec(pathname);
        if (match) {
            try {
                const result = await r.handler(req, url, match);
                res.writeHead(result.status, result.headers);
                res.end(result.body);
            } catch (e) {
                console.error(`[api] ${req.method} ${pathname}:`, e);
                res.writeHead(500, { "content-type": "application/json" });
                res.end(JSON.stringify({ error: e.message }));
            }
            return;
        }
    }

    // Static files (dashboard)
    const result = serveStatic(pathname);
    res.writeHead(result.status, result.headers);
    res.end(result.body);
});

server.listen(PORT, "127.0.0.1", () => {
    console.log(`[api] server running at http://localhost:${PORT}`);
    console.log(`[api] dashboard: ${existsSync(join(DASHBOARD_DIR, "index.html")) ? "built" : "not built"}`);
    // Boot warm-up: precompute the two heavy analytics views so the first
    // dashboard visit is a cache hit (and the event-loop block happens at
    // boot, before any user click).
    setTimeout(() => {
        try {
            analyticsCached("tool-usage", () => db.prepare(`SELECT tool_name, COUNT(*) as call_count, AVG(duration_ms) as avg_duration_ms, SUM(duration_ms) as total_duration_ms FROM tool_calls GROUP BY tool_name ORDER BY call_count DESC`).all());
            analyticsCached("tool-sequences", () => {
                const counts = new Map();
                let prevSession = null;
                let prevTool = null;
                for (const r of db.prepare(`SELECT session_id, tool_name FROM (SELECT session_id, id, tool_name FROM tool_calls ORDER BY id DESC LIMIT 250000) ORDER BY session_id, id`).all()) {
                    if (r.session_id === prevSession && prevTool !== null) {
                        const pair = `${prevTool} → ${r.tool_name}`;
                        counts.set(pair, (counts.get(pair) || 0) + 1);
                    }
                    prevSession = r.session_id;
                    prevTool = r.tool_name;
                }
                return [...counts.entries()].map(([pair, count]) => ({ pair, count })).sort((a, b) => b.count - a.count);
            });
            console.log("[api] analytics cache warmed at boot");
        } catch (e) {
            console.error("[api] boot analytics warm-up failed:", e);
        }
    }, 500);
});

process.on("SIGINT", () => {
    db.close();
    process.exit(0);
});