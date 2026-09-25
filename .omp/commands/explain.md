---
description: Plain-language explanation for a non-developer owner. /explain = explain the current change; /explain <what> = explain that thing. No code changes.
---
Explain in plain language, for a smart non-developer: $ARGUMENTS

Rules:
- If no argument was given: explain the current work — the uncommitted diff if there is one (walk every hunk: what it does, why it is there), else the change just made in this session; if nothing has changed yet, give the change brief for the current task (what, why, where in the code, risks).
- If an argument was given: explain that — a file, function, flow, error, or concept — grounded in the real code (anchor with `path:line`).
- Structure: the story first in plain words, then the code evidence. Define any jargon in one line when it first appears. Short excerpts only, never whole functions.
- End with one question the user should now be able to answer — and let them answer it.
- Explanation only. Never edit, implement, or fix anything in this mode.
