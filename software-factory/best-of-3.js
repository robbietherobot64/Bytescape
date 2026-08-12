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
 *   node best-of-3.js --feedback <run-id> "<feedback>"  # iterate on a run
 *   node best-of-3.js --winner <run-id> <team-letter>   # pick and merge winner
 *   node best-of-3.js --winner-and-store <run-id> <A|B|C|D> ["feedback"]  # merge + ticket
 *   node best-of-3.js --iterate-ticket <ticket-id>      # kick off from stored ticket
 *   node best-of-3.js --cleanup <run-id>                  # remove worktrees
 *   node best-of-3.js --status                            # show all active runs
 */

import Database from "better-sqlite3";
import { execSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync, appendFileSync, copyFileSync } from "node:fs";
import { join, resolve, dirname } from "node:path";
import { randomUUID } from "node:crypto";
import { request as httpRequest, createServer } from "node:http";
import { setStoryState } from "./plane-sync.js";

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
    { letter: "A", model: "xiaomi/mimo-v2.5-pro",                provider: "xiaomi",      label: "MiMo V2.5 Pro" },
    { letter: "B", model: "ollama-cloud/deepseek-v4-pro",        provider: "ollama-cloud", label: "DeepSeek V4 Pro" },
    { letter: "C", model: "opencode-go/deepseek-v4-flash",      provider: "opencode-go", label: "DeepSeek V4 Flash 0731" },
];

// ── Arg parsing ───────────────────────────────────────────────────────────────

const args = process.argv.slice(2);
const mode = args[0];

// ── Database ──────────────────────────────────────────────────────────────────

const db = new Database(DB_PATH);
db.pragma("busy_timeout = 5000");

// Apply schema (idempotent) so new tables like `feedback` exist even if the
// ingester hasn't restarted since the schema changed.
try {
    db.exec(readFileSync(resolve(SCRIPT_DIR, "db", "schema.sql"), "utf8"));
} catch (e) {
    console.error("[runner] schema apply warning:", e.message);
}

// ── Helpers ───────────────────────────────────────────────────────────────────

function runGit(cmd, opts = {}) {
    return execSync(cmd, { cwd: REPO_ROOT, encoding: "utf8", timeout: 30000, ...opts }).trim();
}

function timestamp() {
    return new Date().toISOString();
}

// Best-effort Plane board sync. Never throws, never blocks the factory: a
// failure logs a SKIPPED line and the run continues. story is the Plane issue
// reference ("BYTES-45", "45", or UUID) stored on the run row's sprint_id.
async function planeSync(story, stateName, context) {
    if (!story) return;
    try {
        const res = await setStoryState(story, stateName);
        if (res.ok) console.log(`[plane] ${context}: ${story} → ${stateName}`);
        else console.log(`[plane] ${context}: SKIPPED — ${res.error || "unknown"} (factory continues)`);
    } catch (e) {
        console.log(`[plane] ${context}: SKIPPED — ${e.message} (factory continues)`);
    }
}

// Resolve a team for a run by letter. Looks up the session that ran in that
// run's worktree (custom --sprint-config sprints with N models, or standard
// 3-team sprints — both have real sessions by the time a winner is picked).
// Falls back to the standard TEAMS config only if no session is found.
function resolveTeamForRun(runId, teamLetter) {
    const session = db.prepare(`
        SELECT model, provider FROM sessions
        WHERE run_id = ? AND (cwd LIKE ? OR cwd LIKE ?)
        ORDER BY started_at LIMIT 1
    `).get(runId, `%/team-${teamLetter}`, `%/team-${teamLetter}/%`);
    if (session) {
        const bare = String(session.model).split("/").pop();
        return { letter: teamLetter, model: session.model, provider: session.provider || "?", label: bare };
    }
    const standard = TEAMS.find(t => t.letter === teamLetter);
    if (standard) return standard;
    return null;
}

// ── Status mode ───────────────────────────────────────────────────────────────

if (mode === "--status") {
    const runs = db.prepare("SELECT * FROM runs ORDER BY started_at DESC").all();
    if (runs.length === 0) { console.log("No runs."); process.exit(0); }
    for (const r of runs) {
        console.log(`\n  ${r.id} | ${r.type} | ${r.status} | ${r.brief?.substring(0, 60)}`);
        console.log(`    started: ${r.started_at} | ended: ${r.ended_at || "running"}`);
        if (r.winner_model) console.log(`    winner: ${r.winner_model}`);
        // Feedback iterations targeting this run
        const fb = db.prepare("SELECT id, iteration_run_id, feedback FROM feedback WHERE run_id = ?").all(r.id);
        for (const f of fb) {
            if (f.iteration_run_id === null) {
                console.log(`    🎫 TICKET #${f.id}: ${f.feedback.substring(0, 60)} (kick off: node best-of-3.js --iterate-ticket ${f.id})`);
            } else {
                console.log(`    🔁 feedback → ${f.iteration_run_id}: ${f.feedback.substring(0, 60)}`);
            }
        }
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
        console.error("Usage: node best-of-3.js --winner <run-id> <A-Z> [reason...]");
        process.exit(1);
    }

    const run = db.prepare("SELECT * FROM runs WHERE id = ?").get(runId);
    if (!run) { console.error(`Run not found: ${runId}`); process.exit(1); }

    const isDraw = teamLetter === "D";
    const team = isDraw ? null : resolveTeamForRun(runId, teamLetter);
    if (!isDraw && !team) { console.error(`Unknown team: ${teamLetter}`); process.exit(1); }

    if (isDraw) {
        console.log(`[runner] Draw — no winner, no merge.`);
    } else {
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
    }

    // Record the outcome ('draw' for no winner)
    db.prepare(`
        UPDATE runs SET
            winner_session_id = ?,
            winner_model = ?,
            winner_reason = ?,
            status = 'completed',
            ended_at = ?
        WHERE id = ?
    `).run(null, isDraw ? "draw" : team.model, reason, timestamp(), runId);

    console.log(`[runner] Outcome recorded: ${isDraw ? "draw" : team.model}`);

    // Sync the linked Plane story to Review after a real merge
    if (!isDraw && run.sprint_id) await planeSync(run.sprint_id, "Review", "winner merge");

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

// ── Winner-and-store mode ─────────────────────────────────────────────────────
// Pick the winner, merge its branch (or draw), record the outcome, and store
// the feedback as an UNITERATED TICKET (feedback row with iteration_run_id
// NULL) for a future --iterate-ticket kick-off. No iteration is launched.
// Feedback is optional — omit it to merge with no ticket.

if (mode === "--winner-and-store") {
    const runId = args[1];
    const teamLetter = args[2]?.toUpperCase();
    const feedback = args.slice(3).join(" ").trim();

    if (!runId || !teamLetter) {
        console.error("Usage: node best-of-3.js --winner-and-store <run-id> <A-Z> [\"feedback\"]");
        process.exit(1);
    }

    const run = db.prepare("SELECT * FROM runs WHERE id = ?").get(runId);
    if (!run) { console.error(`Run not found: ${runId}`); process.exit(1); }

    const isDraw = teamLetter === "D";
    const team = isDraw ? null : resolveTeamForRun(runId, teamLetter);
    if (!isDraw && !team) { console.error(`Unknown team: ${teamLetter}`); process.exit(1); }

    console.log(`\n🏆 BoT Factory — Winner + Merge (no iteration)`);
    console.log(`   Run:      ${runId}`);
    console.log(`   Winner:   ${isDraw ? "No winner (draw)" : `Team ${teamLetter} (${team.label})`}`);
    if (feedback) console.log(`   Feedback: ${feedback.substring(0, 80)}${feedback.length > 80 ? "…" : ""} (→ ticket)`);

    // 1. Merge the winner's branch into main (skipped for a draw)
    if (!isDraw) {
        const branch = `sandbox/${runId}/team-${teamLetter}`;
        try {
            runGit(`git merge --no-ff ${branch} -m "Merge best-of-3 winner: Team ${teamLetter} (${team.label}) — ${run.brief?.substring(0, 80) || runId}"`);
            console.log(`[runner] Merged ${branch} into current branch ✓`);
        } catch (e) {
            console.error(`[runner] Merge failed: ${e.message}`);
            console.error(`[runner] You can merge manually: git merge ${branch}`);
            process.exit(1);
        }
    } else {
        console.log(`[runner] Draw — no branch merged.`);
    }

    // 2. Record the outcome (bare model name so it matches messages.model; 'draw' for no winner)
    const winnerModel = isDraw ? "draw" : team.model.split("/").pop();
    db.prepare(`
        UPDATE runs SET
            winner_session_id = ?,
            winner_model = ?,
            winner_reason = ?,
            status = 'completed',
            ended_at = ?
        WHERE id = ?
    `).run(null, winnerModel, isDraw ? `Draw: ${feedback.substring(0, 120)}` : `Winner + merge: ${feedback.substring(0, 120)}`, timestamp(), runId);

    console.log(`[runner] Outcome recorded: ${winnerModel}`);

    // 3. Store the feedback as an uniterated ticket (feedback row, iteration_run_id NULL)
    if (feedback) {
        db.prepare(`
            INSERT INTO feedback (run_id, iteration_run_id, feedback, created_at)
            VALUES (?, NULL, ?, ?)
        `).run(runId, feedback, timestamp());
        const ticketId = db.prepare("SELECT last_insert_rowid() as id").get().id;
        console.log(`[runner] Feedback stored as ticket #${ticketId}`);
        console.log(`[runner] Kick off later:  node best-of-3.js --iterate-ticket ${ticketId}`);
    } else {
        console.log(`[runner] No feedback — merged without a ticket.`);
    }

    // Sync the linked Plane story to Review after a real merge (draw = no merge, leave state)
    if (!isDraw && run.sprint_id) await planeSync(run.sprint_id, "Review", "winner merge");

    process.exit(0);
}
// ── Merge solo sprint (single-model run) ─────────────────────────────────────
// For custom sprints with ONE model (no competition): merge the single team's
// branch into main and mark the run completed with solo=1. The merge is NOT
// counted as a "win" in analytics (no other teams to beat).

if (mode === "--merge-solo") {
    const runId = args[1];
    if (!runId) {
        console.error("Usage: node best-of-3.js --merge-solo <run-id>");
        process.exit(1);
    }

    const run = db.prepare("SELECT * FROM runs WHERE id = ?").get(runId);
    if (!run) { console.error(`Run not found: ${runId}`); process.exit(1); }
    if (run.status === "completed") { console.error(`Run already completed: ${runId}`); process.exit(1); }

    // Find the run's session(s) — a solo sprint has exactly one team
    const sessions = db.prepare("SELECT * FROM sessions WHERE run_id = ? ORDER BY started_at").all(runId);
    if (sessions.length !== 1) {
        console.error(`Run ${runId} has ${sessions.length} sessions — expected 1 for a solo sprint. Use --winner-and-store for multi-team runs.`);
        process.exit(1);
    }
    const session = sessions[0];
    const letter = session.cwd?.match(/team-([A-Z])/i)?.[1]?.toUpperCase();
    const bareModel = String(session.model || "").split("/").pop() || "unknown";

    const branch = `sandbox/${runId}/team-${letter || "A"}`;
    console.log(`\n🔀 BoT Factory — Merge Solo Sprint`);
    console.log(`   Run:      ${runId}`);
    console.log(`   Team:     ${letter || "A"} (${session.model || bareModel}) — single model, no competition`);

    // 1. Merge the team's branch into main
    try {
        runGit(`git merge --no-ff ${branch} -m "Merge solo sprint: Team ${letter || "A"} (${bareModel}) — ${run.brief?.substring(0, 80) || runId}"`);
        console.log(`[runner] Merged ${branch} into current branch ✓`);
    } catch (e) {
        console.error(`[runner] Merge failed: ${e.message}`);
        console.error(`[runner] You can merge manually: git merge ${branch}`);
        process.exit(1);
    }

    // 2. Record the outcome (bare model name, solo flag — excluded from win analytics)
    db.prepare(`
        UPDATE runs SET
            winner_session_id = ?,
            winner_model = ?,
            winner_reason = ?,
            solo = 1,
            status = 'completed',
            ended_at = ?
        WHERE id = ?
    `).run(session.id, bareModel, `Solo merge (single-model sprint): ${run.brief?.substring(0, 120) || ""}`, timestamp(), runId);

    console.log(`[runner] Solo merge recorded: ${bareModel} (solo=1, excluded from win analytics)`);

    if (run.sprint_id) await planeSync(run.sprint_id, "Review", "solo merge");
    process.exit(0);
}
// Merges ALL team branches into the current branch. In the fusion workflow each
// team produces a FULL implementation of the same task, so wholesale merging is
// only safe where the teams touched disjoint files. Where they overlap, the
// first-merged team wins (keep-ours) — this mode is a coarse fuse, not a
// surgical one. Prefer the winner-pick path for judging full-task results.

if (mode === "--merge-all") {
    const runId = args[1];
    if (!runId) {
        console.error("Usage: node best-of-3.js --merge-all <run-id>");
        process.exit(1);
    }

    const run = db.prepare("SELECT * FROM runs WHERE id = ?").get(runId);
    if (!run) { console.error(`Run not found: ${runId}`); process.exit(1); }

    console.log(`[runner] Merging ALL teams from ${runId}...`);

    // Merge each team's branch in order. In the fusion workflow each team
    // produces a full implementation, so overlapping files will conflict —
    // resolved by keeping the previously merged state (ours).
    for (const team of TEAMS) {
        const branch = `sandbox/${runId}/team-${team.letter}`;
        console.log(`[runner] Merging Team ${team.letter} (${team.label})...`);
        try {
            runGit(`git merge --no-ff ${branch} -m "Merge Team ${team.letter} (${team.label}) — ${team.label}"`);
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

    if (run.sprint_id) await planeSync(run.sprint_id, "Review", "merge-all");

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

// ── Review mode ───────────────────────────────────────────────────────────────
// Phase 3 of the fusion workflow: each team reviews the OTHER 2 teams' diffs
// and writes review notes (errors found, improvements suggested). The notes
// are then used by the fusion merge to decide what to keep.

if (mode === "--review") {
    const runId = args[1];
    if (!runId) {
        console.error("Usage: node best-of-3.js --review <run-id>");
        process.exit(1);
    }

    const runDir = `${WORKTREE_BASE}/${runId}`;
    const reviewDir = `${runDir}/reviews`;
    mkdirSync(reviewDir, { recursive: true });

    console.log(`\n🔍 BoT Factory — Cross-Review Phase`);
    console.log(`   Run ID: ${runId}\n`);

    // Each team reviews the other 2 teams' branches
    const procs = [];
    for (const team of TEAMS) {
        const others = TEAMS.filter(t => t.letter !== team.letter);
        console.log(`── ${team.label} reviewing Teams ${others.map(t => t.letter).join(" & ")}...`);

        const prompt = `You are a code reviewer (${team.label}).
Three teams worked in parallel on software-factory/dashboard/index.html.
Each team implemented the SAME task independently with a different model.
Your team (${team.letter}) implemented its own full version.

The OTHER teams' branches to review:
${others.map(t => `- Team ${t.letter} (${t.label}): branch sandbox/${runId}/team-${t.letter}`).join("\n")}

Your job: review the OTHER teams' work for errors and write your findings to:
reviews/review-${team.letter}.md

For EACH other team, examine their diff:
  git diff main...sandbox/${runId}/team-${t.letter} -- software-factory/dashboard/index.html

Your review MUST include, per team reviewed:
1. CRITICAL ERRORS: broken JS, undefined functions, broken nav, broken views
2. MINOR ISSUES: layout problems, chart overflow, formatting
3. WHAT'S GOOD: things worth keeping in the final merge
4. VERDICT: merge as-is / merge with fixes / reject

Be specific — cite function names and line numbers. Write the review file and STOP.
Do not edit any source files. Do not run tests.`;

        const proc = spawn("omp", [
            "--cwd", runDir,
            "--model", team.model,
            "--mode", "json",
            "--no-prewalk",
            "-p", prompt,
        ], {
            cwd: runDir,
            detached: true,
            stdio: ["pipe", "pipe", "pipe"],
            env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
        });

        proc.stdin.end();
        const logFile = `${reviewDir}/review-${team.letter}.log`;
        writeFileSync(logFile, "");
        proc.stdout.on("data", (d) => appendFileSync(logFile, d));
        proc.stderr.on("data", (d) => appendFileSync(logFile, `[stderr] ${d}`));
        proc.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));
        // NOTE: no proc.unref() — parent stays alive until all reviewers exit
        procs.push({ team, proc, logFile });
        console.log(`   PID: ${proc.pid}`);
    }

    console.log(`\n══════════════════════════════════════════════════════════════`);
    console.log(`  3 reviews being written to ${reviewDir}`);
    console.log(`  When done, fuse with: node best-of-3.js --merge-all ${runId}`);
    console.log(`══════════════════════════════════════════════════════════════\n`);

    // Keep alive until all reviewers exit (do NOT process.exit early)
    let remaining = procs.length;
    for (const p of procs) {
        p.proc.on("exit", () => {
            remaining--;
            if (remaining === 0) {
                console.log(`\n[runner] All 3 reviews written. Run --merge-all ${runId} to fuse.`);
                process.exit(0);
            }
        });
    }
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

// ── Council mode ──────────────────────────────────────────────────────────────
// Phase 1 of the fusion workflow: 3 models each write a design proposal for the
// task, then a fusion agent (the orchestrator model) reads all 3 and writes a
// single fused design.md. The dispatch mode then uses that design doc.

if (mode === "--council") {
    const brief = args[1];
    if (!brief || brief.startsWith("--")) {
        console.error("Usage: node best-of-3.js --council \"<task>\"");
        process.exit(1);
    }

    const runId = `run-${timestamp().slice(0, 10).replace(/-/g, "")}-${randomUUID().slice(0, 6)}`;
    const runDir = `${WORKTREE_BASE}/${runId}`;
    const councilDir = `${runDir}/council`;

    console.log(`\n🏛 BoT Factory — Council Phase`);
    console.log(`   Run ID: ${runId}`);
    console.log(`   Task:   ${brief}\n`);

    // Create run record
    db.prepare(`
        INSERT INTO runs (id, sprint_name, type, brief, status, started_at)
        VALUES (?, ?, 'council', ?, 'running', ?)
    `).run(runId, `council-${runId.slice(-6)}`, brief, timestamp());

    // Create a worktree so OMP has a git repo to work in
    const councilBranch = `sandbox/${runId}/council`;
    try {
        runGit(`git worktree add "${runDir}" -b "${councilBranch}"`);
        console.log(`   worktree: ${runDir} ✓`);
    } catch (e) {
        console.error(`   worktree FAILED: ${e.message}`);
        process.exit(1);
    }
    mkdirSync(councilDir, { recursive: true });

    // Spawn 3 proposal agents — each writes proposal-<letter>.md
    const procs = [];
    for (const team of TEAMS) {
        console.log(`── ${team.label} writing proposal...`);

        const prompt = `You are a design council member (${team.label}).
The task: ${brief}

Your job: write a DESIGN PROPOSAL for how to accomplish this task in the file
software-factory/dashboard/index.html (a self-contained HTML+JS+CSS dashboard).

Write your proposal to: council/proposal-${team.letter}.md

Your proposal MUST include:
1. Your recommended approach for the task (2-4 paragraphs)
2. Specific files/functions to change
3. Your unique perspective — you are ${team.label}, so emphasize what your
   strengths bring to this task
4. Risks and things to watch out for
5. What you think the OTHER teams will miss

Keep it under 150 lines. Write the file and STOP. Do not edit any other files.
Do not run tests. Just write the proposal markdown file.`;

        const proc = spawn("omp", [
            "--cwd", runDir,
            "--model", team.model,
            "--mode", "json",
            "--no-prewalk",
            "-p", prompt,
        ], {
            cwd: runDir,
            detached: true,
            stdio: ["pipe", "pipe", "pipe"],
            env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
        });

        proc.stdin.end();
        const logFile = `${councilDir}/proposal-${team.letter}.log`;
        writeFileSync(logFile, "");
        proc.stdout.on("data", (d) => appendFileSync(logFile, d));
        proc.stderr.on("data", (d) => appendFileSync(logFile, `[stderr] ${d}`));
        proc.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));
        // NOTE: no proc.unref() here — the parent must stay alive until all
        // children finish (the exit-counting block below exits cleanly).
        procs.push({ team, proc, logFile });
        console.log(`   PID: ${proc.pid}`);
    }

    console.log(`\n══════════════════════════════════════════════════════════════`);
    console.log(`  3 proposals being written. Council dir: ${councilDir}`);
    console.log(`  When all 3 finish, run the fusion step:`);
    console.log(`  node best-of-3.js --fuse ${runId}`);
    console.log(`══════════════════════════════════════════════════════════════\n`);

    // Keep the parent alive until all children exit (stdout listeners hold
    // the event loop). Do NOT process.exit — that kills the children before
    // they detach. The parent exits naturally when all 3 finish.
    let remaining = procs.length;
    for (const p of procs) {
        p.proc.on("exit", () => {
            remaining--;
            if (remaining === 0) {
                console.log(`\n[runner] All 3 proposals written. Run --fuse ${runId} to fuse them.`);
                process.exit(0);
            }
        });
    }
}

// ── Fuse mode ─────────────────────────────────────────────────────────────────
// Phase 1b: reads the 3 proposals and spawns a fusion agent (orchestrator model)
// to write the single fused design.md.

if (mode === "--fuse") {
    const runId = args[1];
    if (!runId) {
        console.error("Usage: node best-of-3.js --fuse <run-id>");
        process.exit(1);
    }

    const councilDir = `${WORKTREE_BASE}/${runId}/council`;
    const proposals = ["A", "B", "C"].map(l => `${councilDir}/proposal-${l}.md`);
    const missing = proposals.filter(p => !existsSync(p));
    if (missing.length > 0) {
        console.error(`[runner] Missing proposals: ${missing.join(", ")}`);
        console.error(`[runner] Wait for all 3 council agents to finish first.`);
        process.exit(1);
    }

    console.log(`\n🏛 BoT Factory — Fusion Step`);
    console.log(`   Reading 3 proposals from ${councilDir}...`);

    // Read the proposals to embed in the fusion prompt
    const proposalTexts = ["A", "B", "C"].map(l => {
        const p = `${councilDir}/proposal-${l}.md`;
        return `=== PROPOSAL ${l} (${TEAMS.find(t => t.letter === l).label}) ===\n${readFileSync(p, "utf8")}`;
    }).join("\n\n");

    const run = db.prepare("SELECT brief FROM runs WHERE id = ?").get(runId);
    const brief = run?.brief || "the task";

    const fusionPrompt = `You are the FUSION agent. Three design council members wrote proposals
for this task: ${brief}

Here are their proposals:

${proposalTexts}

Your job: write the FUSED design document to: council/design.md

The fused design MUST:
1. Synthesize the best ideas from all 3 proposals into ONE coherent plan
2. Resolve any conflicts between proposals (state which you chose and why)
3. Assign clear ownership: which team (A/B/C) implements which part
4. Be specific enough that 3 separate agents can work on it in parallel
   without stepping on each other
5. Include a section "FUSION CHECKLIST" listing what each team must verify
   about the OTHER teams' work before merging

Keep it under 200 lines. Write the file and STOP. Do not edit any other files.`;

    const fuseProc = spawn("omp", [
        "--cwd", `${WORKTREE_BASE}/${runId}`,
        "--model", "ollama-cloud/deepseek-v4-flash:0731",
        "--mode", "json",
        "--no-prewalk",
        "-p", fusionPrompt,
    ], {
        cwd: `${WORKTREE_BASE}/${runId}`,
        detached: true,
        stdio: ["pipe", "pipe", "pipe"],
        env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
    });

    fuseProc.stdin.end();
    const logFile = `${councilDir}/fusion.log`;
    writeFileSync(logFile, "");
    fuseProc.stdout.on("data", (d) => appendFileSync(logFile, d));
    fuseProc.stderr.on("data", (d) => appendFileSync(logFile, `[stderr] ${d}`));
    fuseProc.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));
    // NOTE: no fuseProc.unref() — parent stays alive until fusion agent exits

    console.log(`   Fusion agent launched (PID ${fuseProc.pid})`);
    console.log(`   Writes to: ${councilDir}/design.md`);
    console.log(`   When done, dispatch with:`);
    console.log(`   node best-of-3.js --dispatch "${brief}" --design ${runId}`);
    console.log(`\n   (or just: node best-of-3.js "${brief}" --design ${runId})`);

    // Keep alive until the fusion agent exits (do NOT process.exit early)
    fuseProc.on("exit", () => {
        console.log(`\n[runner] Fusion complete. design.md written.`);
        process.exit(0);
    });
}

// ── Shared: launch a feedback iteration run ──────────────────────────────────
// Creates a new run (type 'feedback') chained to prevRunId, records the
// feedback, launches 3 teams in fresh worktrees, and starts preview servers.
// Used by --feedback and --winner-and-iterate. Returns the new run id.

async function launchIteration(prevRunId, feedback, opts = {}) {
    const { noPreviews = false } = opts;
    const prevRun = db.prepare("SELECT * FROM runs WHERE id = ?").get(prevRunId);
    if (!prevRun) { console.error(`Run not found: ${prevRunId}`); process.exit(1); }

    const runId = `run-${timestamp().slice(0, 10).replace(/-/g, "")}-${randomUUID().slice(0, 6)}`;
    const runDir = `${WORKTREE_BASE}/${runId}`;

    console.log(`\n🔁 BoT Factory — Feedback Iteration`);
    console.log(`   Previous run: ${prevRunId} (${prevRun.status}${prevRun.winner_model ? `, winner: ${prevRun.winner_model}` : ""})`);
    console.log(`   New run ID:   ${runId}`);
    console.log(`   Feedback:     ${feedback}\n`);

    // Record the feedback and chain the new run (inherits the Plane story so
    // the board sync keeps tracking this story across iterations)
    const planeStory = prevRun.sprint_id || null;
    db.prepare(`
        INSERT INTO runs (id, sprint_name, type, brief, status, started_at, sprint_id)
        VALUES (?, ?, 'feedback', ?, 'running', ?, ?)
    `).run(runId, `feedback-${runId.slice(-6)}`, feedback, timestamp(), planeStory);

    db.prepare(`
        INSERT INTO feedback (run_id, iteration_run_id, feedback, created_at)
        VALUES (?, ?, ?, ?)
    `).run(prevRunId, runId, feedback, timestamp());

    if (planeStory) await planeSync(planeStory, "In Progress", "iteration launch");

    // Launch the teams — same machinery as dispatch, with the feedback as brief
    // and the previous run's context appended.
    const brief = feedback;
    const runType = "feedback";
    const designDoc = null;
    const iterationContext = `This is iteration on top of run ${prevRunId}.
Previous run brief: ${prevRun.brief || "(none)"}
Previous run winner: ${prevRun.winner_model || "not picked yet"}
The current dashboard on main already includes the merged result of that run.
Your job: apply the user's NEW feedback below to the CURRENT state of the file.`;

    // ── shared launch (same as dispatch) ──
    mkdirSync(runDir, { recursive: true });
    const processes = [];
    const previewPorts = { A: 4701, B: 4702, C: 4703 };

    for (const team of TEAMS) {
        const branch = `sandbox/${runId}/team-${team.letter}`;
        const wtPath = `${runDir}/team-${team.letter}`;

        console.log(`\n── Team ${team.letter} (${team.label}) ──`);

        try {
            runGit(`git worktree add "${wtPath}" -b "${branch}"`);
            console.log(`   worktree: ${wtPath} ✓`);
        } catch (e) {
            console.error(`   worktree FAILED: ${e.message}`);
            continue;
        }

        const prompt = `You are Team ${team.letter} (${team.label}), one of 3 teams working in parallel on the same product.
Each team works on the SAME task independently with a different model. Your results will be compared,
and the best one will be merged into the final product — so do the ENTIRE task excellently and completely.

══════════════════════════════════════════════════════════════════════════════
ITERATION CONTEXT — this is a feedback iteration, not a fresh sprint
══════════════════════════════════════════════════════════════════════════════
${iterationContext}

USER FEEDBACK (this is the task — address it completely):
${feedback}
══════════════════════════════════════════════════════════════════════════════

The file to improve is: software-factory/dashboard/index.html
It is a self-contained HTML+JS+CSS dashboard. No build step, no external deps.
It currently has 2 nav tabs: Sprint, Analytics.

YOU MUST:
1. Read software-factory/dashboard/index.html (1 read call, then START EDITING)
2. Address the USER FEEDBACK above completely and well — this is the ONLY thing you are judged on
3. Commit: git add software-factory/dashboard/index.html && git commit -m "fix: ${team.label} by Team ${team.letter} (feedback iteration)"

DO NOT:
- Read the file more than once — start editing immediately
- Write TODO lists or planning docs — every tool call after the first read should be an edit
- Break the Sprint or Analytics views — all nav buttons must work
- Leave the page in a broken state
- Create functions that reference undefined functions
- Let charts overflow their container bounds

You are judged ONLY on completing the task well. Start editing NOW. Do not plan. Edit.`;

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

        proc.stdin.end();

        const logFile = `${wtPath}/.omp-output.log`;
        writeFileSync(logFile, "");
        proc.stdout.on("data", (data) => appendFileSync(logFile, data));
        proc.stderr.on("data", (data) => appendFileSync(logFile, `[stderr] ${data}`));
        proc.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));

        proc.unref();

        processes.push({ team, proc, wtPath, branch, logFile });
        console.log(`   PID: ${proc.pid}`);
        console.log(`   log: ${logFile}`);
    }

    // Summary + preview servers (same as dispatch)
    console.log(`\n══════════════════════════════════════════════════════════════`);
    console.log(`  ${processes.length} teams launched. Run ID: ${runId}`);
    console.log(``);
    console.log(`  Dashboard:    http://localhost:4600  (Best-of-3 tab)`);
    console.log(`  Status:       node best-of-3.js --status`);
    console.log(`  Pick winner:  node best-of-3.js --winner ${runId} <A|B|C> [reason]`);
    console.log(`  Cleanup:      node best-of-3.js --cleanup ${runId}`);
    console.log(`══════════════════════════════════════════════════════════════\n`);

    if (noPreviews) {
        console.log(`  (preview servers skipped — sf-previews serves the latest run)`);
        console.log(`  The ingester (if running in watch mode) will capture all 3 sessions live.\n`);
        return runId;
    }

    console.log(`  Comparison previews:`);
    for (const p of processes) {
        console.log(`    Team ${p.team.letter}: http://localhost:${previewPorts[p.team.letter]}`);
    }
    console.log();

    for (const p of processes) {
        const port = previewPorts[p.team.letter];
        const dashPath = join(p.wtPath, "software-factory", "dashboard", "index.html");

        const server = createServer((req, res) => {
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
                if (existsSync(dashPath)) {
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

    process.on("SIGINT", () => {
        console.log("\n[runner] Stopping preview servers...");
        process.exit(0);
    });

    return runId;
}

// ── Iterate-ticket mode ───────────────────────────────────────────────────────
// Kick off an iteration from a stored uniterated ticket (feedback row with
// iteration_run_id NULL). Marks the ticket as consumed once the new run is
// launched. This is how "Pick Winner & Merge" tickets get revisited later.

if (mode === "--iterate-ticket") {
    const ticketId = args[1];
    if (!ticketId || !/^\d+$/.test(ticketId)) {
        console.error("Usage: node best-of-3.js --iterate-ticket <ticket-id>");
        process.exit(1);
    }

    const ticket = db.prepare("SELECT * FROM feedback WHERE id = ?").get(Number(ticketId));
    if (!ticket) { console.error(`Ticket not found: ${ticketId}`); process.exit(1); }
    if (ticket.iteration_run_id !== null) {
        console.error(`Ticket ${ticketId} already consumed by run ${ticket.iteration_run_id}`);
        process.exit(1);
    }

    console.log(`\n🔁 BoT Factory — Iterate ticket #${ticketId}`);
    console.log(`   Source run: ${ticket.run_id}`);
    console.log(`   Feedback:   ${ticket.feedback}\n`);

    // Launch the iteration; this also inserts the chained feedback row and
    // returns the new run id.
    const newRunId = await launchIteration(ticket.run_id, ticket.feedback);

    // Mark the ticket consumed
    db.prepare("UPDATE feedback SET iteration_run_id = ? WHERE id = ?").run(newRunId, Number(ticketId));
    console.log(`[runner] Ticket #${ticketId} consumed → iteration ${newRunId}`);
}

// ── Feedback mode ─────────────────────────────────────────────────────────────
// Iteration loop: user gives feedback on a completed run, we launch a NEW run
// (type 'feedback') whose teams iterate on the merged result. The feedback is
// recorded in the feedback table so the loop history is auditable.

if (mode === "--feedback") {
    const prevRunId = args[1];
    const feedback = args.slice(2).join(" ");

    if (!prevRunId || !feedback) {
        console.error("Usage: node best-of-3.js --feedback <run-id> \"<feedback>\"");
        process.exit(1);
    }

    await launchIteration(prevRunId, feedback);
}

// ── Winner-and-iterate mode ──────────────────────────────────────────────────
// One-shot loop: pick the winner (merges its branch into main), record the
// winner, then immediately launch the next iteration with the user's feedback.
// This is what the dashboard's winner picker calls.

if (mode === "--winner-and-iterate") {
    const runId = args[1];
    const teamLetter = args[2]?.toUpperCase();
    const noPreviews = args.includes("--no-previews");
    const feedback = args.slice(3).filter(a => a !== "--no-previews").join(" ");

    if (!runId || !teamLetter || !feedback) {
        console.error("Usage: node best-of-3.js --winner-and-iterate <run-id> <A-Z> \"<feedback>\"");
        process.exit(1);
    }

    const run = db.prepare("SELECT * FROM runs WHERE id = ?").get(runId);
    if (!run) { console.error(`Run not found: ${runId}`); process.exit(1); }

    const isDraw = teamLetter === "D";
    const team = isDraw ? null : resolveTeamForRun(runId, teamLetter);
    if (!isDraw && !team) { console.error(`Unknown team: ${teamLetter}`); process.exit(1); }

    console.log(`\n🏆 BoT Factory — Winner + Iterate`);
    console.log(`   Run:      ${runId}`);
    console.log(`   Winner:   ${isDraw ? "No winner (draw)" : `Team ${teamLetter} (${team.label})`}`);
    console.log(`   Feedback: ${feedback}\n`);

    // 1. Merge the winner's branch into main (skipped for a draw)
    if (!isDraw) {
        const branch = `sandbox/${runId}/team-${teamLetter}`;
        try {
            runGit(`git merge --no-ff ${branch} -m "Merge best-of-3 winner: Team ${teamLetter} (${team.label}) — ${run.brief?.substring(0, 80) || runId}"`);
            console.log(`[runner] Merged ${branch} into current branch ✓`);
        } catch (e) {
            console.error(`[runner] Merge failed: ${e.message}`);
            console.error(`[runner] You can merge manually: git merge ${branch}`);
            process.exit(1);
        }
    } else {
        console.log(`[runner] Draw — no branch merged.`);
    }

    // 2. Record the outcome (bare model name so it matches messages.model; 'draw' for no winner)
    const winnerModel = isDraw ? "draw" : team.model.split("/").pop();
    db.prepare(`
        UPDATE runs SET
            winner_session_id = ?,
            winner_model = ?,
            winner_reason = ?,
            status = 'completed',
            ended_at = ?
        WHERE id = ?
    `).run(null, winnerModel, isDraw ? `Draw: ${feedback.substring(0, 120)}` : `Winner + iterate: ${feedback.substring(0, 120)}`, timestamp(), runId);

    console.log(`[runner] Outcome recorded: ${winnerModel}`);

    // 3. Sync the linked Plane story to Review (the iteration below flips it
    // back to In Progress — the story is being worked again)
    if (!isDraw && run.sprint_id) await planeSync(run.sprint_id, "Review", "winner merge");

    // 4. Launch the next iteration with the feedback
    await launchIteration(runId, feedback, { noPreviews });
}

// ── Sprint-config mode ────────────────────────────────────────────────────────
// Launches a sprint from a config file written by POST /api/sprints:
//   { models: [{ id, label? }], brief: "...", attachments: [{ name, data (b64) }] }
// Supports 1..N models (team letters A..Z), optional attachments copied into
// each worktree under attachments/, and dynamic preview ports (4701+N).

if (mode === "--sprint-config") {
    const configFile = args[1];
    if (!configFile || !existsSync(configFile)) {
        console.error("Usage: node best-of-3.js --sprint-config <config.json>");
        process.exit(1);
    }
    const config = JSON.parse(readFileSync(configFile, "utf8"));
    const modelSpecs = Array.isArray(config.models) ? config.models.filter(m => m && m.id) : [];
    const brief = (config.brief || "").trim();
    const attachments = Array.isArray(config.attachments) ? config.attachments : [];
    const planeStory = (config.plane_story || "").toString().trim() || null;

    if (modelSpecs.length === 0 || !brief) {
        console.error("[runner] config must have models[] and a brief");
        process.exit(1);
    }
    if (modelSpecs.length > 26) {
        console.error("[runner] max 26 teams per sprint (letters A-Z)");
        process.exit(1);
    }
    const badSpec = modelSpecs.find(m => typeof m.id !== "string");
    if (badSpec) {
        console.error(`[runner] model id must be a string, got ${JSON.stringify(badSpec.id)} — refusing to launch`);
        process.exit(1);
    }

    // Build team objects with dynamic letters A..Z
    const LETTERS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    const teams = modelSpecs.map((m, i) => {
        const [provider, modelName] = String(m.id).split("/");
        const label = m.label || modelName || m.id;
        return { letter: LETTERS[i], model: m.id, provider: provider || "opencode-go", label };
    });

    const runId = `run-${timestamp().slice(0, 10).replace(/-/g, "")}-${randomUUID().slice(0, 6)}`;
    const runDir = `${WORKTREE_BASE}/${runId}`;

    console.log(`\n🏭 BoT Factory — Custom Sprint (${teams.length} models)`);
    console.log(`   Run ID: ${runId}`);
    console.log(`   Brief:  ${brief.substring(0, 100)}${brief.length > 100 ? "…" : ""}`);
    console.log(`   Models: ${teams.map(t => `${t.letter}=${t.model}`).join(", ")}`);
    if (attachments.length) console.log(`   Attachments: ${attachments.map(a => a.name).join(", ")}`);

    // Create run record (sprint_id carries the optional Plane story reference)
    db.prepare(`
        INSERT INTO runs (id, sprint_name, type, brief, status, started_at, sprint_id)
        VALUES (?, ?, 'sprint', ?, 'running', ?, ?)
    `).run(runId, `sprint-${teams.length}`, brief, timestamp(), planeStory);

    // Sync the linked Plane story to In Progress (best-effort)
    if (planeStory) await planeSync(planeStory, "In Progress", "sprint launch");

    // Consume attached tickets: link them to this run (same semantics as
    // --iterate-ticket, but batched into the sprint launch).
    const ticketIds = Array.isArray(config.ticket_ids) ? config.ticket_ids.map(Number).filter(n => n > 0) : [];
    if (ticketIds.length) {
        db.prepare(`
            UPDATE feedback SET iteration_run_id = ?
            WHERE iteration_run_id IS NULL AND id IN (${ticketIds.map(() => "?").join(",")})
        `).run(runId, ...ticketIds);
        console.log(`   Tickets consumed: ${ticketIds.join(", ")} → ${runId}`);
    }

    // Write attachments to a shared staging dir, then copy into each worktree
    mkdirSync(runDir, { recursive: true });
    const attachStaging = `${runDir}/_attachments`;
    mkdirSync(attachStaging, { recursive: true });
    for (const a of attachments) {
        writeFileSync(`${attachStaging}/${a.name}`, Buffer.from(a.data, "base64"));
    }

    const processes = [];
    const previewPorts = {};

    for (let i = 0; i < teams.length; i++) {
        const team = teams[i];
        const branch = `sandbox/${runId}/team-${team.letter}`;
        const wtPath = `${runDir}/team-${team.letter}`;

        console.log(`\n── Team ${team.letter} (${team.label}) ──`);

        try {
            runGit(`git worktree add "${wtPath}" -b "${branch}"`);
            console.log(`   worktree: ${wtPath} ✓`);
        } catch (e) {
            console.error(`   worktree FAILED: ${e.message}`);
            continue;
        }

        // Copy attachments into the worktree so agents can read them
        let attachNote = "";
        if (attachments.length) {
            const wtAttach = `${wtPath}/attachments`;
            mkdirSync(wtAttach, { recursive: true });
            for (const a of attachments) {
                copyFileSync(`${attachStaging}/${a.name}`, `${wtAttach}/${a.name}`);
            }
            attachNote = `\n\nAttached files (read them if relevant to the task — they are in the attachments/ folder of your worktree):\n${attachments.map(a => `- attachments/${a.name}`).join("\n")}`;
        }

        const prompt = `You are Team ${team.letter} (${team.label}), one of ${teams.length} teams working in parallel on the same product.
Each team works on the SAME task independently with a different model. Your results will be compared,
and the best one will be merged into the final product — so do the ENTIRE task excellently and completely.

TASK:
${brief}
${attachNote}

The file to improve is: software-factory/dashboard/index.html
It is a self-contained HTML+JS+CSS dashboard. No build step, no external deps.
It currently has 2 nav tabs: Sprint, Analytics. Keep them working.

YOU MUST:
1. Read software-factory/dashboard/index.html (1 read call, then START EDITING)
2. Complete the TASK above completely and well — this is the ONLY thing you are judged on
3. Commit: git add software-factory/dashboard/index.html && git commit -m "sprint: ${team.label} — ${brief.split('\\n')[0].substring(0, 60)}"

DO NOT:
- Read the file more than once — start editing immediately
- Write TODO lists or planning docs — every tool call after the first read should be an edit
- Break the Sprint or Analytics views — all nav buttons must work
- Leave the page in a broken state
- Create functions that reference undefined functions
- Let charts overflow their container bounds

You are judged ONLY on completing the task well. Start editing NOW. Do not plan. Edit.`;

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

        proc.stdin.end();

        const logFile = `${wtPath}/.omp-output.log`;
        writeFileSync(logFile, "");
        proc.stdout.on("data", (data) => appendFileSync(logFile, data));
        proc.stderr.on("data", (data) => appendFileSync(logFile, `[stderr] ${data}`));
        proc.on("exit", (code) => appendFileSync(logFile, `\n[exit code: ${code}]\n`));

        proc.unref();

        processes.push({ team, proc, wtPath, branch, logFile });
        previewPorts[team.letter] = 4701 + i;
        console.log(`   PID: ${proc.pid}`);
        console.log(`   log: ${logFile}`);
    }

    console.log(`\n══════════════════════════════════════════════════════════════`);
    console.log(`  ${processes.length} teams launched. Run ID: ${runId}`);
    console.log(`  Status:       node best-of-3.js --status`);
    console.log(`  Pick winner:  node best-of-3.js --winner ${runId} <A|B|C> [reason]`);
    console.log(`  Cleanup:      node best-of-3.js --cleanup ${runId}`);
    console.log(`══════════════════════════════════════════════════════════════\n`);

    // Inline preview servers (per-team dashboard, latest run per request)
    const { createServer: previewServer } = await import("node:http");
    for (const p of processes) {
        const port = previewPorts[p.team.letter];
        const server = previewServer((req, res) => {
            if (req.url.startsWith("/api/")) {
                const proxyReq = httpRequest(
                    { hostname: "127.0.0.1", port: 4600, path: req.url, method: req.method,
                      headers: { ...req.headers, host: "localhost:4600" } },
                    (proxyRes) => {
                        res.writeHead(proxyRes.statusCode || 502, proxyRes.headers);
                        proxyRes.pipe(res);
                    }
                );
                proxyReq.on("error", () => { res.writeHead(502); res.end("API unavailable"); });
                req.pipe(proxyReq);
                return;
            }
            if (req.url === "/" || req.url === "/index.html") {
                const dashPath = `${p.wtPath}/software-factory/dashboard/index.html`;
                if (existsSync(dashPath)) {
                    res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
                    res.end(readFileSync(dashPath));
                } else {
                    res.writeHead(404);
                    res.end("Dashboard not found for this team");
                }
            } else {
                res.writeHead(404);
                res.end("Not found");
            }
        });
        server.on("error", (err) => {
            if (err.code === "EADDRINUSE") {
                console.log(`  [preview] Team ${p.team.letter}: port ${port} busy — skipping`);
            } else {
                console.error(`  [preview] Team ${p.team.letter}: server error:`, err.message);
            }
        });
        server.listen(port, "127.0.0.1");
        console.log(`  [preview] Team ${p.team.letter}: http://localhost:${port}`);
    }

    process.on("SIGINT", () => process.exit(0));
    process.on("uncaughtException", (err) => { console.error("[runner] non-fatal:", err.message); });
}

// ── Dispatch mode ─────────────────────────────────────────────────────────────
// Only reached for actual briefs — special modes (--council, --fuse, --review,
// --winner, --merge-all, --cleanup, --status) are handled above and must NOT
// fall through here (they keep the parent alive waiting for children).

const SPECIAL_MODES = ["--council", "--fuse", "--review", "--winner", "--winner-and-iterate", "--winner-and-store", "--merge-solo", "--iterate-ticket", "--merge-all", "--cleanup", "--status", "--feedback", "--sprint-config"];
if (SPECIAL_MODES.includes(mode)) {
    // A special mode was handled above but is still running (waiting for
    // children). Keep the process alive — do nothing here.
    process.on("SIGINT", () => process.exit(0));
} else {
    const brief = mode;
    const typeIdx = args.indexOf("--type");
    const runType = typeIdx !== -1 ? args[typeIdx + 1] : "design";
    const designIdx = args.indexOf("--design");
    const designRunId = designIdx !== -1 ? args[designIdx + 1] : null;

    if (!brief || brief.startsWith("--")) {
        console.error("Usage: node best-of-3.js \"<brief>\" [--type design|build|review] [--design <council-run-id>]");
        console.error("       node best-of-3.js --council \"<task>\"");
        console.error("       node best-of-3.js --fuse <council-run-id>");
        console.error("       node best-of-3.js --feedback <run-id> \"<feedback>\"");
        console.error("       node best-of-3.js --winner-and-iterate <run-id> <A|B|C> \"<feedback>\"");
        console.error("       node best-of-3.js --winner-and-store <run-id> <A|B|C|D> [\"feedback\"]");
        console.error("       node best-of-3.js --iterate-ticket <ticket-id>");
        console.error("       node best-of-3.js --winner <run-id> <A|B|C> [reason]");
        console.error("       node best-of-3.js --merge-all <run-id>");
        console.error("       node best-of-3.js --cleanup <run-id>");
        console.error("       node best-of-3.js --status");
        process.exit(1);
    }

// If --design given, load the fused design doc from the council run
let designDoc = null;
if (designRunId) {
    const designPath = `${WORKTREE_BASE}/${designRunId}/council/design.md`;
    if (existsSync(designPath)) {
        designDoc = readFileSync(designPath, "utf8");
        console.log(`   Design doc: ${designPath} (${designDoc.split("\n").length} lines) ✓`);
    } else {
        console.error(`   ⚠ design.md not found at ${designPath}`);
        console.error(`   Run the fusion step first: node best-of-3.js --fuse ${designRunId}`);
        process.exit(1);
    }
}

const runId = `run-${timestamp().slice(0, 10).replace(/-/g, "")}-${randomUUID().slice(0, 6)}`;
const runDir = `${WORKTREE_BASE}/${runId}`;

console.log(`\n🏭 BoT Factory — Best-of-3 Sprint`);
console.log(`   Run ID: ${runId}`);
console.log(`   Brief:  ${brief}`);
console.log(`   Type:   ${runType}${designDoc ? " (council-guided)" : ""}\n`);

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
    const prompt = `You are Team ${team.letter} (${team.label}), one of 3 teams working in parallel on the same product.
Each team works on the SAME task independently with a different model. Your results will be compared,
and the best one will be merged into the final product — so do the ENTIRE task excellently and completely.
${designDoc ? `
══════════════════════════════════════════════════════════════════════════════
COUNCIL DESIGN DOC — read this carefully, it is the shared plan all 3 teams agreed on
══════════════════════════════════════════════════════════════════════════════
${designDoc}
══════════════════════════════════════════════════════════════════════════════
Follow the design doc's plan for the ENTIRE task. The doc is the shared plan — implement it fully.
` : ''}
TASK: ${brief}

The file to improve is: software-factory/dashboard/index.html
It is a self-contained HTML+JS+CSS dashboard at ~2700 lines. No build step, no external deps.
It currently has 2 nav tabs: Sprint, Analytics.

══════════════════════════════════════════════════════════════════════════════
CONTEXT — KNOWN BUGS ACROSS THE DASHBOARD (fix them all — the entire task is yours)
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
2. Fix ALL the bugs above — do them completely and well. The entire task is yours.
3. Commit: git add software-factory/dashboard/index.html && git commit -m "fix: ${team.label} by Team ${team.letter}"

DO NOT:
- Read the file more than once — start editing immediately
- Write TODO lists or planning docs — every tool call after the first read should be an edit
- Break the Sprint or Analytics views — all nav buttons must work
- Leave the page in a broken state
- Create functions that reference undefined functions
- Let charts overflow their container bounds

You are judged ONLY on completing the task well. Start editing NOW. Do not plan. Edit.`;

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
}