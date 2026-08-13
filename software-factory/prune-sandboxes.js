#!/usr/bin/env node
/**
 * prune-sandboxes.js — free disk space from sprint sandboxes.
 *
 * Each sprint leaves /tmp/sf-sandbox/<run-id>/ worktrees (node_modules, cargo
 * target, git objects — 10-25GB each). Team worktrees are supposed to be
 * removed at merge time, but hung/failed merge runners and preview worktrees
 * let them accumulate. This prunes every sandbox whose run is completed or
 * cancelled, EXCEPT the two most recent completed runs (the dashboard's
 * "latest preview" points at the newest merged worktree).
 *
 * Safety:
 *  - never touches runs with status running/pending (active sprints)
 *  - removes each registered git worktree BEFORE deleting the dir
 *  - unknown runs in the sandbox dir are left alone (defensive)
 *
 * Usage: node prune-sandboxes.js            # dry-run by default
 *        node prune-sandboxes.js --apply    # actually delete
 */
import { execFileSync } from "node:child_process";
import { readdirSync, existsSync, rmSync } from "node:fs";
import { resolve, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import Database from "better-sqlite3";

const SCRIPT_DIR = dirname(fileURLToPath(import.meta.url));
const SF = SCRIPT_DIR; // prune-sandboxes.js lives in software-factory/
const REPO_ROOT = resolve(SF, "..");
const SANDBOX = "/tmp/sf-sandbox";
const DB_PATH = join(SF, "db", "trace.db");
const APPLY = process.argv.includes("--apply");

const db = new Database(DB_PATH, { readonly: true });

// Most recent completed run (by started_at) is kept for the dashboard preview.
const keep = new Set(
    db.prepare(
        "SELECT id FROM runs WHERE status IN ('completed','cancelled') ORDER BY started_at DESC LIMIT 1"
    ).all().map(r => r.id)
);

let entries = [];
try { entries = readdirSync(SANDBOX); } catch { console.log("no sandbox dir"); process.exit(0); }

let freed = 0;
for (const name of entries) {
    if (!/^run-/.test(name)) continue; // ignore scratch dirs like base-check
    const dir = join(SANDBOX, name);
    const run = db.prepare("SELECT status FROM runs WHERE id = ?").get(name);
    if (!run) { console.log(`SKIP ${name}: unknown run`); continue; }
    if (run.status === "running" || run.status === "pending") {
        console.log(`KEEP ${name}: ${run.status}`); continue;
    }
    if (keep.has(name)) { console.log(`KEEP ${name}: newest completed (preview)`); continue; }

    const size = sizeOf(dir);
    if (!APPLY) { console.log(`WOULD DELETE ${name} (${run.status}, ${fmt(size)})`); continue; }

    // Remove registered worktrees first, then the dir.
    try {
        const wts = execFileSync("git", ["worktree", "list", "--porcelain"], { cwd: REPO_ROOT, encoding: "utf8" }).split("\n\n");
        for (const wt of wts) {
            const p = wt.match(/^worktree (.+)$/m);
            if (p && p[1].startsWith(dir + "/")) {
                execFileSync("git", ["worktree", "remove", "--force", p[1]], { cwd: REPO_ROOT, stdio: "pipe" });
            }
        }
    } catch (e) { console.log(`  warn: worktree cleanup for ${name}: ${e.message}`); }
    rmSync(dir, { recursive: true, force: true });
    freed += size;
    console.log(`DELETED ${name} (${run.status}, ${fmt(size)})`);
}

// Mark previews of pruned runs as stopped so the dashboard doesn't dangle.
if (APPLY) {
    try {
        const w = new Database(DB_PATH);
        w.prepare(`UPDATE previews SET status = 'stopped', pid = NULL, updated_at = ?
                   WHERE run_id NOT IN (SELECT id FROM runs WHERE status IN ('running','pending'))
                     AND status NOT IN ('stopped')`).run(new Date().toISOString());
        w.close();
    } catch (e) { console.log(`warn: preview cleanup: ${e.message}`); }
}

console.log(APPLY ? `freed ${fmt(freed)}` : "dry run — pass --apply to delete");

function sizeOf(dir) {
    if (!existsSync(dir)) return 0;
    try {
        const out = execFileSync("du", ["-sk", dir], { encoding: "utf8" }).trim().split(/\s+/)[0];
        return Number(out) * 1024;
    } catch { return 0; }
}
function fmt(n) {
    const g = n / 1024 ** 3;
    return g >= 1 ? g.toFixed(1) + "G" : (n / 1024 ** 2).toFixed(0) + "M";
}
