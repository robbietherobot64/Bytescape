---
title: Nothing is done without exercised evidence
applies_when:
  - finishing or reporting any code change
  - declaring a bug fixed or a feature complete
tags: [verification, quality]
---

Verification is part of done (hands-on protocol): builds green is necessary, not
sufficient. UI changes get real-browser proof of the changed surface; bugs get a
before/after reproduction; the demo path runs front to back. "It compiles" and "tests
pass" are not evidence that the user-visible behavior works.
