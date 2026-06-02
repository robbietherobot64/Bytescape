---
name: sprint-executor
description: Execute a sprint from a sprint doc — read doc, create kanban cards, implement, verify, report
---

# Sprint Execution Workflow

## 1. Read the sprint doc

Read the sprint doc at `sprints/<N><a|b>-sprint-<name>.md`. Understand:
- Target scope (backend or frontend)
- Background context
- Required changes (numbered, with file paths)
- Verification steps
- Boundaries (what NOT to do)

## 2. Create kanban cards

Use the kanban MCP to create cards for each task:

```
kanban_tool_create_card({
  board: "Bytescape",
  column: "Todo",
  title: "...",
  description: "..."
})
```

## 3. Implement changes

Follow the sprint doc exactly. For each numbered change:
1. Read the file first
2. Understand surrounding context
3. Make the change
4. Move the kanban card to "In Progress"

## 4. Verify

Run the verification commands listed in the sprint doc. Typically:

For backend:
```
cd bytescape-server && cargo clippy && cargo test
```

For frontend:
```
cd bytescape-frontend && npx tsc --noEmit
```

## 5. Move to Review

Move all cards to "Review".

## 6. Report back

Return a summary of:
- Every file changed
- Outcome of each verification step
- Any deviations from the sprint doc (with justification)
