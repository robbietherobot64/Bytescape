/**
 * Bytescape Software Factory — Ingester
 *
 * Watches ~/.omp/agent/sessions/ for .jsonl files, parses each line,
 * extracts structured events, and writes to SQLite (WAL mode).
 * Tracks byte offsets per file for resume-on-restart.
 *
 * Usage:
 *   node ingester.js                          # watch + ingest, daemon mode
 *   node ingester.js --backfill               # ingest all existing files once, then exit
 *   node ingester.js --db /path/to/trace.db   # custom db path
 *
 * The ingester is the ONLY writer. API server and dashboard read read-only.
 */

import Database from "better-sqlite3";
import { watch, readFileSync, readdirSync, statSync, existsSync, mkdirSync } from "node:fs";
import { join, basename, dirname } from "node:path";
import { homedir } from "node:os";
import { resolve as resolvePath } from "node:path";

// ── Config ───────────────────────────────────────────────────────────────────

const SESSIONS_DIR = process.env.OMP_SESSIONS_DIR ||
    join(homedir(), ".omp", "agent", "sessions");

const DEFAULT_DB = join(dirname(new URL(import.meta.url).pathname), "..", "db", "trace.db");
const DB_PATH = resolveDbPath();
const PROJECT_NAME = "Bytescape"; // extracted from directory name pattern

function resolveDbPath() {
    const args = process.argv;
    const flagIdx = args.indexOf("--db");
    const inline = args.find(a => a.startsWith("--db="));
    const raw = (flagIdx !== -1 ? args[flagIdx + 1] : undefined) ??
        inline?.slice("--db=".length) ??
        process.env.TRACE_DB ??
        DEFAULT_DB;
    return raw;
}

// ── Database setup ────────────────────────────────────────────────────────────

function initDb(path) {
    // Ensure the db directory exists
    const dbDir = dirname(path);
    if (!existsSync(dbDir)) {
        mkdirSync(dbDir, { recursive: true });
    }

    const db = new Database(path);
    db.pragma("journal_mode = WAL");
    db.pragma("synchronous = NORMAL");
    db.pragma("busy_timeout = 5000");

    // Apply schema — schema.sql lives in the db/ directory alongside the db file
    const schemaPath = join(dbDir, "schema.sql");
    const schema = readFileSync(schemaPath, "utf8");
    db.exec(schema);

    return db;
}

const db = initDb(DB_PATH);
console.log(`[ingester] db: ${DB_PATH} [WAL]`);

// ── Prepared statements ───────────────────────────────────────────────────────

const stmts = {
    upsertSession: db.prepare(`
        INSERT INTO sessions (id, project, started_at, status)
        VALUES (@id, @project, @startedAt, 'running')
        ON CONFLICT(id) DO UPDATE SET
            project = @project,
            started_at = COALESCE(sessions.started_at, @startedAt)
    `),

    updateSessionTitle: db.prepare(`
        UPDATE sessions SET title = @title WHERE id = @id
    `),

    updateSessionCwd: db.prepare(`
        UPDATE sessions SET cwd = @cwd WHERE id = @id
    `),

    updateSessionRunId: db.prepare(`
        UPDATE sessions SET run_id = @runId WHERE id = @id
    `),

    updateSessionEnded: db.prepare(`
        UPDATE sessions SET ended_at = @endedAt, status = @status WHERE id = @id
    `),

    updateSessionAggregates: db.prepare(`
        UPDATE sessions SET
            model = @model,
            provider = @provider,
            total_tokens = @totalTokens,
            total_cost = @totalCost,
            input_tokens = @inputTokens,
            output_tokens = @outputTokens,
            cache_read = @cacheRead,
            cache_write = @cacheWrite,
            reasoning_tokens = @reasoningTokens,
            duration_ms = @durationMs
        WHERE id = @id
    `),

    insertTask: db.prepare(`
        INSERT OR REPLACE INTO tasks (id, session_id, label, agent_type, started_at, subagent_count)
        VALUES (@id, @sessionId, @label, @agentType, @startedAt, @subagentCount)
    `),

    updateTaskResult: db.prepare(`
        UPDATE tasks SET
            status = @status,
            ended_at = @endedAt,
            duration_ms = @durationMs,
            output_json = @outputJson,
            model = @model,
            provider = @provider,
            total_tokens = @totalTokens,
            total_cost = @totalCost,
            input_tokens = @inputTokens,
            output_tokens = @outputTokens
        WHERE id = @id
    `),

    insertToolCall: db.prepare(`
        INSERT INTO tool_calls
            (session_id, task_id, tool_call_id, tool_name, intent, args_json, started_at, is_subagent, parent_tool_call_id)
        VALUES
            (@sessionId, @taskId, @toolCallId, @toolName, @intent, @argsJson, @startedAt, @isSubagent, @parentToolCallId)
    `),

    updateToolCallResult: db.prepare(`
        UPDATE tool_calls SET
            result_json = @resultJson,
            ended_at = @endedAt,
            duration_ms = @durationMs
        WHERE tool_call_id = @toolCallId AND session_id = @sessionId
    `),

    insertMessage: db.prepare(`
        INSERT OR REPLACE INTO messages
            (session_id, seq, role, provider, model, content_json,
             input_tokens, output_tokens, cache_read, cache_write,
             reasoning_tokens, total_tokens, total_cost, duration_ms, ttff_ms,
             timestamp, parent_id)
        VALUES
            (@sessionId, @seq, @role, @provider, @model, @contentJson,
             @inputTokens, @outputTokens, @cacheRead, @cacheWrite,
             @reasoningTokens, @totalTokens, @totalCost, @durationMs, @ttffMs,
             @timestamp, @parentId)
    `),

    insertModelChange: db.prepare(`
        INSERT INTO model_changes (session_id, model, is_fallback, timestamp)
        VALUES (@sessionId, @model, @isFallback, @timestamp)
    `),

    getFileOffset: db.prepare(`SELECT byte_offset FROM file_offsets WHERE file_path = ?`),

    setFileOffset: db.prepare(`
        INSERT INTO file_offsets (file_path, byte_offset, line_count, last_modified, last_processed)
        VALUES (@file_path, @byte_offset, @line_count, @last_modified, @last_processed)
        ON CONFLICT(file_path) DO UPDATE SET
            byte_offset = @byte_offset,
            line_count = @line_count,
            last_modified = @last_modified,
            last_processed = @last_processed
    `),

    getSessionAggregates: db.prepare(`
        SELECT
            COALESCE(SUM(total_tokens), 0) as totalTokens,
            COALESCE(SUM(total_cost), 0) as totalCost,
            COALESCE(SUM(input_tokens), 0) as inputTokens,
            COALESCE(SUM(output_tokens), 0) as outputTokens,
            COALESCE(SUM(cache_read), 0) as cacheRead,
            COALESCE(SUM(cache_write), 0) as cacheWrite,
            COALESCE(SUM(reasoning_tokens), 0) as reasoningTokens,
            COALESCE(SUM(duration_ms), 0) as durationMs,
            (SELECT model FROM messages
             WHERE session_id = ? AND model IS NOT NULL AND role = 'assistant'
             ORDER BY seq ASC LIMIT 1) as model,
            (SELECT provider FROM messages
             WHERE session_id = ? AND provider IS NOT NULL AND role = 'assistant'
             ORDER BY seq ASC LIMIT 1) as provider
        FROM messages WHERE session_id = ?
    `),
};

// ── Session ID extraction ───────────────────────────────────────────────────

function extractSessionId(filename) {
    // Pattern: 2026-08-09T22-22-06-918Z_019fe89e-7646-7000-a381-3e496a0a76a7.jsonl
    const match = filename.match(/([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})\.jsonl$/i);
    return match ? match[1] : null;
}

function extractProjectFromDir(dirPath) {
    // OMP stores sessions in directories named "-<ProjectName>"
    const dirName = basename(dirPath);
    if (dirName.startsWith("-")) return dirName.slice(1);
    return dirName;
}

// ── JSONL parsing ─────────────────────────────────────────────────────────────

/**
 * Parse a single JSONL line into structured data and write to DB.
 * @param {object} obj - Parsed JSON line
 * @param {string} sessionId - Session UUID
 * @param {number} seq - Line number in the file
 * @param {object} ctx - Per-file context (tracks tool call IDs, task IDs, etc.)
 */
function processLine(obj, sessionId, seq, ctx) {
    const type = obj.type;

    switch (type) {
        case "title":
            stmts.updateSessionTitle.run({
                id: sessionId,
                title: obj.v || obj.title || null,
            });
            break;

        case "session":
            stmts.upsertSession.run({
                id: sessionId,
                project: PROJECT_NAME,
                startedAt: obj.timestamp || null,
            });
            if (obj.cwd) {
                stmts.updateSessionCwd.run({
                    id: sessionId,
                    cwd: obj.cwd,
                });
                // Extract run_id from worktree path pattern: /tmp/sf-sandbox/<run-id>/team-X
                const runMatch = obj.cwd.match(/\/sf-sandbox\/(run-[a-z0-9-]+)\//);
                if (runMatch) {
                    stmts.updateSessionRunId.run({
                        id: sessionId,
                        runId: runMatch[1],
                    });
                }
            }
            break;
        case "model_change":
            stmts.insertModelChange.run({
                sessionId,
                model: obj.model || null,
                isFallback: obj.resolvedModelIsFallback ? 1 : 0,
                timestamp: obj.timestamp || null,
            });
            break;

        case "message": {
            const msg = obj.message || {};
            const role = msg.role;
            const usage = msg.usage || {};
            const cost = usage.cost || {};

            // Extract content types and tool calls
            const content = msg.content || [];
            let contentJson = null;
            const toolCallsInMessage = [];

            try {
                contentJson = JSON.stringify(content);
            } catch { contentJson = null; }

            for (const item of content) {
                if (!item || typeof item !== "object") continue;

                if (item.type === "toolCall") {
                    const toolCallId = item.id || `${sessionId}:${seq}:${item.name}`;
                    const toolName = item.name || item.toolName || "?";
                    const args = item.arguments || {};
                    const intent = args.i || item.intent || null;

                    // Track task tool calls specially
                    if (toolName === "task") {
                        const tasks = args.tasks || [];
                        const label = args.i || args.context?.substring(0, 200) || null;
                        const agentType = tasks.length > 0 ? tasks[0].agent : "task";

                        stmts.insertTask.run({
                            id: toolCallId,
                            sessionId,
                            label,
                            agentType,
                            startedAt: obj.timestamp || null,
                            subagentCount: tasks.length,
                        });
                    }

                    // Record the tool call
                    let argsJson = null;
                    try { argsJson = JSON.stringify(args); } catch { argsJson = "{}"; }

                    stmts.insertToolCall.run({
                        sessionId,
                        taskId: ctx.currentTaskId || null,
                        toolCallId,
                        toolName,
                        intent,
                        argsJson,
                        startedAt: obj.timestamp || null,
                        isSubagent: ctx.currentTaskId ? 1 : 0,
                        parentToolCallId: ctx.currentTaskId || null,
                    });

                    toolCallsInMessage.push({ id: toolCallId, name: toolName });
                    ctx.pendingToolCalls.set(toolCallId, { name: toolName, sessionId });
                }

                if (item.type === "toolResult") {
                    const tcId = item.toolCallId || item.id;
                    if (tcId) {
                        let resultJson = null;
                        try { resultJson = typeof item.content === "string" ? item.content : JSON.stringify(item.content); } catch {}
                        stmts.updateToolCallResult.run({
                            resultJson: resultJson?.substring(0, 10000) || null,
                            endedAt: obj.timestamp || null,
                            durationMs: item.durationMs || 0,
                            toolCallId: tcId,
                            sessionId,
                        });
                    }
                    ctx.pendingToolCalls.delete(tcId);

                    // If this is a task result, update the task
                    const pending = ctx.pendingTaskResults.get(tcId);
                    if (pending) {
                        const model = msg.model || ctx.lastModel || null;
                        const provider = msg.provider || ctx.lastProvider || null;
                        const tUsage = msg.usage || {};
                        const tCost = tUsage.cost || {};

                        stmts.updateTaskResult.run({
                            id: pending.taskId,
                            status: "completed",
                            endedAt: obj.timestamp || null,
                            durationMs: msg.duration || 0,
                            outputJson: resultJson?.substring(0, 50000) || null,
                            model,
                            provider,
                            totalTokens: tUsage.totalTokens || 0,
                            totalCost: tCost.total || 0,
                            inputTokens: tUsage.input || 0,
                            outputTokens: tUsage.output || 0,
                        });
                        ctx.pendingTaskResults.delete(tcId);
                        ctx.currentTaskId = null;
                    }
                }
            }

            // Insert the message
            stmts.insertMessage.run({
                sessionId,
                seq,
                role,
                provider: msg.provider || null,
                model: msg.model || null,
                contentJson,
                inputTokens: usage.input || 0,
                outputTokens: usage.output || 0,
                cacheRead: usage.cacheRead || 0,
                cacheWrite: usage.cacheWrite || 0,
                reasoningTokens: usage.reasoningTokens || 0,
                totalTokens: usage.totalTokens || 0,
                totalCost: cost.total || 0,
                durationMs: msg.duration || 0,
                ttffMs: msg.ttff || 0,
                timestamp: obj.timestamp || null,
                parentId: obj.parentId || null,
            });

            // Track model/provider for context
            if (msg.model) ctx.lastModel = msg.model;
            if (msg.provider) ctx.lastProvider = msg.provider;

            // Track task tool calls that need result matching
            for (const tc of toolCallsInMessage) {
                if (tc.name === "task") {
                    ctx.pendingTaskResults.set(tc.id, { taskId: tc.id, sessionId });
                    ctx.currentTaskId = tc.id;
                }
            }
            break;
        }

        case "custom": {
            const customType = obj.customType;
            const data = obj.data || {};

            if (customType === "tool_execution_start") {
                // Tool execution timing — the toolCallId maps to the toolCall
                // already inserted from the message content. No update needed here
                // since we capture started_at from the message timestamp.
            } else if (customType === "session_exit") {
                // Session ended — mark it
                const status = data.error ? "error" : "completed";
                stmts.updateSessionEnded.run({
                    id: sessionId,
                    endedAt: obj.timestamp || null,
                    status,
                });
                // Update aggregates from messages
                const aggs = stmts.getSessionAggregates.get(sessionId, sessionId, sessionId);
                if (aggs) {
                    stmts.updateSessionAggregates.run({
                        id: sessionId,
                        model: aggs.model,
                        provider: aggs.provider,
                        totalTokens: aggs.totalTokens,
                        totalCost: aggs.totalCost,
                        inputTokens: aggs.inputTokens,
                        outputTokens: aggs.outputTokens,
                        cacheRead: aggs.cacheRead,
                        cacheWrite: aggs.cacheWrite,
                        reasoningTokens: aggs.reasoningTokens,
                        durationMs: aggs.durationMs,
                    });
                }
            }
            break;
        }
    }
}

// ── File ingestion ────────────────────────────────────────────────────────────

function ingestFile(filePath, projectDir) {
    const filename = basename(filePath);
    const sessionId = extractSessionId(filename);
    if (!sessionId) return 0;

    const project = extractProjectFromDir(projectDir);
    const stat = statSync(filePath);

    // Check resume offset
    const offsetRow = stmts.getFileOffset.get(filePath);
    const startOffset = offsetRow?.byte_offset || 0;

    // If file hasn't grown, skip
    if (startOffset >= stat.size && startOffset > 0) return 0;

    const buffer = readFileSync(filePath, "utf8");
    const lines = buffer.split("\n");

    // If resuming, skip already-processed lines
    const startLine = offsetRow?.line_count || 0;
    const ctx = {
        pendingToolCalls: new Map(),
        pendingTaskResults: new Map(),
        currentTaskId: null,
        lastModel: null,
        lastProvider: null,
    };

    let processed = 0;
    for (let i = startLine; i < lines.length; i++) {
        const line = lines[i];
        if (!line.trim()) continue;
        try {
            const obj = JSON.parse(line);
            processLine(obj, sessionId, i, ctx);
            processed++;
        } catch (e) {
            // Skip malformed lines
            if (i === 0 || processed > 0) {
                console.error(`[ingester] parse error in ${filename}:${i}: ${e.message}`);
            }
        }
    }

    // Update session aggregates after ingestion
    if (processed > 0) {
        const aggs = stmts.getSessionAggregates.get(sessionId, sessionId, sessionId);
        if (aggs && aggs.totalTokens > 0) {
            stmts.updateSessionAggregates.run({
                id: sessionId,
                model: aggs.model,
                provider: aggs.provider,
                totalTokens: aggs.totalTokens,
                totalCost: aggs.totalCost,
                inputTokens: aggs.inputTokens,
                outputTokens: aggs.outputTokens,
                cacheRead: aggs.cacheRead,
                cacheWrite: aggs.cacheWrite,
                reasoningTokens: aggs.reasoningTokens,
                durationMs: aggs.durationMs,
            });
        }
    }

    // Save offset
    stmts.setFileOffset.run({
        file_path: filePath,
        byte_offset: stat.size,
        line_count: lines.length,
        last_modified: stat.mtime.toISOString(),
        last_processed: new Date().toISOString(),
    });

    return processed;
}

function ingestAllProjectDirs() {
    let totalProcessed = 0;

    if (!existsSync(SESSIONS_DIR)) {
        console.error(`[ingester] sessions dir not found: ${SESSIONS_DIR}`);
        return 0;
    }

    const projectDirs = readdirSync(SESSIONS_DIR).filter(name => {
        const full = join(SESSIONS_DIR, name);
        try { return statSync(full).isDirectory(); } catch { return false; }
    });

    for (const projDirName of projectDirs) {
        const projDir = join(SESSIONS_DIR, projDirName);
        const files = readdirSync(projDir).filter(f => f.endsWith(".jsonl"));

        for (const file of files) {
            const filePath = join(projDir, file);
            try {
                const n = ingestFile(filePath, projDir);
                totalProcessed += n;
            } catch (e) {
                console.error(`[ingester] error ingesting ${file}: ${e.message}`);
            }
        }
    }

    return totalProcessed;
}

// ── Main ──────────────────────────────────────────────────────────────────────

const isBackfill = process.argv.includes("--backfill");

if (isBackfill) {
    console.log("[ingester] backfill mode — ingesting all existing files...");
    const count = ingestAllProjectDirs();
    console.log(`[ingester] backfill complete: ${count} lines processed`);
    db.close();
    process.exit(0);
}

// Watch mode
console.log(`[ingester] watching ${SESSIONS_DIR} for changes...`);

// Initial ingest of existing files
const initialCount = ingestAllProjectDirs();
if (initialCount > 0) {
    console.log(`[ingester] initial ingest: ${initialCount} lines processed`);
}

// Set up file watcher
try {
    const watcher = watch(SESSIONS_DIR, { recursive: true }, (event, filename) => {
        if (!filename || !filename.endsWith(".jsonl")) return;

        // Find the full path
        const parts = filename.split("/");
        const projDir = join(SESSIONS_DIR, parts[0] || "");
        const filePath = join(projDir, parts[parts.length - 1] || filename);

        if (!existsSync(filePath)) return;

        // Debounce — OMP may write multiple chunks in quick succession
        clearTimeout(watcher._debounce);
        watcher._debounce = setTimeout(() => {
            try {
                const n = ingestFile(filePath, projDir);
                if (n > 0) {
                    console.log(`[ingester] ${basename(filePath)}: +${n} lines`);
                }
            } catch (e) {
                console.error(`[ingester] watch error: ${e.message}`);
            }
        }, 500);
    });

    console.log("[ingester] file watcher active");
} catch (e) {
    console.error(`[ingester] watch failed (${e.message}), falling back to polling`);

    // Fallback: poll every 2 seconds
    setInterval(() => {
        const count = ingestAllProjectDirs();
        if (count > 0) {
            console.log(`[ingester] poll: ${count} new lines`);
        }
    }, 2000);
}

// Stale session detection — mark sessions as interrupted if no file activity
setInterval(() => {
    const now = Date.now();
    const staleThreshold = 5 * 60 * 1000; // 5 minutes
    const offsets = db.prepare("SELECT file_path, last_modified FROM file_offsets").all();
    for (const off of offsets) {
        const mtime = new Date(off.last_modified).getTime();
        if (now - mtime > staleThreshold) {
            // Extract session ID from filename
            const sessionId = extractSessionId(basename(off.file_path));
            if (!sessionId) continue;
            // Check if still running
            const session = db.prepare("SELECT status FROM sessions WHERE id = ?").get(sessionId);
            if (session && session.status === "running") {
                // Before marking interrupted, check if the JSONL has a session_exit
                // event that wasn't processed (OMP with proc.unref may exit cleanly
                // but the watcher debounce may have missed the final write)
                let hasExit = false;
                try {
                    const lines = readFileSync(off.file_path, "utf8").trim().split("\n");
                    const last50 = lines.slice(-50);
                    for (const line of last50) {
                        try {
                            const obj = JSON.parse(line);
                            if (obj.type === "custom" && obj.customType === "session_exit") {
                                hasExit = true;
                                // Process the exit event properly
                                const status = obj.data?.error ? "error" : "completed";
                                stmts.updateSessionEnded.run({
                                    id: sessionId,
                                    endedAt: obj.timestamp || off.last_modified,
                                    status,
                                });
                                break;
                            }
                        } catch {}
                    }
                } catch {}
                if (hasExit) {
                    console.log(`[ingester] session ${sessionId.slice(0, 8)} completed (found session_exit in file)`);
                    // Update aggregates
                    const aggs = stmts.getSessionAggregates.get(sessionId, sessionId, sessionId);
                    if (aggs) {
                        stmts.updateSessionAggregates.run({
                            id: sessionId,
                            model: aggs.model,
                            provider: aggs.provider,
                            totalTokens: aggs.totalTokens,
                            totalCost: aggs.totalCost,
                            inputTokens: aggs.inputTokens,
                            outputTokens: aggs.outputTokens,
                            cacheRead: aggs.cacheRead,
                            cacheWrite: aggs.cacheWrite,
                            reasoningTokens: aggs.reasoningTokens,
                            durationMs: aggs.durationMs,
                        });
                    }
                    continue;
                }
                // No session_exit found — genuinely stale (killed process)
                stmts.updateSessionEnded.run({
                    id: sessionId,
                    endedAt: off.last_modified,
                    status: "interrupted",
                });
                // Update aggregates one last time
                const aggs = stmts.getSessionAggregates.get(sessionId, sessionId, sessionId);
                if (aggs) {
                    stmts.updateSessionAggregates.run({
                        id: sessionId,
                        model: aggs.model,
                        provider: aggs.provider,
                        totalTokens: aggs.totalTokens,
                        totalCost: aggs.totalCost,
                        inputTokens: aggs.inputTokens,
                        outputTokens: aggs.outputTokens,
                        cacheRead: aggs.cacheRead,
                        cacheWrite: aggs.cacheWrite,
                        reasoningTokens: aggs.reasoningTokens,
                        durationMs: aggs.durationMs,
                    });
                }
                console.log(`[ingester] stale session ${sessionId.slice(0, 8)} marked interrupted`);
            }
        }
    }
}, 30000); // check every 30s

// Graceful shutdown
process.on("SIGINT", () => {
    console.log("\n[ingester] shutting down...");
    db.close();
    process.exit(0);
});

process.on("SIGTERM", () => {
    db.close();
    process.exit(0);
});