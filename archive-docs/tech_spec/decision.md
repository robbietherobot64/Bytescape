## Decision

**Choose Option B (Hybrid Staged Migration).**

- Keep redb as active source of truth for structured item/message query paths in current release.
- Continue writing and maintaining canonical Willow paths on every `BytescapeItem`.
- Gate direct Willow crate usage behind Cargo feature flags until transitive dependency graph is stabilized.
