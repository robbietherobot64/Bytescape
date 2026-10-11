# Architecture

How Bytescape is built and why. This page is the public overview; the full decision
record with implementation detail lives in [`decisions.md`](./decisions.md). Code
locations for each area are listed at the bottom.

## System overview

Bytescape is an **AT Protocol** application: natively-authored content — posts, follows,
likes — is written to the user's own PDS repository first, and the app's database is a
*derived index* for those records. (Honest current state: imported archives and
community surfaces still live as app-database rows; migrating them to custom protocol
records is the architecture direction — see *Data model* below.)

```mermaid
flowchart TB
  SPA["React SPA (bytescape-frontend)"] -->|REST API| API["Rust binary (bytescape-server)"]
  API -->|signed commits / XRPC| PDS["PDS — user repositories (MST)"]
  PDS -->|firehose| CONSUMER["Firehose consumer"]
  CONSUMER --> PG[("Postgres — derived index")]
  API --> PG
  API -->|reads| APPVIEW["AppView layer (queries, search)"]
  SPA -.->|optional| OTHER["Other AT Protocol apps (Bluesky, …)"]
  PDS -.->|federates with| OTHER
```

**One Rust binary serves three roles:** the PDS (writes, signed repos), the AppView
(firehose-derived indexes and query APIs), and the REST API for the frontend. The
React SPA is a Vite app. In production, Caddy terminates TLS and serves the OAuth
client metadata as static content — deliberately independent of app uptime.

## Components at a glance

| Component | Where | Role |
|---|---|---|
| PDS layer | `bytescape-server/src/pds/` | User repositories: signed MST commits, record CRUD, did:web identities |
| Firehose consumer | `bytescape-server/src/appview/` | Ingests the network firehose into the derived index |
| REST API | `bytescape-server/src/api/` | Auth (Bluesky OAuth), import, profiles, feed, community surfaces |
| Data access | `bytescape-server/src/db/` + `migrations/` | Postgres schema and queries |
| SPA | `bytescape-frontend/src/` | Screens (Profile, Feed, Import, …), widget grid, media-first post rendering |
| Deployment | `deploy/` | Server bootstrap (Caddy, Postgres, systemd), durable OAuth metadata |

## Data model, in one paragraph

Protocol-native content — posts, follows, likes — is written to the user's PDS as AT
Protocol records and federates like any other AT Proto content. Presentation state
(widget layouts, themes, profile customization) lives in the app database by design.
Imported archive content and community surfaces (events, exchange, wall) **currently
live as app-database rows** — storing them as custom `com.bytescape.*` records is the
documented direction (AD-01), not yet the behavior. Schema details:
[`backend/database.md`](../backend/database.md).

## Architecture decisions (summary)

Full detail and rationale: [`decisions.md`](./decisions.md).

| ID | Decision | Why, in one line |
|---|---|---|
| AD-00 | AT Protocol only — no ActivityPub/Mastodon | Be the best AT Proto app rather than a mediocre multi-protocol one; external bridges cover the rest |
| AD-01 | PDS-first writes; Postgres is a derived index | Data portability is the product; the database can always be rebuilt from the firehose |
| AD-01b | Two hosting paths: Bytescape-hosted (`did:web`) and Bluesky-hosted (`did:plc`) | Users bring an existing identity or start here — same code path either way |
| AD-01c | Reuse existing community lexicons where they exist | Interoperate with the ecosystem (events, RSVPs) instead of inventing private formats |
| AD-01d | Chat: Bluesky DMs first, Roomy-style groups second | Best-in-class 1:1 without new protocol surface; group spaces follow the portability axis |
| AD-02 | Single binary, clear module boundaries | One deployable for a small team; boundaries enforced by module layout |
| AD-03 | `did:web` identities for Bytescape-hosted users (for now) | Operationally simple; `did:plc` remains open as a later option |
| AD-04 | Error handling conventions (typed API errors, no silent failures) | Predictable client behavior and debuggable operations |
| AD-05 | Testing strategy: verification by exercised evidence | Builds green is necessary, not sufficient — changed behavior is demonstrated |
| AD-06 | Dependency choices (vendored `rsky` crates for repo/MST) | Battle-tested AT Proto internals without maintaining a full PDS implementation |

*(AD-01c and AD-01d were added as the ecosystem matured — Spaces alpha and the
messaging fork of 2026-10-10. Product-level decisions — monetization, labeler
posture, platform priority — live in `VISION.md` and `DECISIONS.md`, not here.)*

## Related documents

- `VISION.md` — what we're building and why (product truth)
- `wiki/product/mvp-scope.md` — what ships next, and the shelf gates
- `wiki/backend/database.md` — schema reference
- `wiki/design/screens/` — per-screen design specs
- `docs/README.md` — the project map (tools, process, how to run)
