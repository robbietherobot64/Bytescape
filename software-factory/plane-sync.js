/**
 * Bytescape Software Factory — Plane Board Sync
 *
 * Best-effort lifecycle sync between factory sprint runs and the Plane
 * project board (bytescape workspace, BYTES project):
 *
 *   sprint launch  → story "In Progress"
 *   merge          → story "Review"
 *   user sign-off  → "Done" (done manually on the board — it's the user's call)
 *
 * The sync is NEVER a hard dependency: if Plane is down, misconfigured, or the
 * story id doesn't resolve, the factory logs a SKIPPED line and continues.
 *
 * Config resolution (first match wins):
 *   1. env: PLANE_BASE_URL, PLANE_API_KEY, PLANE_WORKSPACE_SLUG,
 *           PLANE_PROJECT_ID, PLANE_PROJECT_PREFIX
 *   2. software-factory/plane.local.json (gitignored — never commit the key)
 *
 * Story references accepted by the factory ("plane_story"):
 *   - a bare UUID (PATCH /issues/{id}/)
 *   - an identifier like "BYTES-45" or just "45" — resolved to the issue UUID
 *     via a cached sequence_id lookup, because the Plane REST API does not
 *     accept identifiers in the issue path (404).
 */

import { readFileSync, existsSync } from "node:fs";
import { resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const SCRIPT_DIR = dirname(fileURLToPath(import.meta.url));

// ── Config ────────────────────────────────────────────────────────────────────

function loadConfig() {
    const fromEnv = {
        baseUrl: process.env.PLANE_BASE_URL,
        apiKey: process.env.PLANE_API_KEY,
        workspace: process.env.PLANE_WORKSPACE_SLUG,
        projectId: process.env.PLANE_PROJECT_ID,
        projectPrefix: process.env.PLANE_PROJECT_PREFIX,
    };

    let local = {};
    const localPath = resolve(SCRIPT_DIR, "plane.local.json");
    if (existsSync(localPath)) {
        try {
            local = JSON.parse(readFileSync(localPath, "utf8"));
        } catch {
            // malformed local config → fall through to env
        }
    }

    return {
        baseUrl: fromEnv.baseUrl || local.baseUrl || "http://localhost:8080",
        apiKey: fromEnv.apiKey || local.apiKey || "",
        workspace: fromEnv.workspace || local.workspace || "",
        projectId: fromEnv.projectId || local.projectId || "",
        projectPrefix: fromEnv.projectPrefix || local.projectPrefix || "BYTES",
    };
}

// ── Caches (states map + issue list for identifier resolution) ───────────────

const cache = { states: null, issues: null, issuesAt: 0 };
const ISSUE_CACHE_MS = 60_000;

// ── Core request ──────────────────────────────────────────────────────────────

async function planeFetch(path, opts = {}) {
    const cfg = loadConfig();
    if (!cfg.apiKey || !cfg.projectId) {
        return { ok: false, error: "plane not configured (set env or software-factory/plane.local.json)" };
    }
    const url = `${cfg.baseUrl}/api/v1/workspaces/${cfg.workspace}/projects/${cfg.projectId}${path}`;
    let res;
    try {
        res = await fetch(url, {
            ...opts,
            signal: AbortSignal.timeout(4000),
            headers: {
                "x-api-key": cfg.apiKey,
                accept: "application/json",
                "content-type": "application/json",
                ...(opts.headers || {}),
            },
        });
    } catch (e) {
        return { ok: false, error: `plane unreachable: ${e.message}` };
    }
    if (!res.ok) {
        return { ok: false, error: `plane HTTP ${res.status} on ${path}`, status: res.status };
    }
    return { ok: true, data: await res.json() };
}

// ── State map ─────────────────────────────────────────────────────────────────

async function getStates() {
    if (!cache.states) {
        const r = await planeFetch("/states/");
        if (!r.ok) return null;
        const map = {};
        for (const s of r.data?.results || []) map[s.name] = s.id;
        cache.states = map;
    }
    return cache.states;
}

// ── Identifier → UUID resolution ──────────────────────────────────────────────

async function resolveStoryId(input) {
    if (!input) return null;
    const t = String(input).trim();
    if (/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(t)) {
        return t; // already a UUID
    }
    const m = t.match(/(\d+)$/);
    if (!m) return null; // not "BYTES-45", "45", or a UUID
    const seq = Number(m[1]);
    if (!cache.issues || Date.now() - cache.issuesAt > ISSUE_CACHE_MS) {
        const r = await planeFetch("/issues/?per_page=200");
        if (!r.ok) return null;
        cache.issues = r.data?.results || [];
        cache.issuesAt = Date.now();
    }
    const hit = cache.issues.find(i => i.sequence_id === seq);
    return hit ? hit.id : null;
}

// ── Public sync helpers (all best-effort, never throw) ───────────────────────

async function setStoryState(story, stateName) {
    try {
        const states = await getStates();
        const stateId = states ? states[stateName] : null;
        const storyId = await resolveStoryId(story);
        if (!stateId) return { ok: false, error: `unknown plane state '${stateName}'` };
        if (!storyId) return { ok: false, error: `cannot resolve story '${story}'` };
        const r = await planeFetch(`/issues/${storyId}/`, {
            method: "PATCH",
            body: JSON.stringify({ state: stateId }),
        });
        return r.ok
            ? { ok: true, story, state: stateName }
            : { ok: false, error: r.error };
    } catch (e) {
        return { ok: false, error: e.message };
    }
}

async function setStoryPriority(story, priority) {
    try {
        const storyId = await resolveStoryId(story);
        if (!storyId) return { ok: false, error: `cannot resolve story '${story}'` };
        const r = await planeFetch(`/issues/${storyId}/`, {
            method: "PATCH",
            body: JSON.stringify({ priority }),
        });
        return r.ok
            ? { ok: true, story, priority }
            : { ok: false, error: r.error };
    } catch (e) {
        return { ok: false, error: e.message };
    }
}

export { setStoryState, setStoryPriority, planeFetch, loadConfig };
