---
title: On AT Protocol, moderation is labeling plus presentation-layer filtering
applies_when:
  - building moderation, reporting, or content-visibility features
  - designing any "remove this content" flow
tags: [atproto, moderation, architecture]
---

Records cannot be deleted from other users' repos. Moderation therefore works through
labels and client-side presentation filtering (VISION). Do not design flows that assume
platform-side deletion of others' records. Moderation layer precedes commerce features;
groups are the hardest surface and stay last.
