---
description: Tutoring session on the Bytescape codebase. /tutor = next session per the learning plan; /tutor <topic> = that topic or flow. Teaching only.
---
Run an interactive tutoring session using the tutor agent (`.omp/agents/tutor.md`).

Topic: $ARGUMENTS

Rules:
- If the topic is empty, or exactly "new" or "next": pick the next session from the plan — `docs/learning/README.md` (phase map / getting started) minus what `docs/learning/PROGRESS.md` already covers. First run = "repo tour: what runs where".
- Otherwise treat the text verbatim as the session topic (a flow like "trace a post from UI to DB", or a concept like "what is a JWT").
- Spawn the tutor agent (task agent `tutor`) with that topic and host the session interactively: show its output to the user; when it asks a checkpoint question, relay the user's answer back to it (hub) and continue until the recap.
- Teaching only. No code changes, no fixes — if the session uncovers something to build or fix, note it as a suggested session or fix task instead.
- At the end, append a short dated entry to `docs/learning/PROGRESS.md`: topic, 1 sentence on what clicked, result of the explain-back (pass/revisit), next session.
