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
import { execSync, execFile, spawn } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync, appendFileSync, copyFileSync, readdirSync, cpSync } from "node:fs";
import { join, resolve, dirname, basename } from "node:path";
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

let TEAMS = [
    { letter: "A", model: "xiaomi/mimo-v2.5-pro",              provider: "xiaomi",   label: "MiMo V2.5 Pro" },
    { letter: "B", model: "nvidia/z-ai/glm-5.2",               provider: "nvidia",   label: "GLM 5.2 (Nvidia)" },
    { letter: "C", model: "zai/glm-5.2",                       provider: "zai",      label: "GLM 5.2 (Z.ai)" },
];

// Split a "provider/model" team model string into separate --provider/--model
// flags. OMP resolves a single --model "nvidia/z-ai/glm-5.2" ambiguously when
// the same model id also exists under another provider (e.g. openrouter's
// z-ai/glm-5.2), which hangs resolution. Passing the provider explicitly
// disambiguates. Bare model ids (no "/") pass through unchanged.
function modelArgs(teamModel) {
    const i = teamModel.indexOf("/");
    if (i === -1) return ["--model", teamModel];
    return ["--provider", teamModel.slice(0, i), "--model", teamModel.slice(i + 1)];
}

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

// Team config override — the dashboard's Providers screen persists Team A/B/C
// model assignment here (settings.teams_json). If present, it replaces the
// hardcoded TEAMS above so the runner uses whatever the UI last saved.
try {
    const row = db.prepare("SELECT value FROM settings WHERE key = 'teams_json'").get();
    if (row && row.value) {
        const saved = JSON.parse(row.value);
        if (Array.isArray(saved) && saved.length) {
            const valid = saved.filter(t => t && t.letter && t.model);
            if (valid.length) {
                TEAMS = valid.map(t => ({
                    letter: String(t.letter).slice(0, 1).toUpperCase(),
                    model: String(t.model),
                    provider: String(t.provider || t.model.split("/")[0] || ""),
                    label: String(t.label || t.model.split("/").pop() || t.model),
                }));
                console.log(`[runner] teams override from settings (${TEAMS.map(t => `${t.letter}=${t.model}`).join(", ")})`);
            }
        }
    }
} catch (e) {
    console.error("[runner] teams override warning:", e.message);
}

// ── Helpers ───────────────────────────────────────────────────────────────────

// YOLO mode (settings.yolo = 1): after the synthesis report lands, the fused
// merge is approved automatically and the loop continues to the next sprint —
// no human review gate until the parity checklist is reached.
function yoloEnabled() {
    try {
        const row = db.prepare("SELECT value FROM settings WHERE key = 'yolo'").get();
        return !!row && (row.value === "1" || row.value === "true");
    } catch { return false; }
}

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

// Repo orientation (environment knowledge) attached to app-sprint prompts.
// Loaded once; auto-included for briefs that target the app, skipped for
// dashboard-dogfooding sprints (they already know their single target file).
const ORIENTATION_PATH = resolve(SCRIPT_DIR, "sprint-orientation.md");
let orientationCache = null;
function sprintOrientation() {
    if (orientationCache === null) {
        try { orientationCache = readFileSync(ORIENTATION_PATH, "utf8"); }
        catch { orientationCache = ""; }
    }
    return orientationCache;
}

// ONE team prompt for every launch path (sprint-config, dispatch, iteration).
// The TASK (the brief) is the entire job — no hardcoded file targets, so app
// sprints and dashboard sprints alike get the same correct instructions.
// extraContext carries iteration/council context; attachNote lists attachments.
function buildTeamPrompt({ team, teamsCount = TEAMS.length, brief, attachNote = "", extraContext = "", commitLabel = "sprint", orientation = "auto" }) {
    let orientationText = "";
    if (orientation === "auto") {
        // Product/frontend sprints get the repo orientation; dashboard-dogfooding
        // sprints skip it (their guardrails differ — they MAY edit software-factory/).
        // Same classification as the v1-staging trigger so both stay in step.
        if (isProductFrontendSprint(brief)) orientationText = sprintOrientation();
    } else if (orientation) {
        orientationText = orientation;
    }
    const firstLine = String(brief).split("\n")[0].substring(0, 60) || "task";
    return `You are Team ${team.letter} (${team.label}), one of ${teamsCount} teams working in parallel on the same product.
Each team works on the SAME task independently with a different model. Your results will be compared,
and the best one will be merged into the final product — so do the ENTIRE task excellently and completely.
${extraContext ? `
${extraContext}
` : ''}
TASK:
${brief}
${attachNote}
${orientationText ? `
══════════════════════════════════════════════════════════════════════════════
REPO ORIENTATION — environment knowledge. Read this before coding; the TASK above is what you are judged on.
══════════════════════════════════════════════════════════════════════════════
${orientationText}
══════════════════════════════════════════════════════════════════════════════
` : ''}

YOU MUST:
1. Explore the repository just enough to understand the current state — then START EDITING
2. Complete the TASK above completely and well — this is the ONLY thing you are judged on
3. Verify your work the way the TASK requires (build, tests, or manual checks) and report the results
4. When done, commit your work: git add -A && git commit -m "${commitLabel}: ${team.label} — ${firstLine}"

DO NOT:
- Touch files or directories the TASK explicitly excludes
- Write TODO lists or planning docs — after initial exploration, every tool call should be an edit
- Leave the repository in a broken state
- Invent APIs, endpoints, or files that don't exist — check what's already there first
- Create functions that reference undefined functions

You are judged ONLY on completing the task well. Start editing NOW. Do not plan. Edit.`;
}

// Is this a product/frontend sprint (Profile/Feed/v1) rather than the factory's
// own dogfooding (dashboard/council/tooling)? Shared by the v1-staging trigger
// and the orientation-injection trigger so they never drift apart.
function isProductFrontendSprint(brief) {
    const b = String(brief || "");
    const isDashboard = /dashboard|factory|sprint view|analytics|synthesis|tooling|council/i.test(b);
    const isProductFrontend = /profile|feed|bytescape-frontend|frontend|v1|widget|grid|theme|wall|comment/i.test(b);
    return !isDashboard && isProductFrontend;
}

// Stage the v1 frontend into a worktree as the build base.
//
// The v1 product (`_ref/bytescape-frontend/`) is gitignored, so `git worktree
// add` never materializes it — teams would otherwise edit the empty v2
// scaffold at `bytescape-frontend/`. For app/frontend-targeting sprints we
// replace that scaffold with the real v1 tree so "build on v1" actually works.
// Safe to skip: empty dir replace, nothing in the v2 scaffold is lost.
const V1_FRONTEND = resolve(REPO_ROOT, "_ref", "bytescape-frontend");
function stageV1Frontend(wtPath, brief) {
    // Frontend/product sprints need the v1 base staged (Profile, Feed, and any
    // brief naming the frontend or "v1"). Skip only dashboard/factory/council
    // sprints, whose briefs target the software-factory tooling instead.
    if (!isProductFrontendSprint(brief)) return null;   // not a product/frontend sprint
    if (!existsSync(V1_FRONTEND)) {
        console.warn("   [v1] _ref/bytescape-frontend not found — skipping v1 stage");
        return null;
    }
    const target = join(wtPath, "bytescape-frontend");
    if (existsSync(target)) {
        try { rmSync(target, { recursive: true, force: true }); }
        catch (e) { console.warn(`   [v1] could not clear ${target}: ${e.message}`); }
    }
    try {
        cpSync(V1_FRONTEND, target, { recursive: true });
        // Notify the team which build base they're on.
        writeFileSync(join(target, ".V1_BASE_STAGED"), `v1 frontend staged from _ref/bytescape-frontend — ${new Date().toISOString()}\n`);
        console.log(`   [v1] staged v1 frontend → ${target}`);
        return target;
    } catch (e) {
        console.error(`   [v1] stage failed: ${e.message}`);
        return null;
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

if (mode === "--cancel") {
    const runId = args[1];
    if (!runId) {
        console.error("Usage: node best-of-3.js --cancel <run-id>");
        process.exit(1);
    }

    const run = db.prepare("SELECT * FROM runs WHERE id = ?").get(runId);
    if (!run) { console.error(`Run not found: ${runId}`); process.exit(1); }
    if (run.status === "completed" || run.status === "cancelled") {
        console.error(`Run ${runId} already ${run.status}`);
        process.exit(1);
    }

    const runDir = `${WORKTREE_BASE}/${runId}`;
    console.log(`\n🛑 BoT Factory — Cancel Sprint`);
    console.log(`   Run: ${runId} (${run.status})`);

    // 1. Kill the supervising runner parent (holds the preview servers)
    const metaPath = `${runDir}/.runner.json`;
    if (existsSync(metaPath)) {
        try {
            const meta = JSON.parse(readFileSync(metaPath, "utf8"));
            if (meta.pid && meta.pid !== process.pid) {
                try {
                    process.kill(meta.pid, "SIGKILL");
                    console.log(`   killed runner parent pid ${meta.pid} (preview servers freed)`);
                } catch (e) {
                    console.log(`   runner parent already gone (${e.message})`);
                }
            }
        } catch {}
    } else {
        console.log(`   no .runner.json at ${metaPath} — teams killed by pattern below`);
    }

    // 2. Kill every team process working inside this run's sandbox
    try {
        execSync(`pkill -9 -f "${runDir}"`, { stdio: "ignore" });
        console.log(`   killed team processes under ${runDir}`);
    } catch {
        console.log(`   no team processes matched under ${runDir}`);
    }
    // Give SIGKILL a beat to land before we delete the worktrees
    await new Promise(r => setTimeout(r, 500));

    // 3. Remove worktrees + sandbox dir
    try {
        const wts = execSync(`git worktree list --porcelain`, { cwd: REPO_ROOT, encoding: "utf8" }).split("\n\n");
        for (const wt of wts) {
            const pathMatch = wt.match(/^worktree (.+)$/m);
            if (pathMatch && pathMatch[1].startsWith(runDir)) {
                try {
                    runGit(`git worktree remove "${pathMatch[1]}" --force`);
                    console.log(`   removed worktree ${pathMatch[1]}`);
                } catch (e) {
                    console.log(`   worktree remove failed: ${e.message}`);
                }
            }
        }
    } catch (e) {
        console.log(`   worktree scan failed: ${e.message}`);
    }
    try {
        rmSync(runDir, { recursive: true, force: true });
        console.log(`   removed ${runDir}`);
    } catch {}

    // 4. Mark the run + its running sessions cancelled
    db.prepare(`
        UPDATE runs SET status = 'cancelled', ended_at = ?, winner_reason = 'Cancelled by user'
        WHERE id = ?
    `).run(timestamp(), runId);
    const s = db.prepare(`
        UPDATE sessions SET status = 'cancelled', ended_at = ? WHERE run_id = ? AND status = 'running'
    `).run(timestamp(), runId);
    console.log(`   run + ${s.changes} session(s) marked cancelled`);

    // 5. Revert a linked Plane story to Backlog — the cancelled run never worked it
    if (run.sprint_id) {
        const res = await setStoryState(run.sprint_id, "Backlog");
        console.log(res.ok ? `   plane: ${run.sprint_id} → Backlog` : `   plane SKIPPED: ${res.error} (factory continues)`);
    }

    console.log(`[runner] Sprint ${runId} cancelled.`);
    process.exit(0);
}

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

// ── Synthesis mode ───────────────────────────────────────────────────────────
// Phase 3.5 of the fusion workflow: when all teams finish, the orchestrator
// model (the default role) reviews every implementation — assessing quality,
// running tests in each team's worktree, picking a winner with reasons — and
// emits a FUSION PLAN mapping every changed file to the team whose version to
// keep. The report is stored for the human to approve or edit, then
// --merge-fusion performs the selective merge.

const ORCHESTRATOR_MODEL = "nvidia/z-ai/glm-5.2";

function tail(s, n = 3000) {
    const t = String(s || "");
    return t.length > n ? "…" + t.slice(-n) : t;
}

// Find a test manifest for a team worktree: Cargo.toml/package.json at the
// worktree root or one level down (bytescape-server/, bytescape-frontend/).
// Returns { dir, cmd, timeout } or null when no suite exists.
function findTestManifest(dir) {
    // Root-level manifests win.
    if (existsSync(join(dir, "Cargo.toml"))) return { dir, cmd: "cargo test --no-fail-fast", timeout: 900000 };
    if (existsSync(join(dir, "package.json"))) return { dir, cmd: "npm test", timeout: 300000 };
    // One level down. Prefer the Rust backend (bytescape-server/) — app work
    // lives there — over the frontend scaffold: check all Cargo.toml first,
    // then package.json. Deterministic regardless of readdir order.
    let sub = null;
    try {
        sub = readdirSync(dir, { withFileTypes: true }).filter(d => d.isDirectory() && !d.name.startsWith("."));
    } catch { return null; }
    for (const ent of sub) {
        if (existsSync(join(dir, ent.name, "Cargo.toml"))) return { dir: join(dir, ent.name), cmd: "cargo test --no-fail-fast", timeout: 900000 };
    }
    for (const ent of sub) {
        if (existsSync(join(dir, ent.name, "package.json"))) return { dir: join(dir, ent.name), cmd: "npm test", timeout: 300000 };
    }
    return null;
}

// Deterministic test run per team worktree. Returns { status, summary }:
// pass | fail | timeout | skipped. Runs SEQUENTIALLY across teams (3 parallel
// cargo builds spike memory hard on this box — swap fills and the OOM killer
// can take the orchestrator down mid-review).
function runTestsIn(dir) {
    const manifest = findTestManifest(dir);
    if (!manifest) {
        return Promise.resolve({ status: "skipped", summary: "no Cargo.toml or package.json — no automated test suite detected" });
    }
    const { dir: tdir, cmd, timeout } = manifest;
    return new Promise((resolve) => {
        execFile(cmd.split(" ")[0], cmd.split(" ").slice(1), {
            cwd: tdir, timeout, maxBuffer: 64 * 1024 * 1024, env: { ...process.env, CI: "1" },
        }, (err, stdout, stderr) => {
            const out = tail(`${stdout || ""}\n${stderr || ""}`);
            if (!err) return resolve({ status: "pass", summary: out });
            const timedOut = /ETIMEDOUT|timed out|SIGTERM/i.test(String(err.message));
            resolve({ status: timedOut ? "timeout" : "fail", summary: out || String(err.message) });
        });
    });
}

// Team letter for a session by its worktree cwd ("/tmp/sf-sandbox/<run>/team-A/…")
function teamLetterFromCwd(cwd) {
    const m = String(cwd || "").match(/team-([A-Z])/i);
    return m ? m[1].toUpperCase() : null;
}

// Teams for a run, derived from its sessions (works for any model count —
// sprint-config launches 1..N teams, letters A..Z). Falls back to TEAMS.
function teamsForRun(runId) {
    const sessions = db.prepare("SELECT * FROM sessions WHERE run_id = ? ORDER BY started_at").all(runId);
    const teams = [];
    const seen = new Set();
    sessions.forEach((s, i) => {
        const letter = teamLetterFromCwd(s.cwd) || String.fromCharCode(65 + i);
        if (seen.has(letter)) return;
        seen.add(letter);
        teams.push({ letter, session: s });
    });
    return teams.length > 0 ? teams : TEAMS.map(t => ({ letter: t.letter }));
}

if (mode === "--synthesize") {
    const runId = args[1];
    if (!runId) {
        console.error("Usage: node best-of-3.js --synthesize <run-id>");
        process.exit(1);
    }

    const run = db.prepare("SELECT * FROM runs WHERE id = ?").get(runId);
    if (!run) { console.error(`Run not found: ${runId}`); process.exit(1); }

    db.prepare(`
        INSERT OR IGNORE INTO synthesis (run_id, status, created_at, updated_at)
        VALUES (?, 'running', ?, ?)
    `).run(runId, timestamp(), timestamp());
    db.prepare(`UPDATE synthesis SET status = 'running', updated_at = ? WHERE run_id = ?`).run(timestamp(), runId);

    // Marker for the server's stale-synthesis watchdog: our pid. If this
    // process dies (e.g. a server restart while the review is in flight), the
    // watchdog detects the stale 'running' row and re-spawns a fresh review.
    try {
        const logDir0 = resolve(SCRIPT_DIR, "logs");
        mkdirSync(logDir0, { recursive: true });
        writeFileSync(`${logDir0}/synthesize-${runId}.pid`, String(process.pid));
    } catch {}
    // Graceful death: if we're SIGTERM'd (restart, cleanup), record the failure
    // so the dashboard shows it instead of a permanently stuck 'running'.
    process.on("SIGTERM", () => {
        console.error(`[runner] synthesize ${runId} terminated by signal — marking failed`);
        try {
            db.prepare(`UPDATE synthesis SET status = 'failed', report_json = ?, updated_at = ? WHERE run_id = ?`)
                .run(JSON.stringify({ error: "synthesis terminated by signal" }), timestamp(), runId);
        } catch {}
        process.exit(143);
    });

    console.log(`\n🧬 BoT Factory — Synthesis Review (${runId})`);
    console.log(`   Orchestrator: ${ORCHESTRATOR_MODEL}\n`);

    const sessions = db.prepare("SELECT * FROM sessions WHERE run_id = ? ORDER BY started_at").all(runId);
    if (sessions.length === 0) {
        console.error(`[runner] No sessions for run ${runId} — nothing to assess.`);
        db.prepare(`UPDATE synthesis SET status = 'failed', report_json = ?, updated_at = ? WHERE run_id = ?`)
            .run(JSON.stringify({ error: "no sessions" }), timestamp(), runId);
        process.exit(1);
    }

    // Group sessions by team letter (fallback: session order A, B, C...)
    const teams = teamsForRun(runId);

    const runDir = `${WORKTREE_BASE}/${runId}`;
    mkdirSync(runDir, { recursive: true });

    // 1. Ensure a worktree per team (existing ones are reused; cancelled/cleanup
    //    runs get fresh checkouts of their branches for review).
    const created = [];
    for (const t of teams) {
        const wt = `${runDir}/team-${t.letter}`;
        const branch = `sandbox/${runId}/team-${t.letter}`;
        if (!existsSync(wt)) {
            try {
                runGit(`git worktree add "${wt}" ${branch}`);
                created.push(wt);
                console.log(`   worktree ${branch} → ${wt}`);
            } catch (e) {
                console.error(`   ⚠ could not materialize ${branch}: ${e.message}`);
                t.missing = true;
            }
        }
        t.wt = wt;
    }

    // 1b. Materialize uncommitted work: agents sometimes finish without
    //     committing (team worktrees can hold the full implementation while
    //     the branch tip is empty). The review and the fused merge read git
    //     history, so uncommitted changes would be invisible. Commit them onto
    //     the sandbox branch — never onto main — so the real work is assessed.
    for (const t of teams) {
        if (t.missing || !t.wt) continue;
        try {
            const dirty = runGit(`git -C "${t.wt}" status --porcelain`);
            if (dirty.trim()) {
                const label = (run.sprint_name || runId).replace(/\s+/g, " ");
                runGit(`git -C "${t.wt}" add -A`);
                runGit(`git -C "${t.wt}" commit -m "sprint: ${label} — Team ${t.letter} uncommitted work (auto-committed for synthesis)"`);
                console.log(`   Team ${t.letter}: committed uncommitted work (${dirty.split("\n").length} file(s))`);
            }
        } catch (e) {
            console.log(`   Team ${t.letter}: auto-commit skipped (${e.message})`);
        }
    }

    // 2. Collect git facts + run tests per team (sequential — parallel cargo
    //    builds spike memory and the OOM killer can take the review down).
    const facts = [];
    for (const t of teams.filter(x => !x.missing)) {
        const branch = `sandbox/${runId}/team-${t.letter}`;
        let commits = "", changed = "";
        try { commits = runGit(`git log --oneline HEAD..${branch} --max-count=30`) || "(no commits past HEAD)"; } catch {}
        try { changed = runGit(`git diff --name-status HEAD...${branch}`) || ""; } catch {}
        // A team with zero changes has nothing of its own to validate — skip the
        // test run (avoids cold-building the base project just to see it pass).
        const tests = changed.trim()
            ? await runTestsIn(t.wt)
            : { status: "skipped", summary: "no changes on this team's branch — nothing to test" };
        console.log(`   Team ${t.letter}: tests ${tests.status}`);
        facts.push({ letter: t.letter, session: t.session, wt: t.wt, branch, commits, changed, tests });
    }
    for (const t of teams) {
        if (t.missing) facts.push({ letter: t.letter, session: t.session, wt: null, branch: `sandbox/${runId}/team-${t.letter}`, commits: "(branch missing)", changed: "", tests: { status: "skipped", summary: "worktree could not be materialized" } });
    }

    // 3. Build the orchestrator prompt.
    const brief = run.brief || "(no brief)";
    const teamBlocks = facts.map(t => {
        const s = t.session;
        return `=== TEAM ${t.letter} — ${s.model || "?"} (${s.provider || "?"}) ===
Status: ${s.status} | tokens: ${s.total_tokens ?? 0} | cost: $${(s.total_cost ?? 0).toFixed(4)}
Commits on branch ${t.branch}:
${t.commits}
Changed files (vs launch base):
${t.changed || "(none)"}
TEST RESULTS (run by the factory in the worktree):
${JSON.stringify(t.tests, null, 2)}
WORKTREE (read the code here): ${t.wt}`;
    }).join("\n\n");

    const prompt = `You are the SYNTHESIS ORCHESTRATOR for the Bytescape Software Factory.
Several agent teams independently implemented the SAME sprint task. Your job: review each
implementation IN DEPTH, pick a winner with reasons, and produce a precise FUSION PLAN —
which team's version of every changed file should be kept to create the best overall outcome.

THE TASK (sprint brief):
${brief}

THE IMPLEMENTATIONS:
${teamBlocks}

REVIEW EACH WORKTREE. Judge: code quality and correctness, adherence to the brief,
test outcomes, edge-case handling. Cite specific files in your assessments.

Output STRICT JSON ONLY (no markdown fences, no prose outside the JSON) with this exact shape:
{
  "assessments": [
    {
      "team": "A",
      "model": "…",
      "quality_score": 0-10,
      "tests": "pass|fail|timeout|skipped",
      "test_evidence": "what you verified",
      "strengths": ["…"],
      "weaknesses": ["…"],
      "overall": "2-4 sentence assessment citing files"
    }
  ],
  "winner": { "team": "B", "model": "…", "reasons": ["…"] },
  "synthesis": "narrative — how to combine the best parts of each implementation into the best overall outcome",
  "selections": [
    { "file": "relative/path", "team": "A" },
    { "file": "relative/path", "team": "C" }
  ],
  "remove": [ "relative/path" ]
}

RULES:
- "selections" plus "remove" must account for EVERY changed file from EVERY team: each file is
  either kept (assigned in "selections" to the team whose version should be merged) or deleted
  (listed in "remove" — use this only for genuinely redundant/obsolete files). Do not omit files.
  Do not list unchanged files.
- If a team's work is broken or redundant, assign it no files and remove its files if the merged
  outcome should not contain them.
- "winner" is the team whose implementation is closest to done overall — even if parts of
  others are better (the synthesis/fusion plan captures those).
- Paths are repo-root-relative (e.g. "bytescape-server/src/main.rs").

OUTPUT: write your report as JSON to the file: ${runDir}/synthesis/report.json
Create the directory first (mkdir -p). Write ONLY that file — do not edit anything else.
Do NOT print the JSON to stdout; the factory reads it from the file.`;

    const reportPath = `${runDir}/synthesis/report.json`;
    console.log(`\n   Spawning ${ORCHESTRATOR_MODEL} to review ${facts.length} implementations...`);
    console.log(`   Report target: ${reportPath}`);

    const synthProc = spawn("omp", [
        "--cwd", runDir,
        ...modelArgs(ORCHESTRATOR_MODEL),
        "--no-prewalk",
        "-p", prompt,
    ], {
        cwd: runDir,
        detached: true,
        stdio: ["pipe", "pipe", "pipe"],
        env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
    });
    synthProc.stdin.end();

    const logDir = resolve(SCRIPT_DIR, "logs");
    mkdirSync(logDir, { recursive: true });
    const logFile = `${logDir}/synthesize-${runId}.log`;
    // APPEND (not truncate) — the server pipes our stdout here; truncating at
    // this point would wipe the earlier progress lines.
    appendFileSync(logFile, `\n===== ${timestamp()} — ${ORCHESTRATOR_MODEL} =====\n`);
    let orchOut = "", orchErr = "";
    synthProc.stdout.on("data", (d) => { const s = String(d); orchOut += s; appendFileSync(logFile, s); });
    synthProc.stderr.on("data", (d) => { const s = String(d); orchErr += s; appendFileSync(logFile, `[stderr] ${s}`); });

    // The omp CLI parent can exit 1 ("Failed to parse JSONL") while the actual
    // agent session keeps working as a detached child — so the parent's exit
    // code must NOT be treated as failure. Poll for the report file instead
    // (the orchestrator writes it when done), up to a generous deadline.
    // Also capture output as a fallback: if the model replies with the JSON
    // instead of writing the file, we recover it from the transcript.
    // Big briefs need long reviews — the orchestrator deeply verifies each
    // implementation (this PDS review took ~19 min and hit the old 15-min
    // cap, failing a healthy review). Poll for the report up to a 90-minute
    // hard cap; only a genuinely hung session (no report in 90 min) is a failure.
    const orchDeadline = Date.now() + 90 * 60 * 1000;
    let parentExited = false;
    let parentExitedAt = null;
    synthProc.on("exit", (code) => {
        parentExited = true;
        parentExitedAt = Date.now();
        appendFileSync(logFile, `\n[omp parent exit code: ${code}]\n`);
    });
    let report = null;
    while (Date.now() < orchDeadline) {
        if (existsSync(reportPath)) {
            try {
                const raw = readFileSync(reportPath, "utf8");
                const clean = raw.replace(/```json|```/g, "");
                const first = clean.indexOf("{");
                const last = clean.lastIndexOf("}");
                if (first !== -1 && last > first) {
                    report = JSON.parse(clean.slice(first, last + 1));
                    break;
                }
            } catch (e) {
                appendFileSync(logFile, `[runner] report file present but unparseable: ${e.message}\n`);
            }
        }
        // The omp CLI parent can exit 1 ("Failed to parse JSONL") while the
        // detached agent session keeps working — keep polling a grace window
        // after the parent exits, then fall through to transcript recovery.
        if (parentExitedAt && Date.now() - parentExitedAt > 10 * 60 * 1000) break;
        await new Promise((r) => setTimeout(r, 2000));
    }

    // 4. Fallback: the model may have replied with the JSON instead of writing
    //    the file (observed). Recover it from the captured transcript.
    if (!report) {
        const transcript = orchOut + "\n" + orchErr;
        const clean = transcript.replace(/```json|```/g, "");
        const first = clean.indexOf("{");
        const last = clean.lastIndexOf("}");
        if (first !== -1 && last > first) {
            try {
                const cand = JSON.parse(clean.slice(first, last + 1));
                if (cand && Array.isArray(cand.assessments) && cand.winner) {
                    report = cand;
                    try { writeFileSync(reportPath, JSON.stringify(cand, null, 2)); } catch {}
                    appendFileSync(logFile, `[runner] recovered report from orchestrator output\n`);
                }
            } catch {}
        }
    }
    appendFileSync(logFile, parentExited ? `\n[orchestrator wait ended: ${report ? "report ready" : "NO REPORT"}(parent exited ${synthProc.exitCode})]\n` : `\n[orchestrator wait ended: ${report ? "report ready" : "NO REPORT"}(parent still alive)\n]`);

    // 4b. Read the report file (deterministic — no stdout parsing).
    if (existsSync(reportPath)) {
        const raw = readFileSync(reportPath, "utf8");
        const clean = raw.replace(/```json|```/g, "");
        const first = clean.indexOf("{");
        const last = clean.lastIndexOf("}");
        if (first !== -1 && last > first) {
            try { report = JSON.parse(clean.slice(first, last + 1)); } catch (e) {
                console.error(`[runner] JSON parse failed: ${e.message}`);
            }
        }
    } else {
        console.error(`[runner] Orchestrator did not write ${reportPath}`);
    }
    if (!report) {
        report = { error: "report could not be parsed", raw: tail(readFileSync(logFile, "utf8"), 8000) };
        db.prepare(`UPDATE synthesis SET status = 'failed', report_json = ?, updated_at = ? WHERE run_id = ?`)
            .run(JSON.stringify(report), timestamp(), runId);
        console.error(`[runner] Synthesis FAILED — raw output in ${logFile}`);
        process.exit(1);
    }

    db.prepare(`
        UPDATE synthesis SET status = 'awaiting_approval', report_json = ?, updated_at = ?
        WHERE run_id = ?
    `).run(JSON.stringify(report), timestamp(), runId);

    // Clean up worktrees we created for review only (real run worktrees stay for merge)
    for (const wt of created) {
        try { runGit(`git worktree remove "${wt}" --force`); console.log(`   removed review worktree ${wt}`); } catch {}
    }

    console.log(`\n🧬 Synthesis complete — report stored, awaiting approval.`);
    console.log(`   winner: ${report.winner?.team || "?"} (${report.winner?.model || "?"})`);
    console.log(`   selections: ${(report.selections || []).length} files mapped`);

    // YOLO mode: skip the human approval gate — spawn the fused merge with
    // auto-launch so the loop continues straight into the next sprint.
    if (yoloEnabled()) {
        appendFileSync(logFile, `[runner] YOLO mode ON — auto-approving fused merge\n`);
        console.log(`⚡ YOLO mode — auto-approving fused merge (loop continues to next sprint)`);
        const child = spawn(process.execPath, [resolve(SCRIPT_DIR, "best-of-3.js"), "--merge-fusion", runId, "--auto-launch"], {
            cwd: SCRIPT_DIR,
            detached: true,
            stdio: ["ignore", "pipe", "pipe"],
            env: { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" },
        });
        child.stdout.on("data", d => appendFileSync(logFile, d));
        child.stderr.on("data", d => appendFileSync(logFile, `[stderr] ${d}`));
        child.on("exit", (code) => appendFileSync(logFile, `\n[auto-merge exit code: ${code}]\n`));
        child.unref();
    }
    process.exit(0);
}

// ── Merge-fusion mode ─────────────────────────────────────────────────────────
// Approved synthesis merge: takes the FUSION PLAN (the report's selections, or
// the human's edited selections) and materializes the merged implementation on
// the current branch — file-by-file from the owning team's branch. No merge
// conflicts by construction (each file has exactly one owner).

if (mode === "--merge-fusion") {
    const runId = args[1];
    if (!runId) {
        console.error("Usage: node best-of-3.js --merge-fusion <run-id> [--selections <file.json>]");
        process.exit(1);
    }
    const selIdx = args.indexOf("--selections");
    const selFile = selIdx !== -1 ? args[selIdx + 1] : null;
    const autoLaunch = args.includes("--auto-launch");

    const run = db.prepare("SELECT * FROM runs WHERE id = ?").get(runId);
    if (!run) { console.error(`Run not found: ${runId}`); process.exit(1); }
    const synth = db.prepare("SELECT * FROM synthesis WHERE run_id = ?").get(runId);
    if (!synth || !["awaiting_approval", "merging"].includes(synth.status)) {
        console.error(`[runner] No synthesis awaiting approval for ${runId} (status: ${synth?.status || "none"})`);
        process.exit(1);
    }

    let report = null;
    try { report = JSON.parse(synth.report_json || "null"); } catch {}
    let selections = null;
    if (selFile) {
        try { selections = JSON.parse(readFileSync(selFile, "utf8")); }
        catch (e) { console.error(`[runner] Could not read selections file ${selFile}: ${e.message}`); process.exit(1); }
    } else {
        selections = report?.selections || [];
    }
    if (!Array.isArray(selections) || selections.length === 0) {
        console.error(`[runner] No selections to merge — approve a report first.`);
        process.exit(1);
    }

    console.log(`\n🧬 BoT Factory — Fused Merge (${runId})`);
    console.log(`   ${selections.length} file selections from ${new Set(selections.map(s => s.team).filter(t => t !== "__remove__")).size} team(s)`);

    // Coverage enforcement: every changed file across all teams must be either
    // selected or removed. Uncovered files default to their owning team (the
    // team that changed them) so no work is silently dropped.
    const runTeams = teamsForRun(runId);
    const ownerByFile = new Map();
    for (const t of runTeams) {
        try {
            for (const line of runGit(`git diff --name-status HEAD...sandbox/${runId}/team-${t.letter}`).split("\n")) {
                const parts = line.split("\t");
                if (parts.length >= 2 && parts[0] !== "D") ownerByFile.set(parts[1].trim(), t.letter);
            }
        } catch {}
    }
    const covered = new Set(selections.map(s => s.file));
    const missing = [...ownerByFile.keys()].filter(f => !covered.has(f));
    for (const f of missing) {
        const owner = ownerByFile.get(f);
        if (owner) {
            console.log(`   ⚠ ${f} not in selections — defaulting to owner Team ${owner}`);
            selections.push({ file: f, team: owner });
        } else {
            console.log(`   ⚠ ${f} not in selections and has no owner — skipping`);
        }
    }

    // Report-level removals apply only when using the report's selections.
    // Removal is AUTHORITATIVE: a file the orchestrator explicitly rejected
    // must not survive via coverage-defaulting to its owning team (the
    // coverage pass above may have already pushed it into selections).
    const apply = [...selections];
    if (!selFile) {
        for (const f of report?.remove || []) {
            const existing = apply.findIndex(s => s.file === f);
            if (existing !== -1) apply.splice(existing, 1);
            apply.push({ file: f, team: "__remove__" });
        }
    }

    // Apply the selections: checkout each file from its owning team's branch
    // (or delete it for "__remove__").
    let staged = 0, removed = 0;
    for (const sel of apply) {
        const file = sel.file;
        if (sel.team === "__remove__") {
            try {
                runGit(`git rm -f --ignore-unmatch "${file}"`);
                removed++;
                console.log(`   🗑 ${file} removed`);
            } catch (e) {
                console.error(`   ✗ ${file} remove failed: ${e.message}`);
            }
            continue;
        }
        const branch = `sandbox/${runId}/team-${sel.team}`;
        const exists = (() => { try { runGit(`git cat-file -e ${branch}:${file}`); return true; } catch { return false; } })();
        try {
            if (exists) {
                runGit(`git checkout ${branch} -- "${file}"`);
                staged++;
            } else {
                // The chosen team never touched this file. Keep the current
                // version (do NOT delete — removal is explicit via __remove__)
                // and warn so the user can correct the selection.
                console.log(`   ⚠ ${file} not on team ${sel.team}'s branch — keeping current version (use 🗑 Delete to remove)`);
            }
        } catch (e) {
            console.error(`   ✗ ${file} ← team ${sel.team}: ${e.message}`);
        }
    }
    console.log(`   staged ${staged} file(s), removed ${removed} file(s)`);

    // Capture the pre-merge HEAD BEFORE committing: the merged-preview diff
    // base (changedBase prefers it over the HEAD^ fallback). Must be captured
    // before the commit lands or the diff collapses to the correction delta.
    const baseCommit = runGit(`git rev-parse HEAD`);
    const statusOut = runGit(`git status --porcelain`);
    if (!statusOut.trim()) {
        console.log(`   nothing changed — the merged state already matches the selections.`);
    } else {
        const label = (run.sprint_name || runId).replace(/\s+/g, " ");
        const firstLine = String(run.brief || "").split("\n")[0].substring(0, 60) || "fused merge";
        // Stage EXACTLY the selection targets — the current working tree may hold
        // unrelated uncommitted changes and `git add -A` would sweep them in.
        for (const f of apply.map(s => s.file)) {
            try { runGit(`git add -- "${f}"`); } catch {}
        }
        // Guard: the index must contain ONLY selection targets. Unrelated staged
        // changes (user work-in-progress) abort the merge instead of being swept
        // into the sprint merge commit.
        const stagedFiles = runGit(`git diff --cached --name-only`).split("\n").filter(Boolean);
        const allowed = new Set(apply.map(s => s.file));
        const extras = stagedFiles.filter(f => !allowed.has(f));
        if (extras.length > 0) {
            console.error(`[runner] Refusing to commit — index contains ${extras.length} file(s) outside the selections:`);
            console.error(`   ${extras.slice(0, 20).join(", ")}`);
            console.error(`   Unstage them (git restore --staged) or commit them separately, then re-run --merge-fusion.`);
            process.exit(1);
        }
        runGit(`git commit -m "sprint: ${label} — ${firstLine} (fused merge, synthesis ${runId})"`);
        console.log(`   ✓ committed fused merge`);
    }
    const commit = runGit(`git rev-parse HEAD`);

    // Record outcome: winner model comes from the report (real model for analytics).
    const winnerTeam = report?.winner?.team || null;
    const sessions = db.prepare("SELECT * FROM sessions WHERE run_id = ?").all(runId);
    const winSess = sessions.find(s => teamLetterFromCwd(s.cwd) === winnerTeam);
    db.prepare(`
        UPDATE runs SET
            winner_session_id = ?, winner_model = ?, winner_reason = ?,
            status = 'completed', ended_at = ?
        WHERE id = ?
    `).run(
        winSess?.id || null,
        winSess?.model || (winnerTeam ? "fusion" : "fusion"),
        `Fused merge per synthesis report${winnerTeam ? ` — winner ${winnerTeam} (${report.winner?.model || "?"})` : ""}`,
        timestamp(), runId
    );
    db.prepare(`
        UPDATE synthesis SET status = 'merged', selections_json = ?, merged_at = ?, merge_commit = ?, base_commit = ?, auto_launch = ?, updated_at = ?
        WHERE run_id = ?
    `).run(JSON.stringify(selections), timestamp(), commit, baseCommit, autoLaunch ? 1 : 0, timestamp(), runId);

    if (run.sprint_id) await planeSync(run.sprint_id, "Review", "merge-fusion");

    // Cleanup worktrees for this run.
    for (const t of teamsForRun(runId)) {
        const wt = `${WORKTREE_BASE}/${runId}/team-${t.letter}`;
        if (existsSync(wt)) {
            try { runGit(`git worktree remove "${wt}" --force`); } catch {}
        }
    }
    try { rmSync(`${WORKTREE_BASE}/${runId}`, { recursive: true, force: true }); } catch {}

    console.log(`\n🧬 Fused merge complete → ${commit}`);
    console.log(`   Run ${runId} marked completed; Plane → Review.`);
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
            ...modelArgs(team.model),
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
            ...modelArgs(team.model),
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
        ...modelArgs(ORCHESTRATOR_MODEL),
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
    const iterationContext = `This is a feedback iteration on top of run ${prevRunId}.
Previous run brief: ${prevRun.brief || "(none)"}
Previous run winner: ${prevRun.winner_model || "not picked yet"}
The merged result of that run is already on the current branch — your worktree starts from it.
Your job: apply the user's NEW feedback below to the CURRENT state of the code.`;

    // ── shared launch (same as dispatch) ──
    mkdirSync(runDir, { recursive: true });
    writeFileSync(`${runDir}/.runner.json`, JSON.stringify({ pid: process.pid, runId, spawnedAt: timestamp() }));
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

        const prompt = buildTeamPrompt({
            team,
            teamsCount: 3,
            brief: `USER FEEDBACK (this is the task — address it completely):\n${feedback}`,
            extraContext: iterationContext,
            commitLabel: "fix",
        });

        console.log(`   model: ${team.model}`);
        console.log(`   launching OMP...`);

        const proc = spawn("omp", [
            "--cwd", wtPath,
            ...modelArgs(team.model),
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

// ── Convergence merge: merge the converged branch into the repo root ────────
// Mirrors the --winner merge path: --no-ff merge of the sandbox branch into
// REPO_ROOT (rewrite/v2). Commits any last uncommitted work first.
function mergeConverged(runId, branch, wtPath, label) {
    console.log(`   [merge] merging ${branch} ...`);
    try {
        const dirty = runGit(`git -C "${wtPath}" status --porcelain`);
        if (dirty.trim()) {
            runGit(`git -C "${wtPath}" add -A`);
            runGit(`git -C "${wtPath}" commit -m "converge: ${runId} — final (auto)"`);
        }
    } catch (e) { console.error(`   [merge] pre-commit: ${e.message}`); }
    try {
        runGit(`git merge --no-ff "${branch}" -m "Merge converged sprint ${runId} — ${String(label).substring(0, 80)}"`);
        console.log(`   [merge] merged ${branch} into ${runGit("git branch --show-current")}`);
    } catch (e) {
        console.error(`   [merge] FAILED: ${e.message}`);
        process.exit(1);
    }
}

if (mode === "--converge") {
    const configFile = args[1];
    const resumeRunId = args[2] || null;
    if (!configFile || !existsSync(configFile)) {
        console.error("Usage: node best-of-3.js --converge <config.json> [resumeRunId]");
        process.exit(1);
    }
    const config = JSON.parse(readFileSync(configFile, "utf8"));
    const brief = (config.brief || "").trim();
    const executorSpec = (config.executor || "").trim();
    const reviewers = Array.isArray(config.reviewers) ? config.reviewers.filter(r => r && r.id && r.model) : [];
    const planeStory = (config.plane_story || "").toString().trim() || null;
    const attachments = Array.isArray(config.attachments) ? config.attachments : [];

    if (!brief || !executorSpec || reviewers.length === 0) {
        console.error("[converge] config must have brief, executor, and reviewers[] (each with id + model)");
        process.exit(1);
    }

    const runId = resumeRunId || `run-${timestamp().slice(0, 10).replace(/-/g, "")}-${randomUUID().slice(0, 6)}`;
    const runDir = `${WORKTREE_BASE}/${runId}`;
    const branch = `sandbox/${runId}/team-E`;
    const wtPath = `${runDir}/team-E`;
    const resuming = !!resumeRunId;

    console.log(`\n♻️  Convergence Factory — Generate → Review → Converge${resuming ? `  [RESUME ${runId}]` : ""}`);
    console.log(`   Run ID:    ${runId}`);
    console.log(`   Executor:  ${executorSpec}`);
    console.log(`   Reviewers: ${reviewers.map(r => `${r.id}=${r.model}`).join(", ")}`);
    console.log(`   Brief:     ${brief.substring(0, 100)}${brief.length > 100 ? "…" : ""}\n`);

    db.prepare(`
        INSERT INTO runs (id, sprint_name, type, brief, status, started_at, sprint_id)
        VALUES (?, ?, 'converge', ?, 'running', ?, ?)
        ON CONFLICT(id) DO UPDATE SET status='running', brief=excluded.brief
    `).run(runId, "convergence", brief, timestamp(), planeStory);
    if (planeStory) await planeSync(planeStory, "In Progress", "convergence launch");

    // ── Helpers ─────────────────────────────────────────────────────────────
    const recIter = (iteration, phase, status, findings) => {
        db.prepare(`
            INSERT INTO convergence_iterations (run_id, iteration, phase, status, findings_json, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(run_id, iteration, phase) DO UPDATE SET
                status = excluded.status,
                findings_json = excluded.findings_json,
                updated_at = excluded.updated_at
        `).run(runId, iteration, phase, status, JSON.stringify(findings || {}), timestamp(), timestamp());
    };

    const ompEnv = { ...process.env, PI_NO_PTY: "1", BROWSER: "echo", PI_NO_BROWSER: "1" };
    function spawnAgent(model, prompt, logTag) {
        return new Promise((resolve) => {
            const proc = spawn("omp", [
                "--cwd", wtPath,
                ...modelArgs(model),
                "--mode", "json",
                "--no-prewalk",
                "-p", prompt,
            ], { cwd: wtPath, detached: true, stdio: ["pipe", "pipe", "pipe"], env: ompEnv });
            proc.stdin.end();
            const logFile = `${runDir}/${logTag}.log`;
            writeFileSync(logFile, "");
            proc.stdout.on("data", (d) => appendFileSync(logFile, d));
            proc.stderr.on("data", (d) => appendFileSync(logFile, `[stderr] ${d}`));
            proc.on("exit", (code) => { appendFileSync(logFile, `\n[exit: ${code}]\n`); resolve({ code, logFile }); });
            proc.on("error", (err) => { appendFileSync(logFile, `\n[spawn error: ${err.message}]\n`); resolve({ code: -1, error: err.message, logFile }); });
        });
    }

    function commitWorktree(label) {
        try {
            const dirty = runGit(`git -C "${wtPath}" status --porcelain`);
            if (dirty.trim()) {
                runGit(`git -C "${wtPath}" add -A`);
                runGit(`git -C "${wtPath}" commit -m "converge: ${runId} — ${label}"`);
                return true;
            }
        } catch (e) { console.error(`   [commit] ${e.message}`); }
        return false;
    }

    // ── Worktree setup ─────────────────────────────────────────────────────
    mkdirSync(runDir, { recursive: true });
    writeFileSync(`${runDir}/.runner.json`, JSON.stringify({ pid: process.pid, runId, spawnedAt: timestamp() }));
    if (resuming && existsSync(wtPath)) {
        console.log(`   resume: reusing existing worktree ${wtPath} ✓`);
    } else {
        try {
            runGit(`git worktree add "${wtPath}" -b "${branch}"`);
            console.log(`   worktree: ${wtPath} ✓`);
        } catch (e) {
            console.error(`   worktree FAILED: ${e.message}`);
            process.exit(1);
        }
    }

    // Attachments
    let attachNote = "";
    if (attachments.length) {
        const wtAttach = `${wtPath}/attachments`;
        mkdirSync(wtAttach, { recursive: true });
        for (const a of attachments) {
            const src = resolve(REPO_ROOT, a);
            if (existsSync(src)) copyFileSync(src, `${wtAttach}/${basename(a)}`);
        }
        attachNote = `\n\nAttached files (read them if relevant — they are in attachments/):\n${attachments.map(a => `- attachments/${basename(a)}`).join("\n")}`;
    }

    // ── Iteration 0: GENERATE (skip on resume — work already committed) ────
    if (!resuming) {
        recIter(0, "generate", "running");
        console.log(`\n── [iter 0] GENERATE — ${executorSpec} ──`);
        const genPrompt = `You are the EXECUTOR agent for a development sprint.\n${attachNote}\n\n=== SPRINT BRIEF ===\n${brief}\n\n=== YOUR TASK ===\n1. Explore the repository just enough to understand the current state — then START EDITING.\n2. Implement the sprint brief COMPLETELY and CORRECTLY.\n3. Verify your work (build, tests, or manual checks) and report results.\n4. Commit: git add -A && git commit -m "converge: ${runId} — initial implementation".\n\nDO NOT introduce TODO comments, stubs, or fake fallbacks. Write production-quality code.`;
        const genRes = await spawnAgent(executorSpec, genPrompt, "generate");
        commitWorktree("initial implementation (auto)");
        console.log(`   generate exited: ${genRes.code}${genRes.error ? ` (${genRes.error})` : ""}`);
        recIter(0, "generate", genRes.code === 0 || genRes.code === null ? "completed" : "failed", { exitCode: genRes.code, error: genRes.error });
    } else {
        recIter(0, "generate", "completed", { resumed: true });
        console.log(`   [resume] generate phase already completed — jumping to review.`);
    }

    // ── Review phase ────────────────────────────────────────────────────────
    async function runReviewPhase(round) {
        console.log(`\n── [round ${round}] REVIEW — ${reviewers.map(r => r.id).join(" & ")} ──`);
        recIter(round, "review", "running");
        let changed = "";
        try { changed = runGit(`git -C "${wtPath}" diff --name-status HEAD~5..HEAD 2>/dev/null`) || runGit(`git -C "${wtPath}" diff --name-status main...${branch}`); } catch {}
        const reviewResults = {};
        await Promise.all(reviewers.map((rv) => (async () => {
            const verdictFile = `${runDir}/round-${round}-review-${rv.id}.json`;
            const prompt = `You are REVIEWER ${rv.id} for a development sprint.\n\n=== SPRINT BRIEF ===\n${brief}\n\n=== YOUR FOCUS (exclusively) ===\n${rv.focus || "correctness and quality"}\n\n=== WHAT TO REVIEW ===\nThe implementation is on branch \`${branch}\` (worktree at \`${wtPath}\`).\n\nChanged files (recent):\n${changed || "(none detected — inspect the worktree)"}\n\n=== INSTRUCTIONS ===\n1. Review ONLY for your focus area. Ignore concerns outside it.\n2. Write your findings as STRICT JSON to the file:\n   ${verdictFile}\n   with this exact shape:\n   { "status": "merge-ready" | "blocked", "findings": [ { "severity": "critical"|"minor", "file": "...", "line": "...", "issue": "...", "suggestion": "..." } ] }\n3. "merge-ready" ONLY if there are NO critical issues in your focus area. Minor findings do NOT block.\n4. Then exit.`;
            const res = await spawnAgent(rv.model, prompt, `round-${round}-review-${rv.id}`);
            let verdict = { status: "blocked", findings: [], parse_error: "no verdict file" };
            try {
                const text = readFileSync(verdictFile, "utf8");
                const m = text.match(/\{[\s\S]*\}/);
                if (m) { verdict = JSON.parse(m[0]); if (!verdict.findings) verdict.findings = []; }
            } catch (e) { verdict.parse_error = e.message; }
            reviewResults[rv.id] = { reviewer: rv, status: verdict.status === "merge-ready" ? "merge-ready" : "blocked", findings: verdict.findings || [], raw: verdict };
            console.log(`   Reviewer ${rv.id} (${rv.model}): ${reviewResults[rv.id].status} — ${reviewResults[rv.id].findings.filter(f => f.severity === "critical").length} critical, ${reviewResults[rv.id].findings.filter(f => f.severity !== "critical").length} minor`);
        })()));
        const allClean = reviewers.every(rv => reviewResults[rv.id]?.status === "merge-ready");
        const structured = { round, consensus: allClean, reviews: Object.fromEntries(reviewers.map(rv => [rv.id, reviewResults[rv.id]])) };
        recIter(round, "review", "completed", structured);
        return { reviewResults, allClean, structured };
    }

    // ── Synthesize phase ───────────────────────────────────────────────────
    async function runSynthesize(round, reviewResults) {
        const feedbackBlob = reviewers.map(rv => {
            const r = reviewResults[rv.id];
            const findings = (r?.findings || []).map(f => `- [${f.severity || "minor"}] ${f.file ? f.file + (f.line ? ":" + f.line : "") : ""}: ${f.issue || ""}${f.suggestion ? ` → ${f.suggestion}` : ""}`).join("\n");
            return `### Reviewer ${rv.id} (${rv.focus})\n${findings || "(no findings)"}`;
        }).join("\n\n");
        const synthPrompt = `You are the EXECUTOR agent. Reviewers audited your implementation and found issues.\n\n=== SPRINT BRIEF ===\n${brief}\n\n=== REVIEW FEEDBACK ===\n${feedbackBlob}\n\n=== YOUR TASK ===\n1. Address EVERY critical finding from every reviewer.\n2. Address minor findings where reasonable.\n3. Re-verify (build/tests) and commit: git add -A && git commit -m "converge: ${runId} — address review round ${round}".\n\nDo NOT introduce regressions or unrelated changes. Production-quality code.`;
        const synthRes = await spawnAgent(executorSpec, synthPrompt, `round-${round}-synthesize`);
        commitWorktree(`address review round ${round} (auto)`);
        recIter(round, "synthesize", "completed", { exitCode: synthRes.code, error: synthRes.error });
    }

    // ── Per-reviewer takeover ──────────────────────────────────────────────
    async function reviewerTakeover(blockedReviewers, round) {
        for (const b of blockedReviewers) {
            const id = b.reviewer.id;
            console.log(`\n── [takeover] Reviewer ${id} implements its own findings ──`);
            recIter(round, "takeover", "running");
            const ownFindings = (b.findings || []).filter(f => f.severity === "critical").map(f => `- [${f.file ? f.file + (f.line ? ":" + f.line : "") : ""}] ${f.issue || ""}${f.suggestion ? `\n  suggested: ${f.suggestion}` : ""}`).join("\n");
            const prompt = `You are REVIEWER ${id}. Your review of this sprint found CRITICAL issues that the executor failed to resolve after two attempts.\n\n=== YOUR FOCUS ===\n${b.reviewer.focus || ""}\n\n=== SPRINT BRIEF ===\n${brief}\n\n=== YOUR UNRESOLVED CRITICAL FINDINGS ===\n${ownFindings || "(none recorded — inspect the worktree)"}\n\n=== YOUR TASK ===\nImplement the fixes for YOUR OWN findings above, directly in this worktree (branch \`${branch}\`, path \`${wtPath}\`). Fix ONLY your own focus area — do NOT modify code outside your stated focus.\n1. Edit the source to resolve each critical finding.\n2. Verify (build/tests).\n3. Commit: git add -A && git commit -m "converge: ${runId} — reviewer ${id} self-implementation".\n\nProduction-quality code. Do not rename or restructure unrelated code. Do not add new features.\n\nWhen done, write a one-line summary to ${runDir}/takeover-${id}.done and exit.`;
            const res = await spawnAgent(b.reviewer.model, prompt, `round-${round}-takeover-${id}`);
            commitWorktree(`reviewer ${id} self-implementation (auto)`);
            recIter(round, "takeover", "completed", { reviewer: id, exitCode: res.code, error: res.error });
        }
    }

    // ── Converge: fixed 3-round executor flow, then takeover fallback ───────
    let lastReviewResults = null;
    for (let round = 1; round <= 3; round++) {
        const { reviewResults, allClean, structured } = await runReviewPhase(round);
        lastReviewResults = reviewResults;
        if (allClean) {
            console.log(`\n✅ CONSENSUS at round ${round} — all reviewers merge-ready.`);
            recIter(round, "consensus", "completed", structured);
            await mergeConverged(runId, branch, wtPath, brief);
            recIter(round, "merge", "completed");
            db.prepare(`UPDATE runs SET status='completed', winner_model=?, winner_reason=?, ended_at=? WHERE id=?`)
                .run(executorSpec, "convergence consensus", timestamp(), runId);
            if (planeStory) { try { await planeSync(planeStory, "Review", "convergence consensus"); } catch {} }
            console.log(`\n🏁 Convergence complete. Merged ${branch}.\n`);
            process.exit(0);
        }
        if (round < 3) await runSynthesize(round, reviewResults);
    }

    // ── After round 3: per-reviewer takeover ───────────────────────────────
    const blocked = reviewers.filter(rv => lastReviewResults?.[rv.id]?.status === "blocked");
    if (blocked.length === 0) {
        await mergeConverged(runId, branch, wtPath, brief);
        db.prepare(`UPDATE runs SET status='completed', winner_model=?, ended_at=? WHERE id=?`).run(executorSpec, timestamp(), runId);
        console.log(`\n🏁 Convergence complete (post-review). Merged ${branch}.\n`);
        process.exit(0);
    }
    console.log(`\n🛠  TAKEOVER: ${blocked.map(b => b.id).join(", ")} still blocked after 3 rounds — reviewers implement their own fixes.`);
    await reviewerTakeover(blocked.map(b => lastReviewResults[b.id]), 4);

    // ── Re-validate ─────────────────────────────────────────────────────────
    const reval = await runReviewPhase(5);
    if (reval.allClean) {
        console.log(`\n✅ Re-validation passed after reviewer takeover. Merging.`);
        recIter(5, "consensus", "completed", reval.structured);
        await mergeConverged(runId, branch, wtPath, brief);
        recIter(5, "merge", "completed");
        db.prepare(`UPDATE runs SET status='completed', winner_model=?, winner_reason=?, ended_at=? WHERE id=?`)
            .run(executorSpec, "convergence consensus (reviewer takeover)", timestamp(), runId);
        if (planeStory) { try { await planeSync(planeStory, "Review", "convergence consensus (reviewer takeover)"); } catch {} }
        console.log(`\n🏁 Convergence complete (reviewer takeover). Merged ${branch}.\n`);
        process.exit(0);
    }
    console.log(`\n🛑 ESCALATE: reviewer self-fixes still not merge-ready after re-validation.`);
    recIter(5, "blocked", "completed", reval.structured);
    db.prepare(`UPDATE runs SET status='blocked', ended_at=? WHERE id=?`).run(timestamp(), runId);
    if (planeStory) { try { await planeSync(planeStory, "Backlog", "convergence failed review + takeover — human review needed"); } catch {} }
    console.log(`   Run ${runId} left BLOCKED for human review (no merge).`);
    console.log(`   Verdicts: ${runDir}/round-*-review-*.json\n`);
    process.exit(0);
}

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
        const parts = String(m.id).split("/");
        const provider = parts[0] || "deepseek";
        const modelName = parts.slice(1).join("/") || m.id;
        const label = m.label || modelName || m.id;
        return { letter: LETTERS[i], model: m.id, provider, label };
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
    writeFileSync(`${runDir}/.runner.json`, JSON.stringify({ pid: process.pid, runId, spawnedAt: timestamp() }));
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

        // Stage the v1 frontend as the build base (frontend-targeting sprints only).
        // This is what makes "build on the existing v1 base" actually true in this
        // worktree — without it the teams would edit the empty v2 scaffold.
        let v1Note = "";
        const v1Target = stageV1Frontend(wtPath, brief);
        if (v1Target) {
            v1Note = `\n\n🧱 BUILD BASE: the v1 frontend has been staged at \`${v1Target}\` (this is your PRIMARY edit target for this task). The \`src/screens/ProfileScreen.tsx\` and \`src/components/profile/**\` from v1 are here — extend the EXISTING v1 profile shell, do not rebuild from an empty scaffold. Do not edit \`_ref/\`.`;
        }

        const prompt = buildTeamPrompt({ team, teamsCount: teams.length, brief, attachNote: attachNote + v1Note, commitLabel: "sprint" });

        console.log(`   model: ${team.model}`);
        console.log(`   launching OMP...`);

        const proc = spawn("omp", [
            "--cwd", wtPath,
            ...modelArgs(team.model),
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

    // Per-team comparison previews on 4701+ are superseded by the
    // factory sandbox previews (localhost:4600 dashboard → Sandbox Live
    // Views). The old inline servers held stale ports and confused the
    // "View Result" links — do not resurrect them.
    console.log('  Live views: localhost:4600 dashboard → Sandbox Live Views (per-team + merged)');
    console.log();
    process.on("SIGINT", () => process.exit(0));
    process.on("uncaughtException", (err) => { console.error("[runner] non-fatal:", err.message); });
}

// ── Dispatch mode ─────────────────────────────────────────────────────────────
// Only reached for actual briefs — special modes (--council, --fuse, --review,
// --winner, --merge-all, --cleanup, --status) are handled above and must NOT
// fall through here (they keep the parent alive waiting for children).

const SPECIAL_MODES = ["--council", "--fuse", "--review", "--winner", "--winner-and-iterate", "--winner-and-store", "--merge-solo", "--iterate-ticket", "--merge-all", "--cancel", "--cleanup", "--status", "--feedback", "--sprint-config", "--synthesize", "--merge-fusion", "--converge"];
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
writeFileSync(`${runDir}/.runner.json`, JSON.stringify({ pid: process.pid, runId, spawnedAt: timestamp() }));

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
    const prompt = buildTeamPrompt({
        team,
        teamsCount: 3,
        brief,
        extraContext: designDoc
            ? `COUNCIL DESIGN DOC — read this carefully, it is the shared plan all 3 teams agreed on\n${designDoc}\nFollow the design doc's plan for the ENTIRE task. The doc is the shared plan — implement it fully.`
            : "",
        commitLabel: runType === "design" ? "design" : "sprint",
    });

    // Launch OMP in the worktree with the team's model
    console.log(`   model: ${team.model}`);
    console.log(`   launching OMP...`);

    const proc = spawn("omp", [
        "--cwd", wtPath,
        ...modelArgs(team.model),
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