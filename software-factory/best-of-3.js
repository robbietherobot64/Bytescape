/**
 * Bytescape Software Factory — Best-of-3 Runner
 *
 * Fans out 3 isolated agent teams on the same design brief, each using
 * a different model. Results are harvested as git refs and recorded in
 * the trace store for comparison.
 *
 * Usage:
 *   node best-of-3.js "Design the profile settings screen" [--sprint <plane-sprint-id>]
 *   node best-of-3.js "Refactor the auth module" --type build
 *
 * The script does NOT dispatch the agents itself — it generates the OMP
 * task dispatch commands, creates a run record in the trace store, and
 * harvests the results. The actual agent dispatch is done via OMP's task
 * tool with isolated worktrees.
 *
 * Flow:
 *   1. Create a run record in the trace store
 *   2. Generate 3 OMP task commands (one per model team)
 *   3. Print the commands for you to paste into OMP
 *      (or use --auto to dispatch them programmatically via OMP CLI)
 *   4. After all 3 teams finish, harvest each worktree to refs/sandbox/<run-id>
 *   5. Open the dashboard's Best-of-3 view to compare and pick a winner
 */

import Database from "better-sqlite3";
import { execSync } from "node:child_process";
import { existsSync, mkdirSync } from "node:fs";
import { join, resolve, dirname } from "node:path";
import { randomUUID } from "node:crypto";

// ── Config ───────────────────────────────────────────────────────────────────

const SCRIPT_DIR = dirname(new URL(import.meta.url).pathname);
const DB_PATH = resolve(SCRIPT_DIR, "db", "trace.db");

const TEAMS = [
    { name: "Team A", model: "ollama-cloud/deepseek-v4-pro", provider: "ollama-cloud", label: "DeepSeek V4 Pro" },
    { name: "Team B", model: "ollama-cloud/glm-5.2", provider: "ollama-cloud", label: "GLM 5.2" },
    { name: "Team C", model: "xiaomi/mimo-v2.5-pro", provider: "xiaomi", label: "MiMo V2.5 Pro" },
];

// ── Parse args ────────────────────────────────────────────────────────────────

const args = process.argv.slice(2);
const brief = args.find(a => !a.startsWith("--"));
const sprintIdx = args.indexOf("--sprint");
const sprintId = sprintIdx !== -1 ? args[sprintIdx + 1] : undefined;
const typeIdx = args.indexOf("--type");
const runType = typeIdx !== -1 ? args[typeIdx + 1] : "design";
const autoMode = args.includes("--auto");

if (!brief) {
    console.error("Usage: node best-of-3.js \"<design brief>\" [--sprint <plane-sprint-id>] [--type design|build|review] [--auto]");
    process.exit(1);
}

// ── Create run record ─────────────────────────────────────────────────────────

const runId = `run-${new Date().toISOString().slice(0, 10).replace(/-/g, "")}-${randomUUID().slice(0, 6)}`;

if (!existsSync(DB_PATH)) {
    console.error(`[runner] trace.db not found at ${DB_PATH}`);
    console.error(`[runner] run the ingester first: node ingester/ingester.js --backfill`);
    process.exit(1);
}

const db = new Database(DB_PATH);
db.pragma("busy_timeout = 5000");

// Create the run record
db.prepare(`
    INSERT INTO runs (id, sprint_id, sprint_name, type, brief, status, started_at)
    VALUES (?, ?, ?, ?, ?, 'running', ?)
`).run(runId, sprintId || null, sprintId || `sprint-${runType}`, runType, brief, new Date().toISOString());

console.log(`[runner] run created: ${runId}`);
console.log(`[runner] brief: ${brief}`);
console.log(`[runner] type: ${runType}`);
console.log();

// ── Generate dispatch commands ────────────────────────────────────────────────

const repoRoot = resolve(SCRIPT_DIR, "..");

console.log("=== Dispatch Commands (paste into OMP) ===");
console.log();
console.log("The following 3 task commands fan out the same brief to 3 isolated");
console.log("worktrees, each with a different model. Run them in a single OMP");
console.log("turn so they execute in parallel:");
console.log();

const taskBlock = {
    i: `Best-of-3 ${runType} sprint: ${brief}`,
    context: `# Goal\n\n${brief}\n\n# Context\n\nThis is a best-of-3 design sprint. Three teams are working the same brief in parallel, each with a different model. Work independently — do not look at other teams' work. The human will compare results and pick a winner.\n\n# Run ID\n\n${runId}`,
    tasks: TEAMS.map((team, i) => ({
        name: `${team.name} (${team.label})`,
        agent: runType === "design" ? "designer" : "task",
        task: `You are ${team.name}, running on ${team.label}.\n\n${brief}\n\nWork in your isolated worktree. Do not merge to main. The human will harvest your commits and compare with the other teams.\n\nRun ID for reference: ${runId}`,
    })),
};

// Print the task command as a JSON block that can be pasted into OMP
console.log("```json");
console.log(JSON.stringify(taskBlock, null, 2));
console.log("```");
console.log();

// Also print individual omp CLI commands for --auto mode
if (autoMode) {
    console.log("=== Auto-dispatching via OMP CLI ===");
    for (const team of TEAMS) {
        const cmd = `omp --model ${team.model} -p "${brief.replace(/"/g, '\\"')}" --worktree`;
        console.log(`  [${team.name}] ${cmd}`);
        try {
            const result = execSync(cmd, { cwd: repoRoot, timeout: 300000, encoding: "utf8" });
            console.log(`  [${team.name}] completed: ${result.substring(0, 200)}`);
        } catch (e) {
            console.error(`  [${team.name}] failed: ${e.message.substring(0, 200)}`);
        }
    }
} else {
    console.log("Or run individually with OMP CLI:");
    for (const team of TEAMS) {
        console.log(`  [${team.name}] omp --model ${team.model} -p "${brief.replace(/"/g, '\\"')}" --worktree`);
    }
}

console.log();
console.log("=== Harvesting ===");
console.log("After all 3 teams finish, harvest each worktree's commits:");
console.log(`  git fetch <worktree-path> refs/heads/*:refs/sandbox/${runId}/*`);
console.log();
console.log("Or run the harvest script:");
console.log(`  node best-of-3.js --harvest ${runId}`);
console.log();
console.log("Then open the dashboard to compare and pick a winner:");
console.log("  http://localhost:4600 (Best-of-3 tab)");
console.log();

// ── Harvest mode ──────────────────────────────────────────────────────────────

if (args.includes("--harvest")) {
    const harvestRunId = args[args.indexOf("--harvest") + 1];
    if (!harvestRunId) {
        console.error("Usage: node best-of-3.js --harvest <run-id>");
        process.exit(1);
    }

    console.log(`[runner] harvesting run: ${harvestRunId}`);

    // Find all worktrees
    try {
        const worktrees = execSync("git worktree list --porcelain", { cwd: repoRoot, encoding: "utf8" })
            .split("\n")
            .filter(l => l.startsWith("worktree "))
            .map(l => l.slice("worktree ".length));

        let harvested = 0;
        for (const wt of worktrees) {
            if (wt === repoRoot) continue; // skip main worktree
            try {
                const branch = execSync("git branch --show-current", { cwd: wt, encoding: "utf8" }).trim();
                if (branch) {
                    const refPath = `refs/sandbox/${harvestRunId}/${branch}`;
                    execSync(`git fetch "${wt}" ${branch}:${refPath}`, { cwd: repoRoot, encoding: "utf8" });
                    console.log(`[runner] harvested: ${branch} → ${refPath}`);
                    harvested++;
                }
            } catch (e) {
                console.error(`[runner] harvest failed for ${wt}: ${e.message.substring(0, 100)}`);
            }
        }

        console.log(`[runner] harvested ${harvested} worktrees to refs/sandbox/${harvestRunId}/`);

        // Update run status
        db.prepare(`UPDATE runs SET status = 'completed', ended_at = ? WHERE id = ?`)
            .run(new Date().toISOString(), harvestRunId);
    } catch (e) {
        console.error(`[runner] harvest error: ${e.message}`);
    }
}

db.close();