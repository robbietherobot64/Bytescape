#!/usr/bin/env node
/**
 * Bytescape Software Factory — Best-of-3 Runner
 *
 * Creates 3 isolated git worktrees, launches a separate OMP process in each
 * with a different model, records the run in the trace store, and serves
 * each team's output on a separate port for comparison.
 *
 * Usage:
 *   node best-of-3.js "Design the profile settings screen"
 *   node best-of-3.js "Refactor auth module" --type build
 *   node best-of-3.js --winner <run-id> <team-letter>   # pick and merge winner
 *   node best-of-3.js --cleanup <run-id>                  # remove worktrees
 *   node best-of-3.js --status                            # show all active runs
 */

import Database from "better-sqlite3";
import { execSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync, appendFileSync } from "node:fs";
import { join, resolve, dirname } from "node:path";
import { randomUUID } from "node:crypto";
import { request as httpRequest } from "node:http";

// Prevent uncaught errors (e.g. preview server EADDRINUSE) from killing the
// parent process and taking down already-spawned agent processes with it.
process.on("uncaughtException", (err) => {
    console.error("[runner] Uncaught error (non-fatal):", err.message);
});

const SCRIPT_DIR = dirname(new URL(import.meta.url).pathname);
const DB_PATH = resolve(SCRIPT_DIR, "db", "trace.db");
const REPO_ROOT = resolve(SCRIPT_DIR, "..");
const WORKTREE_BASE = "/tmp/sf-sandbox";

// ── Teams config ──────────────────────────────────────────────────────────────

const TEAMS = [
    { letter: "A", model: "ollama-cloud/deepseek-v4-flash:0731", provider: "ollama-cloud", label: "DeepSeek V4 Flash 0731" },
    { letter: "B", model: "ollama-cloud/kimi-k2.6",                provider: "ollama-cloud", label: "Kimi K2.6" },
    { letter: "C", model: "xiaomi/mimo-v2.5-pro",               provider: "xiaomi",      label: "MiMo V2.5 Pro" },
];

// ── Arg parsing ───────────────────────────────────────────────────────────────

const args = process.argv.slice(2);
const mode = args[0];

// ── Database ──────────────────────────────────────────────────────────────────

const db = new Database(DB_PATH);
db.pragma("busy_timeout = 5000");

// ── Helpers ───────────────────────────────────────────────────────────────────

function runGit(cmd, opts = {}) {
    return execSync(cmd, { cwd: REPO_ROOT, encoding: "utf8", timeout: 30000, ...opts }).trim();
}

function timestamp() {
    return new Date().toISOString();
}

// ── Status mode ───────────────────────────────────────────────────────────────

if (mode === "--status") {
    const runs = db.prepare("SELECT * FROM runs ORDER BY started_at DESC").all();
    if (runs.length === 0) { console.log("No runs."); process.exit(0); }
    for (const r of runs) {
        console.log(`\n  ${r.id} | ${r.type} | ${r.status} | ${r.brief?.substring(0, 60)}`);
        console.log(`    started: ${r.started_at} | ended: ${r.ended_at || "running"}`);
        if (r.winner_model) console.log(`    winner: ${r.winner_model}`);
        // Check for worktrees
        const wtBase = `${WORKTREE_BASE}/${r.id}`;
        for (const team of TEAMS) {
            const wtPath = `${wtBase}/team-${team.letter}`;
            if (existsSync(wtPath)) {
                console.log(`    Team ${team.letter}: ${wtPath} ✓`);
            }
        }
    }
    process.exit(0);
}

// ── Winner mode ───────────────────────────────────────────────────────────────

if (mode === "--winner") {
    const runId = args[1];
    const teamLetter = args[2]?.toUpperCase();
    const reason = args.slice(3).join(" ") || null;

    if (!runId || !teamLetter) {
        console.error("Usage: node best-of-3.js --winner <run-id> <A|B|C> [reason...]");
        process.exit(1);
    }

    const run = db.prepare("SELECT * FROM runs WHERE id = ?").get(runId);
    if (!run) { console.error(`Run not found: ${runId}`); process.exit(1); }

    const team = TEAMS.find(t => t.letter === teamLetter);
    if (!team) { console.error(`Unknown team: ${teamLetter}`); process.exit(1); }

    const branch = `sandbox/${runId}/team-${teamLetter}`;
    const wtPath = `${WORKTREE_BASE}/${runId}/team-${teamLetter}`;

    console.log(`[runner] Merging Team ${teamLetter} (${team.label}) as winner...`);

    try {
        // Merge the winner's branch into the current branch
        runGit(`git merge --no-ff ${branch} -m "Merge best-of-3 winner: Team ${teamLetter} (${team.label}) — ${run.brief?.substring(0, 80) || runId}"`);
        console.log(`[runner] Merged ${branch} into current branch ✓`);
    } catch (e) {
        console.error(`[runner] Merge failed: ${e.message}`);
        console.error(`[runner] You can merge manually: git merge ${branch}`);
        process.exit(1);
    }

    // Record the winner
    db.prepare(`
        UPDATE runs SET
            winner_session_id = ?,
            winner_model = ?,
            winner_reason = ?,
            status = 'completed',
            ended_at = ?
        WHERE id = ?
    `).run(null, team.model, reason, timestamp(), runId);

    console.log(`[runner] Winner recorded: ${team.model}`);

    // Optionally cleanup
    if (args.includes("--cleanup")) {
        for (const t of TEAMS) {
            const wt = `${WORKTREE_BASE}/${runId}/team-${t.letter}`;
            if (existsSync(wt)) {
                try { runGit(`git worktree remove "${wt}" --force`); } catch {}
            }
        }
        runGit(`rm -rf "${WORKTREE_BASE}/${runId}"`);
        console.log(`[runner] Worktrees cleaned up.`);
    }

    process.exit(0);
}

// ── Cleanup mode ──────────────────────────────────────────────────────────────

if (mode === "--cleanup") {
    const runId = args[1];
    if (!runId) { console.error("Usage: node best-of-3.js --cleanup <run-id>"); process.exit(1); }

    for (const t of TEAMS) {
        const wt = `${WORKTREE_BASE}/${runId}/team-${t.letter}`;
        if (existsSync(wt)) {
            try { runGit(`git worktree remove "${wt}" --force`); } catch {}
        }
    }
    runGit(`rm -rf "${WORKTREE_BASE}/${runId}"`);
    db.prepare("UPDATE runs SET status = 'cancelled', ended_at = ? WHERE id = ?").run(timestamp(), runId);
    console.log(`[runner] Cleaned up run ${runId}`);
    process.exit(0);
}

// ── Dispatch mode ─────────────────────────────────────────────────────────────

const brief = mode;
const typeIdx = args.indexOf("--type");
const runType = typeIdx !== -1 ? args[typeIdx + 1] : "design";

if (!brief || brief.startsWith("--")) {
    console.error("Usage: node best-of-3.js \"<brief>\" [--type design|build|review]");
    console.error("       node best-of-3.js --winner <run-id> <A|B|C> [reason]");
    console.error("       node best-of-3.js --cleanup <run-id>");
    console.error("       node best-of-3.js --status");
    process.exit(1);
}

const runId = `run-${timestamp().slice(0, 10).replace(/-/g, "")}-${randomUUID().slice(0, 6)}`;
const runDir = `${WORKTREE_BASE}/${runId}`;

console.log(`\n🏭 Software Factory — Best-of-3 Sprint`);
console.log(`   Run ID: ${runId}`);
console.log(`   Brief:  ${brief}`);
console.log(`   Type:   ${runType}\n`);

// Create run record
db.prepare(`
    INSERT INTO runs (id, sprint_name, type, brief, status, started_at)
    VALUES (?, ?, ?, ?, 'running', ?)
`).run(runId, `sprint-${runType}`, runType, brief, timestamp());

// Create worktrees and launch OMP processes
mkdirSync(runDir, { recursive: true });

const processes = [];
const previewPorts = { A: 4701, B: 4702, C: 4703 };

for (const team of TEAMS) {
    const branch = `sandbox/${runId}/team-${team.letter}`;
    const wtPath = `${runDir}/team-${team.letter}`;

    console.log(`\n── Team ${team.letter} (${team.label}) ──`);

    // Create worktree
    try {
        runGit(`git worktree add "${wtPath}" -b "${branch}"`);
        console.log(`   worktree: ${wtPath} ✓`);
    } catch (e) {
        console.error(`   worktree FAILED: ${e.message}`);
        continue;
    }

    // Build the prompt
    const prompt = `You are Team ${team.letter}, competing against 2 other AI teams in a best-of-3 sprint.
Your work will be compared side-by-side and a human picks the winner.

TASK: ${brief}

The file to improve is: software-factory/dashboard/index.html
It is a self-contained HTML+JS+CSS dashboard at ~2500 lines. No build step, no external deps.
Currently it has 7 nav tabs: Sessions, Live Agents, Live Stream, Sprint, Analytics, Trends, Best-of-3.
That is TOO MANY tabs. Your job is to CONSOLIDATE them into fewer, richer views.

YOU MUST DO ALL OF THE FOLLOWING:

1. COMBINE Sessions + Live Agents + Live Stream into ONE "Sessions" tab:
   - Show a session list on the left (like current Sessions) with status badges
   - When you click a session, show its detail on the right (like current showSession)
   - Show live streaming messages at the bottom of the detail panel
   - Include a "Live Agents" section at the top showing only running sessions with
     their current activity (what tool they're using, phase, token count)
   - This is the default view when the page loads
   - Poll /api/sessions and /api/sessions/:id/live for live updates
   - Smooth transitions, no jarring full-page re-renders — only update changed elements

2. COMBINE Analytics + Trends into ONE "Analytics" tab:
   - Show stat cards at the top (total sessions, tokens, cost, cost-per-token trends)
   - Time-series charts in the middle (sessions over time, cost over time, model comparison)
   - Model breakdown section (donut charts for token/cost distribution, bar charts for model usage)
   - Keep the heatmap (it's good)
   - Keep tool sequence patterns
   - Fix bar chart alignment: when model names are long, bars should be left-aligned,
     not pushed right by name width. Use a fixed-width label column or truncate names.
   - Fix chart overflow: ensure SVG charts stay within their card boundaries,
     use overflow:hidden or proper viewBox sizing
   - Keep the existing api endpoints (/api/analytics/* and /api/sessions)

3. KEEP the Sprint tab as-is (it already has the live agent monitoring,
   phase tracker, and View Full Session button)

4. KEEP the Best-of-3 tab as-is (the runs comparison view)

5. Update the nav bar: reduce from 7 buttons to 4: Sessions, Sprint, Analytics, Best-of-3
   Delete the loadAgents, loadStream, loadTrends functions and fold their content
   into the new combined functions

6. The switchView function must route to the correct new functions

7. Commit: git add software-factory/dashboard/index.html && git commit -m "feat: combine sessions+agents+stream, analytics+trends by Team ${team.letter}"

DO NOT:
- Read the file more than once — you have ~2500 lines, start editing immediately
- Write TODO lists or planning docs — every tool call after the first read should be an edit
- Make trivial changes (font size, padding, colors) — restructure the actual view functions
- Break existing Sprint or Best-of-3 views
- Leave the page in a broken state — all nav buttons must work and show content
- Create functions that reference undefined functions (like initChartTooltips)
- Let charts overflow their container bounds

The human judge will compare all 4 tabs. The combined Sessions and Analytics tabs are the
primary scoring criteria. Start editing NOW. Do not plan. Edit.`;

    // Launch OMP in the worktree with the team's model
    console.log(`   model: ${team.model}`);
    console.log(`   launching OMP...`);

    const proc = spawn("omp", [
        "--cwd", wtPath,
        "--model", team.model,
        "--mode", "json",
        "--no-prewalk",
        "-p", prompt,
    ], {
        cwd: wtPath,
        detached: true,
        stdio: ["pipe", "pipe", "pipe"],
        env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
    });

    // Close stdin immediately — OMP waits for EOF on piped stdin before starting
    proc.stdin.end();

    // Pipe output to log file (stream, not unref — we need these while alive)
    const logFile = `${wtPath}/.omp-output.log`;
    writeFileSync(logFile, "");
    proc.stdout.on("data", (data) => appendFileSync(logFile, data));
    proc.stderr.on("data", (data) => appendFileSync(logFile, `[stderr] ${data}`));
    proc.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));

    // Allow parent to exit without killing children — OMP writes to its own
    // JSONL session files which the ingester picks up independently.
    proc.unref();

    processes.push({ team, proc, wtPath, branch, logFile });
    console.log(`   PID: ${proc.pid}`);
    console.log(`   log: ${logFile}`);
}

// Summary
console.log(`\n══════════════════════════════════════════════════════════════`);
console.log(`  ${processes.length} teams launched. Run ID: ${runId}`);
console.log(``);
console.log(`  Dashboard:    http://localhost:4600  (Best-of-3 tab)`);
console.log(`  Status:       node best-of-3.js --status`);
console.log(`  Pick winner:  node best-of-3.js --winner ${runId} <A|B|C> [reason]`);
console.log(`  Cleanup:      node best-of-3.js --cleanup ${runId}`);
console.log(`══════════════════════════════════════════════════════════════\n`);

// Launch the comparison preview server
console.log(`  Comparison previews:`);
for (const p of processes) {
    console.log(`    Team ${p.team.letter}: http://localhost:${previewPorts[p.team.letter]}`);
}
console.log();

// Start static preview servers for each worktree
const { createServer } = await import("node:http");
const { existsSync: exists } = await import("node:fs");

for (const p of processes) {
    const port = previewPorts[p.team.letter];
    const dashPath = join(p.wtPath, "software-factory", "dashboard", "index.html");

    const server = createServer((req, res) => {
        // Proxy all /api/* requests to the main API server on port 4600
        if (req.url.startsWith("/api/")) {
            const proxyReq = httpRequest({
                hostname: "127.0.0.1",
                port: 4600,
                path: req.url,
                method: req.method,
                headers: { ...req.headers, host: "localhost:4600" },
            }, (proxyRes) => {
                res.writeHead(proxyRes.statusCode || 502, proxyRes.headers);
                proxyRes.pipe(res);
            });
            proxyReq.on("error", () => {
                res.writeHead(502, { "content-type": "application/json" });
                res.end(JSON.stringify({ error: "API server unavailable" }));
            });
            req.pipe(proxyReq);
            return;
        }
        if (req.url === "/" || req.url === "/index.html") {
            if (exists(dashPath)) {
                res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
                res.end(readFileSync(dashPath));
            } else {
                res.writeHead(404);
                res.end("Dashboard file not found in this worktree");
            }
        } else {
            res.writeHead(404);
            res.end("Not found — previews serve the team's dashboard only");
        }
    });

    server.on("error", (err) => {
        if (err.code === "EADDRINUSE") {
            console.log(`  [preview] Team ${p.team.letter}: port ${port} busy (previous run still holding it) — skipping`);
        } else {
            console.error(`  [preview] Team ${p.team.letter}: server error:`, err.message);
        }
    });
    server.listen(port, "127.0.0.1");
    console.log(`  [preview] Team ${p.team.letter}: http://localhost:${port} (serving ${dashPath})`);
}

console.log(`\n  Preview servers will run until you Ctrl+C or run --cleanup.`);
console.log(`  The ingester (if running in watch mode) will capture all 3 sessions live.\n`);

// Keep alive
process.on("SIGINT", () => {
    console.log("\n[runner] Stopping preview servers...");
    process.exit(0);
});