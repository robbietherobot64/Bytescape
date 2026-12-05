# Bytescape Control Tower

## Quick Start

```bash
cd /home/korendian/Bytescape
python3 kanban-server.py &
# Open http://localhost:8472
```

## Architecture

```
kanban-server.py          ← Python HTTP backend (port 8472)
  ├── serves kanban-viewer.html
  ├── REST API for card operations
  └── reads/writes .kanban/data.json

kanban-viewer.html        ← Three-tab frontend
  ├── Board               ← Original kanban view (expandable cards)
  ├── Control Tower       ← Review queue with approve/reject
  └── Mission Control     ← Dispatch tasks to agents
```

## Board Tab

- **Click any card** to expand/collapse and read its description
- **Sprint doc links** (📄 Sprint N) open a rendered markdown modal
- **Show Archived** toggles visibility of completed/archived cards
- Cards auto-refresh every 30 seconds

## Control Tower Tab

For reviewing cards in **Review** or **In Progress** columns.

| Action | What it does |
|--------|-------------|
| **✓ Approve** | Moves card to next column (Review → Done, In Progress → Review) |
| **✗ Reject** | Opens feedback textarea → moves card back one column with feedback appended to description |

**Workflow:**
1. Open Control Tower tab
2. Review cards in the left panel
3. Click Approve or Reject on each card
4. Recently reviewed cards appear in the right panel

## Mission Control Tab

For dispatching Todo cards to executor agents.

| Action | What it does |
|--------|-------------|
| **Select agent** | Choose backend-executor, frontend-executor, or code-review |
| **⚡ Dispatch** | Records dispatch request to `.kanban/actions.json` |

**Workflow:**
1. Open Mission Control tab
2. See all Todo cards ready for dispatch
3. Select agent from dropdown
4. Click Dispatch
5. Dispatch history appears in the right panel

## REST API

All endpoints accept/return JSON. CORS enabled for localhost.

| Method | Endpoint | Body | Description |
|--------|----------|------|-------------|
| GET | `/api/board` | — | Full board data |
| GET | `/api/actions` | — | Dispatch log |
| POST | `/api/move-card` | `{card_id, column}` | Move card to column |
| POST | `/api/update-card` | `{card_id, updates: {title, description, priority, ...}}` | Update card fields |
| POST | `/api/archive-card` | `{card_id}` | Archive a card |
| POST | `/api/dispatch` | `{card_id, agent, notes}` | Log dispatch request |
| POST | `/api/status` | `{card_id, status, message}` | Log status update |

**Example:**
```bash
# Move card to Done
curl -X POST http://localhost:8472/api/move-card \
  -H "Content-Type: application/json" \
  -d '{"card_id": "abc-123", "column": "Done"}'

# Update card description
curl -X POST http://localhost:8472/api/update-card \
  -H "Content-Type: application/json" \
  -d '{"card_id": "abc-123", "updates": {"description": "New description"}}'
```

## Server Management

```bash
# Start
python3 kanban-server.py &

# Stop
kill $(cat /tmp/kanban-server.pid)

# Logs
cat /tmp/kanban-server.log
```

## File Structure

```
.kanban/
  ├── data.json        ← Board data (cards, columns, sprints)
  └── actions.json     ← Dispatch requests and status updates
kanban-server.py       ← Backend server
kanban-viewer.html     ← Frontend UI
start-kanban-viewer.sh ← Start script
```

---

# Agent Guide

## For Executor Subagents (backend-executor, frontend-executor)

When you receive a task from the PM agent:

1. **Read the sprint doc** at `sprints/N-sprint-name.md`
2. **Check kanban** for your assigned card via API:
   ```bash
   curl -s http://localhost:8472/api/board | python3 -c "
   import json,sys; d=json.load(sys.stdin)
   for c in d.get('data',{}).get('cards',[]):
       if 'YOUR_CARD_TITLE' in (c.get('title','')):
           print(c['id'], c['status'])
   "
   ```
3. **Move card to In Progress** when you start:
   ```bash
   curl -X POST http://localhost:8472/api/move-card \
     -H "Content-Type: application/json" \
     -d '{"card_id": "CARD_ID", "column": "In Progress"}'
   ```
4. **Move card to Review** when done:
   ```bash
   curl -X POST http://localhost:8472/api/move-card \
     -H "Content-Type: application/json" \
     -d '{"card_id": "CARD_ID", "column": "Review"}'
   ```
5. **Log status** if you hit issues:
   ```bash
   curl -X POST http://localhost:8472/api/status \
     -H "Content-Type: application/json" \
     -d '{"card_id": "CARD_ID", "status": "failed", "message": "Error details"}'
   ```

## For PM Agent

### Daily Workflow

1. **09:00 — Triage:** Open Control Tower, review overnight cards, approve/reject
2. **10:00 — Dispatch:** Open Mission Control, dispatch Todo cards to agents
3. **14:00 — Review:** Check Review column, approve or reject with feedback
4. **16:00 — Sync:** Update ROADMAP.md with completed work

### Creating Cards

```bash
# Use kanban MCP tools (via OpenCode agent)
kanban_tool_create_card(
  board="Bytescape",
  column="Todo",
  title="[Sprint N] Task description",
  priority="High",
  description="Detailed acceptance criteria..."
)
```

### Moving Cards

```bash
kanban_tool_move_card("CARD_ID", "In Progress")
kanban_tool_move_card("CARD_ID", "Review")
kanban_tool_move_card("CARD_ID", "Done")
```

### Reading Board State

```bash
# Via API
curl -s http://localhost:8472/api/board | python3 -m json.tool

# Via kanban CLI
kanban .kanban/data.json
```

## Card Lifecycle

```
Backlog → Todo → In Progress → Review → Done
                                    ↓
                              (approve or reject)
                                    ↓
                              Done  or  back to In Progress
```

## Sprint Doc Links

Cards referencing "Sprint N" automatically get clickable links in the viewer. These open a rendered markdown modal showing the sprint post-mortem document.

## Dispatch Log

All dispatch requests are logged to `.kanban/actions.json`. The PM agent can review this to track which agents were assigned what tasks and when.
