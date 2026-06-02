#!/usr/bin/env node
/**
 * migrate-to-magic-context.js
 *
 * Reads all past Bytescape OpenCode sessions from the OpenCode SQLite DB,
 * reconstructs conversations, extracts key decisions/facts using the local
 * LLM (LM Studio / Qwen3-8B), and writes them into Magic Context's memory
 * store so they appear in <session-history> from day one.
 *
 * Usage:
 *   node scripts/migrate-to-magic-context.js
 *
 * Requires: better-sqlite3 (installed), LM Studio running on localhost:1234
 */

const path = require("node:path");
const fs = require("node:fs");
const Database = require("better-sqlite3");

// ── Configuration ──────────────────────────────────────────────────────

const OPENCODE_DB = path.join(
  process.env.HOME,
  ".local/share/opencode/opencode.db",
);

const MAGIC_CONTEXT_DB = path.join(
  process.env.HOME,
  ".local/share/cortexkit/magic-context/context.db",
);

const PROJECT_PATH = process.env.HOME + "/Bytescape";
const PROJECT_ID = "bec1d8bdd2ad8e1435e034ce0faceb2dcd3d5b98";

const LM_STUDIO_BASE = "http://localhost:1234/v1";
const LM_CHAT_URL = LM_STUDIO_BASE + "/chat/completions";
const LM_MODEL = "qwen/qwen3-4b";

// Sessions with fewer than this many user+assistant messages are skipped
const MIN_MESSAGES_PER_SESSION = 3;

// Chunk size: how many sessions to send in one LLM call
const SESSIONS_PER_CHUNK = 1;

// Categories for extracted memories
const CATEGORIES = [
  "ARCHITECTURE_DECISIONS",
  "CONSTRAINTS",
  "CONFIG_DEFAULTS",
  "NAMING",
  "USER_PREFERENCES",
  "USER_DIRECTIVES",
  "ENVIRONMENT",
  "WORKFLOW_RULES",
  "KNOWN_ISSUES",
];

// ── Helpers ────────────────────────────────────────────────────────────

function opencodeDb() {
  return new Database(OPENCODE_DB, { readonly: true });
}

function normalizeHash(content) {
  // Simple hash function matching Magic Context's deterministic logic
  let hash = 0;
  for (let i = 0; i < content.length; i++) {
    const char = content.charCodeAt(i);
    hash = ((hash << 5) - hash) + char;
    hash |= 0;
  }
  return Math.abs(hash).toString(36).padStart(8, "0");
}

async function callLmStudio(prompt) {
    const response = await fetch(LM_CHAT_URL, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      model: LM_MODEL,
      messages: [
        {
          role: "system",
          content: `You are a codebase memory extraction assistant. Read conversation transcripts and extract permanent knowledge items.

For each distinct piece of knowledge found, output a JSON object with:
- "category": one of ${JSON.stringify(CATEGORIES)}
- "content": a concise, standalone statement (2-3 sentences max)
- "session_title": the session title this was found in

Output ONLY a JSON array of objects. If nothing useful is found, output [].`,
        },
        { role: "user", content: prompt },
      ],
      temperature: 0.1,
      max_tokens: 4096,
    }),
  });

  if (!response.ok) {
    const text = await response.text();
    throw new Error(`LM Studio API error ${response.status}: ${text}`);
  }

  const data = await response.json();
  return data.choices?.[0]?.message?.content || "";
}

function extractJsonArray(text) {
  // Try to find and parse a JSON array in the response
  const start = text.indexOf("[");
  const end = text.lastIndexOf("]");
  if (start === -1 || end === -1 || end <= start) return [];
  try {
    return JSON.parse(text.slice(start, end + 1));
  } catch {
    return [];
  }
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

// ── Step 1: Read all Bytescape sessions ──────────────────────────────

function getSessions(db) {
  const rows = db
    .prepare(
      `SELECT id, title, time_created, time_updated, tokens_input, tokens_output
       FROM session
       WHERE project_id = ?
       ORDER BY time_created ASC`,
    )
    .all(PROJECT_ID);

  console.log(`Found ${rows.length} sessions for Bytescape`);
  return rows;
}

// ── Step 2: Reconstruct conversation for a session ───────────────────

function getConversationText(db, sessionId, sessionTitle) {
  // Get all messages ordered by time
  const messages = db
    .prepare(
      `SELECT m.id, m.time_created, m.data as msg_data
       FROM message m
       WHERE m.session_id = ?
       ORDER BY m.time_created ASC`,
    )
    .all(sessionId);

  if (messages.length < MIN_MESSAGES_PER_SESSION) return null;

  let lines = [`## Session: ${sessionTitle}`];

  for (const msg of messages) {
    let msgData;
    try {
      msgData = JSON.parse(msg.msg_data);
    } catch {
      continue;
    }

    const role = msgData.role;

    // Get parts for this message
    const parts = db
      .prepare(
        `SELECT p.data FROM part p WHERE p.message_id = ? ORDER BY p.time_created ASC`,
      )
      .all(msg.id);

    if (role === "user") {
      const textParts = parts
        .map((p) => {
          try {
            const d = JSON.parse(p.data);
            return d.type === "text" ? d.text : null;
          } catch {
            return null;
          }
        })
        .filter(Boolean);
      if (textParts.length > 0) {
        lines.push(`User: ${textParts.join("\n").slice(0, 800)}`);
      }
    } else if (role === "assistant") {
      // Extract text and reasoning from assistant parts
      const textParts = [];
      const reasoningParts = [];
      for (const p of parts) {
        try {
          const d = JSON.parse(p.data);
          if (d.type === "text") textParts.push(d.text);
          else if (d.type === "reasoning") reasoningParts.push(d.text);
        } catch {
          /* skip */
        }
      }
      if (textParts.length > 0 || reasoningParts.length > 0) {
        const reasoning = reasoningParts.join(" ").slice(0, 200);
        const text = textParts.join("\n").slice(0, 800);
        lines.push(
          `Assistant: ${reasoning ? `[reasoning: ${reasoning}] ` : ""}${text}`,
        );
      }
    }
  }

  // Skip sessions with no real conversation
  const userLines = lines.filter((l) => l.startsWith("User:"));
  const assistantLines = lines.filter((l) => l.startsWith("Assistant:"));
  if (userLines.length < 1 || assistantLines.length < 1) return null;

  return lines.join("\n");
}

// ── Step 3: Send sessions to LLM for memory extraction ──────────────

const SYSTEM_PROMPT = `Extract permanent, project-wide knowledge from these OpenCode session transcripts.

Focus on:
- Architecture decisions (framework choices, patterns, data flow)
- Naming conventions and coding standards
- User preferences (communication style, formatting, review preferences)
- Environment configuration (ports, tools, deployment)
- Workflow rules (how work is structured, sprint process)
- Known issues and constraints
- Configuration defaults

For each distinct piece of knowledge, output one memory object.
Be specific and actionable. Avoid vague statements.
Skip one-off task instructions and debugging sessions.`;

// Max chars of conversation text per LLM call.
// Leaves room for system prompt (~200 tokens) + response (4096 tokens) in 32K context.
// Rough estimate: 1 token ≈ 4 chars → 24000 tokens * 4 = 96000 chars.
const MAX_CONV_CHARS_PER_CALL = 96000;

async function extractMemoriesFromConversations(conversations) {
  async function callOnce(prompt) {
    let lastError;
    for (let attempt = 0; attempt < 3; attempt++) {
      try {
        const result = await callLmStudio(prompt);
        const memories = extractJsonArray(result);
        if (!Array.isArray(memories)) {
          console.log("  LLM returned non-array, retrying...");
          continue;
        }
        return memories.filter(
          (m) => m.category && m.content && CATEGORIES.includes(m.category),
        );
      } catch (err) {
        lastError = err;
        console.log(`  LLM call failed (attempt ${attempt + 1}): ${err.message}`);
        await sleep(5000 * (attempt + 1));
      }
    }
    throw lastError || new Error("LLM call failed after 3 attempts");
  }

  // Build batches. Each batch fits within MAX_CONV_CHARS_PER_CALL.
  // If a single conversation is too long, split it into multiple batches.
  const batches = [];
  for (const conv of conversations) {
    if (conv.text.length <= MAX_CONV_CHARS_PER_CALL) {
      // Fits as-is
      batches.push([conv]);
    } else {
      // Split into chunks at message boundaries
      const parts = conv.text.split("\n");
      let chunk = [];
      let chunkLen = 0;
      const prefix = `## Session: ${conv.sessionTitle}\n`;
      for (const part of parts) {
        const partLen = part.length + 1; // +1 for newline
        const overhead = chunk.length === 0 ? prefix.length : 0;
        if (chunkLen + overhead + partLen > MAX_CONV_CHARS_PER_CALL && chunk.length > 0) {
          batches.push([{
            sessionTitle: conv.sessionTitle + " (part)",
            text: prefix + chunk.join("\n"),
          }]);
          chunk = [];
          chunkLen = 0;
        }
        chunk.push(part);
        chunkLen += partLen;
      }
      if (chunk.length > 0) {
        batches.push([{
          sessionTitle: conv.sessionTitle + " (part)",
          text: prefix + chunk.join("\n"),
        }]);
      }
    }
  }

  // Process each batch
  const allMemories = [];
  for (let i = 0; i < batches.length; i++) {
    const batch = batches[i];
    if (batches.length > 1) {
      console.log(`    [sub-chunk ${i + 1}/${batches.length}]`);
    }
    const prompt = `${SYSTEM_PROMPT}\n\nConversations:\n${batch.map((c) => c.text).join("\n\n---\n\n")}`;
    const memories = await callOnce(prompt);
    allMemories.push(...memories);
  }
  return allMemories;
}

// ── Step 4: Write memories to Magic Context DB ───────────────────────

function createMagicContextDb() {
  const dir = path.dirname(MAGIC_CONTEXT_DB);
  if (!fs.existsSync(dir)) {
    fs.mkdirSync(dir, { recursive: true });
  }

  const db = new Database(MAGIC_CONTEXT_DB);

  // Create the core tables the plugin needs (subset of initializeDatabase)
  db.exec(`
    CREATE TABLE IF NOT EXISTS memories (
      id INTEGER PRIMARY KEY AUTOINCREMENT,
      project_path TEXT NOT NULL,
      category TEXT NOT NULL,
      content TEXT NOT NULL,
      normalized_hash TEXT NOT NULL,
      source_session_id TEXT,
      source_type TEXT DEFAULT 'historian',
      seen_count INTEGER DEFAULT 1,
      retrieval_count INTEGER DEFAULT 0,
      first_seen_at INTEGER NOT NULL,
      created_at INTEGER NOT NULL,
      updated_at INTEGER NOT NULL,
      last_seen_at INTEGER NOT NULL,
      last_retrieved_at INTEGER,
      status TEXT DEFAULT 'active',
      expires_at INTEGER,
      verification_status TEXT DEFAULT 'unverified',
      verified_at INTEGER,
      superseded_by_memory_id INTEGER,
      merged_from TEXT,
      metadata_json TEXT,
      UNIQUE(project_path, category, normalized_hash)
    );

    CREATE INDEX IF NOT EXISTS idx_memories_project_status_category
      ON memories(project_path, status, category);

    CREATE TABLE IF NOT EXISTS memory_embeddings (
      memory_id INTEGER PRIMARY KEY REFERENCES memories(id) ON DELETE CASCADE,
      embedding BLOB NOT NULL,
      model_id TEXT
    );

    CREATE VIRTUAL TABLE IF NOT EXISTS memories_fts USING fts5(
      content,
      category,
      content='memories',
      content_rowid='id',
      tokenize='porter unicode61'
    );

    CREATE TRIGGER IF NOT EXISTS memories_ai AFTER INSERT ON memories BEGIN
      INSERT INTO memories_fts(rowid, content, category) VALUES (new.id, new.content, new.category);
    END;

    CREATE TRIGGER IF NOT EXISTS memories_ad AFTER DELETE ON memories BEGIN
      INSERT INTO memories_fts(memories_fts, rowid, content, category)
      VALUES ('delete', old.id, old.content, old.category);
    END;

    CREATE TRIGGER IF NOT EXISTS memories_au AFTER UPDATE ON memories BEGIN
      INSERT INTO memories_fts(memories_fts, rowid, content, category)
      VALUES ('delete', old.id, old.content, old.category);
      INSERT INTO memories_fts(rowid, content, category) VALUES (new.id, new.content, new.category);
    END;

    CREATE TABLE IF NOT EXISTS schema_migrations (
      version INTEGER PRIMARY KEY,
      description TEXT NOT NULL,
      applied_at INTEGER NOT NULL
    );
  `);

  return db;
}

function insertMemory(db, memory) {
  const now = Date.now();
  const hash = normalizeHash(memory.content);

  try {
    const stmt = db.prepare(`
      INSERT OR IGNORE INTO memories
        (project_path, category, content, normalized_hash, source_type,
         seen_count, retrieval_count, first_seen_at, created_at, updated_at,
         last_seen_at, status, verification_status)
      VALUES (?, ?, ?, ?, 'historian', 1, 0, ?, ?, ?, ?, 'permanent', 'verified')
    `);

    const result = stmt.run(
      PROJECT_PATH,
      memory.category,
      memory.content,
      hash,
      now,
      now,
      now,
      now,
    );

    if (result.changes > 0) {
      return { inserted: true, id: Number(result.lastInsertRowid) };
    }
    return { inserted: false };
  } catch (err) {
    console.error(`  Failed to insert memory: ${err.message}`);
    return { inserted: false, error: err.message };
  }
}

// ── Main ─────────────────────────────────────────────────────────────

async function main() {
  console.log("=== Magic Context Memory Migration ===\n");
  console.log(`OpenCode DB: ${OPENCODE_DB}`);
  console.log(`Magic Context DB: ${MAGIC_CONTEXT_DB}`);
  console.log(`Project: ${PROJECT_PATH}`);
  console.log(`LLM: ${LM_CHAT_URL} (${LM_MODEL})\n`);

  // Verify LM Studio is running
  console.log("Checking LM Studio...");
  try {
    const res = await fetch(`${LM_STUDIO_BASE}/models`);
    if (!res.ok) throw new Error(`Status ${res.status}`);
    const models = await res.json();
    const hasModel = models.data?.some((m) => m.id === LM_MODEL);
    console.log(
      `  LM Studio OK. Model "${LM_MODEL}" ${hasModel ? "loaded" : "NOT found (but should still work)"}\n`,
    );
  } catch (err) {
    console.error(
      `  ERROR: Cannot reach LM Studio at ${LM_CHAT_URL}. Is it running?\n  ${err.message}\n`,
    );
    process.exit(1);
  }

  // Open the OpenCode DB (readonly)
  let ocDb;
  try {
    ocDb = opencodeDb();
  } catch (err) {
    console.error(`ERROR: Cannot open OpenCode DB: ${err.message}`);
    process.exit(1);
  }

  // Get all sessions
  const sessions = getSessions(ocDb);
  const totalSessions = sessions.length;

  // Reconstruct conversations
  console.log("Reconstructing conversations...");
  const conversations = [];
  for (const [i, session] of sessions.entries()) {
    const text = getConversationText(ocDb, session.id, session.title);
    if (text) {
      conversations.push({
        sessionId: session.id,
        title: session.title,
        text,
        tokenCount: (session.tokens_input || 0) + (session.tokens_output || 0),
      });
    }
    if ((i + 1) % 20 === 0) {
      console.log(`  Processed ${i + 1}/${totalSessions} sessions`);
    }
  }

  console.log(
    `\nFound ${conversations.length} sessions with meaningful content\n`,
  );

  // Close OpenCode DB
  ocDb.close();

  // Open / create Magic Context DB
  const mcDb = createMagicContextDb();
  let totalInserted = 0;
  let totalAttempted = 0;

  // Process in chunks
  for (let i = 0; i < conversations.length; i += SESSIONS_PER_CHUNK) {
    const chunk = conversations.slice(i, i + SESSIONS_PER_CHUNK);
    const chunkNum = Math.floor(i / SESSIONS_PER_CHUNK) + 1;
    const totalChunks = Math.ceil(conversations.length / SESSIONS_PER_CHUNK);

    console.log(
      `\n--- Chunk ${chunkNum}/${totalChunks} (sessions ${i + 1}-${Math.min(i + SESSIONS_PER_CHUNK, conversations.length)}) ---`,
    );
    console.log(
      `  Topics: ${chunk.map((c) => c.title.slice(0, 50)).join(" | ")}`,
    );

    try {
      const memories = await extractMemoriesFromConversations(chunk);
      console.log(`  LLM returned ${memories.length} memories`);

      for (const mem of memories) {
        totalAttempted++;
        const result = insertMemory(mcDb, mem);
        if (result.inserted) {
          totalInserted++;
        }
      }
    } catch (err) {
      console.error(`  Chunk ${chunkNum} failed: ${err.message}`);
    }

    // Brief pause between chunks to let the model breathe
    await sleep(2000);
  }

  // Summary
  console.log("\n=== Migration Complete ===");
  console.log(`Processed: ${conversations.length} sessions in ${Math.ceil(conversations.length / SESSIONS_PER_CHUNK)} chunks`);
  console.log(`Memories extracted: ${totalAttempted}`);
  console.log(`Memories inserted (new): ${totalInserted}`);

  // Show what we have
  const count = mcDb
    .prepare("SELECT COUNT(*) as c FROM memories WHERE project_path = ?")
    .get(PROJECT_PATH);
  console.log(`Total memories in DB: ${count.c}`);

  const byCategory = mcDb
    .prepare(
      `SELECT category, COUNT(*) as c FROM memories
       WHERE project_path = ? AND status IN ('active', 'permanent')
       GROUP BY category ORDER BY c DESC`,
    )
    .all(PROJECT_PATH);
  console.log("\nBy category:");
  for (const row of byCategory) {
    console.log(`  ${row.category}: ${row.c}`);
  }

  mcDb.close();
  console.log("\nDone! Restart OpenCode to see your migrated memories.");
}

main().catch((err) => {
  console.error("Fatal error:", err);
  process.exit(1);
});
