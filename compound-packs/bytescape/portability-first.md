---
title: Data storage choices must document their portability implications
applies_when:
  - choosing where to persist user data (protocol record vs application database)
  - adding profile, content, or graph storage
tags: [atproto, portability, architecture]
---

Identity portability is a product axis (VISION). Content meant to travel with a user
lives as AT Protocol records; presentation state (widget layouts, themes) may live in
the app database — but every such choice is a documented decision with its portability
consequence stated, not a default drift. Do not quietly move portable data into
app-owned tables.
