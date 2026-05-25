# Bytescape Sprint Protocol

**File location:** `sprints/05-sprint-protocol.md`  
**Purpose:** Permanent record of the sprint cycle process. Read this at the start of every sprint.

---

## 1. Sprint Cycle

Every sprint follows this exact sequence:

```
Phase A: Q&A Brainstorm (mandatory)
Phase B: Implementation
Phase C: Review + Demo
Phase D: Q&A Post-Mortem (mandatory)
```

## 2. Phase A — Q&A Brainstorm (Must happen before ANY code)

Before writing a single line of code for any sprint, the architect must:

1. Read this protocol file
2. Read the current ROADMAP.md to understand where we are
3. Draft a set of questions about the scope of the sprint
4. Present them to the user
5. Wait for user answers before proceeding

### Question format:
- Open-ended: "What is your vision for X?"
- Specific: "Do you prefer A or B for Y?"
- Boundary-finding: "What is NOT in scope for this sprint?"

### Who asks questions:
The architect initiates the Q&A. The user should not have to drive this process.

## 3. Phase D — Q&A Post-Mortem (Must happen after EVERY sprint)

After each sprint completes, the architect must:

1. Open a document in `sprints/` for the post-mortem
2. Present:
   - What was built
   - What decisions were made
   - What is NOT working yet
   - What was learned
3. Ask at least 3 questions:
   - "What did you think of the result?"
   - "What should we change about the process?"
   - "What should the next sprint focus on?"
4. Wait for user feedback before starting the next sprint

## 4. Documentation Requirements

- ROADMAP.md must be updated at the end of every sprint
- `sprints/user-feedback.md` must be presented to the user at the end of every sprint for testing sign-off
- Sub-agents must read the relevant section of the checklist before modifying code to avoid regressions
- New sprint scope is determined by Phase A Q&A, not assumed
- No parallel sprints without explicit user approval
- Never assume the user wants what was built before — ask first

## 5. Golden Rules

1. **Stop and ask questions.** If unsure, ask.
2. **Don't assume scope.** Every sprint needs explicit boundary agreement.
3. **Don't skip Phase A.** No Q&A = no sprint.
4. **Don't skip Phase D.** No post-mortem = sprint not finished.
5. **ROADMAP is the source of truth.** Update it every sprint.
