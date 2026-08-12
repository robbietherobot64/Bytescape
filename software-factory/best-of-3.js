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
    { letter: "A", model: "xiaomi/mimo-v2.5-pro", provider: "xiaomi", label: "MiMo V2.5 Pro", focus: "Sprint screen: live agent cards, phase tracker, task tracking, running filter, efficiency calc, tool stream no-blink" },
    { letter: "B", model: "xiaomi/mimo-v2.5-pro", provider: "xiaomi", label: "MiMo V2.5 Pro", focus: "Analytics screen: charts, donut fix, bar overflow, model dedup, sub-tabs, stat cards, cost-vs-quality first" },
    { letter: "C", model: "xiaomi/mimo-v2.5-pro", provider: "xiaomi", label: "MiMo V2.5 Pro", focus: "General UX: tab consolidation, BoT Factory rename, running count, session detail, run grouping, View/Pick Winner buttons" },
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

// ── Merge-all mode ────────────────────────────────────────────────────────────
// Merges ALL 3 team branches into the current branch, resolving conflicts by
// preferring the team whose focus area matches the conflicting file region.
// Used for the "same model, different focus" workflow where each team owns a
// distinct area and the results are combined into one final product.

if (mode === "--merge-all") {
    const runId = args[1];
    if (!runId) {
        console.error("Usage: node best-of-3.js --merge-all <run-id>");
        process.exit(1);
    }

    const run = db.prepare("SELECT * FROM runs WHERE id = ?").get(runId);
    if (!run) { console.error(`Run not found: ${runId}`); process.exit(1); }

    console.log(`[runner] Merging ALL teams from ${runId}...`);

    // Merge each team's branch in order. Conflicts are resolved by taking
    // "ours" (the previously merged teams) for non-focus areas — but since
    // each team only touches its own focus area, conflicts should be rare.
    for (const team of TEAMS) {
        const branch = `sandbox/${runId}/team-${team.letter}`;
        console.log(`[runner] Merging Team ${team.letter} (${team.label})...`);
        try {
            runGit(`git merge --no-ff ${branch} -m "Merge Team ${team.letter} (${team.label}) — ${team.focus.split(':')[0]}"`);
            console.log(`[runner]   ✓ merged ${branch}`);
        } catch (e) {
            console.log(`[runner]   ⚠ conflict in Team ${team.letter} merge — resolving by keeping merged state (ours)`);
            try {
                runGit(`git checkout --ours . && git add -A && git commit -m "Merge Team ${team.letter} (conflict resolved: keep ours)"`);
                console.log(`[runner]   ✓ conflict resolved`);
            } catch (e2) {
                console.error(`[runner]   ✗ could not resolve: ${e2.message}`);
            }
        }
    }

    // Record the merged run
    db.prepare(`
        UPDATE runs SET
            winner_session_id = NULL,
            winner_model = 'merged-all',
            winner_reason = 'All teams merged (same-model parallel workflow)',
            status = 'completed',
            ended_at = ?
        WHERE id = ?
    `).run(timestamp(), runId);

    console.log(`[runner] All teams merged into current branch ✓`);
    console.log(`[runner] Run ${runId} marked as merged-all`);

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
    const prompt = `You are Team ${team.letter}, one of 3 teams of the SAME model (MiMo V2.5 Pro) working in parallel.
Each team has a DIFFERENT focus area. Your results will be merged together into the final product,
so do your focus area EXCELLENTLY and do not waste effort on other teams' areas.

YOUR FOCUS AREA: ${team.focus}

TASK: ${brief}

The file to improve is: software-factory/dashboard/index.html
It is a self-contained HTML+JS+CSS dashboard at ~2700 lines. No build step, no external deps.
It currently has 2 nav tabs: Sprint, Analytics.

══════════════════════════════════════════════════════════════════════════════
CONTEXT — KNOWN BUGS ACROSS THE DASHBOARD (fix the ones in YOUR focus area)
══════════════════════════════════════════════════════════════════════════════

SPRINT SCREEN BUGS:
- "Running agents" shows EVERY agent that has previously run, not just currently running
  ones. Filter to status === 'running' ONLY. When no agents are running, show a message
  like "No agents currently running" instead of listing old ones.
- "Efficiency" shows 0% for all agents. Fix the calculation — efficiency should be
  output_tokens / total_tokens * 100, and must use real values from the API.
- Tasks do not update properly: at sprint end several are left unchecked despite agents
  completing all tasks, and tasks are sometimes checked out of order. Fix the task
  tracking to correctly mark tasks complete based on actual tool calls observed.
- Tool calls update every second causing constant blinking. Only update the tool stream
  DOM when the data actually CHANGES — compare new tool calls to the last rendered set
  and skip the DOM update if nothing changed.
- Tasks completed shows "0" for every model — fix the task counting logic
- Model changes section shows the same model name repeated over and over — remove this
  section entirely, OR only show it when a DIFFERENT model was actually added/changed
  (not when the same model is re-used). Never show duplicate model entries.
- Sprint cards should be grouped by run (all 3 teams in a run share a container/box)
- When a run completes, show "View" and "Pick Winner" buttons at the bottom of each
  agent's card. Show session time, start time, and other metadata within the cards.
- When viewing an individual session, the back button should say "Return to Sprint"

ANALYTICS SCREEN BUGS:
- Total errors showing as 0 — check the API and fix the error counting
- Stat card sub-metrics are sloppy and misplaced:
  * "0.24 $/M tok" under Total Sessions — remove this, it belongs nowhere on that card
  * "$0.97/session" under Total Tokens — move this to Total Sessions card
  * "$/tok rising" under Total Cost — move this to its own meaningful location or replace
  * Format consistently: always use $ prefix for dollar amounts
- Bar graphs on "Token Volume by Model" and "Cost by Model": the tallest bar bumps into
  the chart title and the data number on top of bars gets cut off. Add top padding to
  charts and ensure bar value labels never get clipped.
- Pie/donut charts have slices missing — they are 99% or 75% circles instead of full
  circles. Fix the arc math so the donut forms a complete ring with each model as a
  proper proportion of the full 360 degrees.
- Win rate chart glitches into the title and nearly out of its container. Fix the
  layout and sizing.
- Cost vs Quality scatter plot: model names overlap making it unreadable, and the actual
  winner (deepseek) is missing from the graph. This should be the FIRST chart on the
  Analytics screen. Fix the data source and use positioned labels that don't overlap.
- Tool usage patterns: right side of bars bump out when call counts get into 4+ digits.
  Keep bar numbers within the chart bounds.
- "Errors Over Time" Y-axis shows absurd precision (e.g., 0.0000001). Round to integers
  or at most 1 decimal place. If all values are 0, consider hiding the chart.
- Duplicate models from multiple providers (e.g., 3x GLM 5.2). Deduplicate models by
  name — if the same model appears from multiple providers, merge their stats or show
  only the one with the most usage. Do not show 3 entries for the same model name.
- Add navigation/sub-tabs within the Analytics screen so it's not one endless scroll.
  Group into sections like "Overview", "Models", "Costs", "Errors" with clickable tabs
  at the top of the Analytics view.

GENERAL BUGS:
- Top right shows "36 sessions" with a green dot implying 36 active sessions. Fix to
  show the actual RUNNING session count, and use a green dot only when >0 running.
  When 0 running, show a gray/red dot and "0 running" text.
- Rename "Software Factory" to "BoT Factory" in the top left header.

══════════════════════════════════════════════════════════════════════════════

YOU MUST:
1. Read software-factory/dashboard/index.html (1 read call, then START EDITING)
2. Fix ALL bugs in YOUR focus area — do them completely and well
3. Do NOT touch code in other teams' focus areas (they are being handled in parallel)
4. Commit: git add software-factory/dashboard/index.html && git commit -m "fix: ${team.focus.split(':')[0]} by Team ${team.letter}"

DO NOT:
- Read the file more than once — start editing immediately
- Write TODO lists or planning docs — every tool call after the first read should be an edit
- Break the Sprint or Analytics views — all nav buttons must work
- Leave the page in a broken state
- Create functions that reference undefined functions
- Let charts overflow their container bounds

Your focus area is the ONLY thing you will be judged on. Start editing NOW. Do not plan. Edit.`;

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