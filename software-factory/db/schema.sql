-- Bytescape Software Factory — Trace Store Schema
-- SQLite with WAL mode (reads never block writes, same as SSSF)
-- Ingester writes; API server and dashboard read (read-only).

PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;

-- ── Sessions ───────────────────────────────────────────────────────────────
-- One row per OMP session (one .jsonl file = one session).
-- Session ID is the UUID from the filename (e.g. 019fe89e-7646-7000-...).

CREATE TABLE IF NOT EXISTS sessions (
    id              TEXT PRIMARY KEY,           -- UUID from filename
    project         TEXT,                        -- e.g. "Bytescape"
    title           TEXT,                        -- from type=title line
    cwd             TEXT,                        -- working directory
    started_at      TEXT,                        -- ISO timestamp
    ended_at        TEXT,                        -- ISO timestamp (NULL while running)
    model           TEXT,                        -- primary model used
    provider        TEXT,                        -- primary provider
    status          TEXT DEFAULT 'running',      -- running | completed | error
    total_tokens    INTEGER DEFAULT 0,
    total_cost      REAL DEFAULT 0,
    input_tokens    INTEGER DEFAULT 0,
    output_tokens   INTEGER DEFAULT 0,
    cache_read      INTEGER DEFAULT 0,
    cache_write     INTEGER DEFAULT 0,
    reasoning_tokens INTEGER DEFAULT 0,
    duration_ms     REAL DEFAULT 0,             -- sum of all message durations
    -- Best-of-3 tracking
    run_id          TEXT,                        -- links to a best-of-3 run (if applicable)
    is_archived     INTEGER DEFAULT 0            -- review triage (like SSSF)
);

-- ── Tasks (Subagent Dispatches) ─────────────────────────────────────────────
-- Each `task` tool call in a session = one row here.
-- This is the OMP equivalent of SSSF's "phases" — each task dispatches
-- subagents that work through a bounded piece of work.

CREATE TABLE IF NOT EXISTS tasks (
    id              TEXT PRIMARY KEY,           -- toolCallId from JSONL
    session_id      TEXT NOT NULL REFERENCES sessions(id),
    label           TEXT,                        -- the "i" field (intent)
    agent_type      TEXT,                        -- e.g. "scout", "task", "reviewer"
    status          TEXT DEFAULT 'running',      -- running | completed | error
    started_at      TEXT,
    ended_at        TEXT,
    duration_ms     REAL DEFAULT 0,
    -- From the task result / toolResult
    output_json     TEXT,                        -- full structured output
    -- Model that ran this task (from model_change or message-level)
    model           TEXT,
    provider        TEXT,
    -- Token/cost for this specific task (from the assistant message that contains the tool call)
    total_tokens    INTEGER DEFAULT 0,
    total_cost      REAL DEFAULT 0,
    input_tokens    INTEGER DEFAULT 0,
    output_tokens   INTEGER DEFAULT 0,
    -- Subagent count (how many agents in the tasks[] array)
    subagent_count  INTEGER DEFAULT 0
);

-- ── Tool Calls ──────────────────────────────────────────────────────────────
-- Every tool call made by any agent in any session, with full context.
-- Includes both parent-session tools and subagent tools.

CREATE TABLE IF NOT EXISTS tool_calls (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id      TEXT NOT NULL REFERENCES sessions(id),
    task_id         TEXT REFERENCES tasks(id),   -- NULL if not inside a task dispatch
    tool_call_id    TEXT,                        -- OMP toolCall id (e.g. "ollama:1:write")
    tool_name       TEXT NOT NULL,               -- e.g. "read", "write", "task", "hub", "bash"
    intent          TEXT,                         -- the "i" field
    args_json       TEXT,                         -- full arguments as JSON
    result_json     TEXT,                         -- tool result content
    started_at      TEXT,
    ended_at        TEXT,
    duration_ms     REAL DEFAULT 0,
    is_subagent     INTEGER DEFAULT 0,           -- 1 if this is inside a task dispatch
    parent_tool_call_id TEXT                      -- for nested tool calls
);

-- ── Messages ─────────────────────────────────────────────────────────────────
-- Every message (user, assistant, toolResult) in every session.
-- This is the full transcript — the drill-down view reads from here.

CREATE TABLE IF NOT EXISTS messages (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id      TEXT NOT NULL REFERENCES sessions(id),
    seq             INTEGER,                     -- line number in the JSONL file
    role            TEXT NOT NULL,               -- user | assistant | toolResult
    provider        TEXT,
    model           TEXT,
    content_json    TEXT,                         -- full content array as JSON
    -- Usage/cost per message
    input_tokens    INTEGER DEFAULT 0,
    output_tokens   INTEGER DEFAULT 0,
    cache_read      INTEGER DEFAULT 0,
    cache_write     INTEGER DEFAULT 0,
    reasoning_tokens INTEGER DEFAULT 0,
    total_tokens    INTEGER DEFAULT 0,
    total_cost      REAL DEFAULT 0,
    duration_ms     REAL DEFAULT 0,
    ttff_ms         REAL DEFAULT 0,              -- time to first token
    timestamp       TEXT,
    parent_id       TEXT                          -- OMP parentId for threading
);

-- ── Model Changes ───────────────────────────────────────────────────────────
-- Tracks model switches within a session.

CREATE TABLE IF NOT EXISTS model_changes (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id      TEXT NOT NULL REFERENCES sessions(id),
    model           TEXT,
    is_fallback     INTEGER DEFAULT 0,
    timestamp       TEXT
);

-- ── Runs (Best-of-3 Design Sprints) ──────────────────────────────────────────
-- Groups 3 parallel sessions running the same design brief with different models.

CREATE TABLE IF NOT EXISTS runs (
    id              TEXT PRIMARY KEY,           -- e.g. "run-20260810-001"
    sprint_id       TEXT,                        -- Plane sprint/cycle UUID
    sprint_name     TEXT,
    type            TEXT DEFAULT 'design',        -- design | build | review
    brief           TEXT,                         -- the design prompt
    status          TEXT DEFAULT 'running',       -- running | completed | cancelled
    started_at      TEXT,
    ended_at        TEXT,
    winner_session_id TEXT REFERENCES sessions(id), -- the human's pick
    winner_model    TEXT,
    winner_reason   TEXT,                          -- why the human picked it
    solo            INTEGER DEFAULT 0              -- 1 = single-model sprint merged (no competition)
);

-- ── Feedback (Iteration Loop) ───────────────────────────────────────────────
-- User feedback that drives the next iteration of a run. Each row is one
-- feedback round; iteration_run_id links to the new run created to address it.

CREATE TABLE IF NOT EXISTS feedback (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id          TEXT NOT NULL REFERENCES runs(id),   -- run the feedback targets
    iteration_run_id TEXT,                                -- new run created for this feedback
    feedback        TEXT NOT NULL,
    created_at      TEXT
);

-- ── Issues (tracked feedback tickets) ────────────────────────────────────────
-- A user-reported issue or task. Created from the Issues screen's feedback box
-- (or programmatically). Status lifecycle: created → in_progress → fixed.

CREATE TABLE IF NOT EXISTS issues (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    feedback        TEXT NOT NULL,                -- the issue text
    status          TEXT NOT NULL DEFAULT 'created' CHECK (status IN ('created','in_progress','fixed')),
    source_run_id   TEXT,                         -- run this issue came from (if any)
    created_at      TEXT,
    updated_at      TEXT
);

-- ── File Offsets (ingester resume) ───────────────────────────────────────────
-- Tracks how far the ingester has read into each .jsonl file, so restarts resume.

CREATE TABLE IF NOT EXISTS file_offsets (
    file_path       TEXT PRIMARY KEY,
    byte_offset     INTEGER DEFAULT 0,
    line_count      INTEGER DEFAULT 0,
    last_modified   TEXT,
    last_processed   TEXT
);

-- ── Synthesis (Orchestrator Review + Fusion Approval) ────────────────────────
-- One row per run: the orchestrator-model synthesis report assessing each team
-- implementation, recommending a winner, and proposing a FUSION PLAN (every
-- changed file mapped to the team whose version should be kept). Lifecycle:
--   pending → running → awaiting_approval → merged | rejected | failed
-- The server inserts the 'pending' row when it first observes all sessions
-- complete, which also guards the auto-trigger against double-spawning.

CREATE TABLE IF NOT EXISTS synthesis (
    run_id          TEXT PRIMARY KEY REFERENCES runs(id),
    status          TEXT NOT NULL DEFAULT 'pending', -- pending|running|awaiting_approval|merging|merged|rejected|failed
    report_json     TEXT,                             -- orchestrator's full report
    selections_json TEXT,                             -- user override (NULL = report's)
    created_at      TEXT,
    updated_at      TEXT,
    merged_at       TEXT,
    merge_commit    TEXT,
    base_commit     TEXT,                             -- pre-merge HEAD: what the sprint diffed against
    auto_launch         INTEGER NOT NULL DEFAULT 0,   -- after merge, auto-start the next sprint
    next_sprint_json    TEXT,                         -- cached backlog suggestion (story_id, brief, …)
    next_sprint_launched_at TEXT                     -- when auto-launch fired (dedupe)
);

-- ── Sandbox Previews (per-team + fused-merge live views) ─────────────────────
-- Each team worktree can run its OWN live copy of the app, and the fused merge
-- gets a preview worktree at its merge commit. One row per (run, team, APP):
-- a sprint's deliverable may be a backend, a frontend, or design specs — the
-- preview reflects what the team actually changed, not whatever happens to be
-- runnable in the worktree. 'docs' rows need no process (files served by the
-- factory); 'backend'/'frontend' rows build+run on a unique localhost port,
-- started on demand (builds are the memory spike, so nothing auto-starts).
-- Lifecycle: stopped → starting → running | failed
CREATE TABLE IF NOT EXISTS previews (
    run_id      TEXT NOT NULL,
    team        TEXT NOT NULL,                 -- 'A'..'Z' or 'merged'
    app         TEXT NOT NULL DEFAULT 'backend', -- 'backend' | 'frontend' | 'docs'
    kind        TEXT NOT NULL DEFAULT 'none',  -- cargo | vite | docs | none
    label       TEXT,                          -- human label, e.g. "Backend (Rust API)"
    port        INTEGER,
    url         TEXT,
    pid         INTEGER,                       -- process-group leader pid (kill -pid to stop all)
    status      TEXT NOT NULL DEFAULT 'stopped', -- stopped|starting|running|failed
    error       TEXT,
    log_file    TEXT,
    created_at  TEXT,
    updated_at  TEXT,
    PRIMARY KEY (run_id, team, app)
);

-- ── Indexes ──────────────────────────────────────────────────────────────────

CREATE INDEX IF NOT EXISTS idx_sessions_started ON sessions(started_at DESC);
CREATE INDEX IF NOT EXISTS idx_sessions_project ON sessions(project);
CREATE INDEX IF NOT EXISTS idx_sessions_run ON sessions(run_id);
CREATE INDEX IF NOT EXISTS idx_tasks_session ON tasks(session_id);
CREATE INDEX IF NOT EXISTS idx_tasks_status ON tasks(status);
CREATE INDEX IF NOT EXISTS idx_tool_calls_session ON tool_calls(session_id);
CREATE INDEX IF NOT EXISTS idx_tool_calls_task ON tool_calls(task_id);
CREATE INDEX IF NOT EXISTS idx_tool_calls_tool ON tool_calls(tool_name);
-- Covering indexes for the analytics aggregations (tool-usage GROUP BY +
-- COUNT DISTINCT, and tool-sequences ordered per-session scan). Without these
-- the queries scan the wide rows (args_json/result_json blobs) — ~2.6s each
-- at ~1M rows; with them the aggregations are index-only (~0.3s, cached 1ms).
CREATE INDEX IF NOT EXISTS idx_tool_calls_name_dur_sid ON tool_calls(tool_name, duration_ms, session_id);
CREATE INDEX IF NOT EXISTS idx_tool_calls_sid_id_name ON tool_calls(session_id, id, tool_name);
CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id);
CREATE UNIQUE INDEX IF NOT EXISTS idx_messages_unique ON messages(session_id, seq);
CREATE INDEX IF NOT EXISTS idx_runs_sprint ON runs(sprint_id);
CREATE INDEX IF NOT EXISTS idx_runs_status ON runs(status);

-- Factory settings (key-value). yolo = auto-approve fused merges and keep the
-- sprint loop running until the parity checklist is reached.
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL DEFAULT '0');
INSERT OR IGNORE INTO settings (key, value) VALUES ('yolo', '0');