# Bytescape Wiki

**Import your history, find your friends, own your presence.** An AT Protocol social
platform for walled-garden refugees — people leaving Facebook and Instagram who want a
feature-rich home on the open web.

This wiki is the public-facing reference for how the project works. Product truth and
current status live in the repo root: [`VISION.md`](../VISION.md) (what we're building),
[`STATUS.md`](../STATUS.md) (current phase), [`DECISIONS.md`](../DECISIONS.md) (decision
log).

## Browse

| Topic | Page | What it covers |
|---|---|---|
| Product overview | [Getting started](getting-started/overview.md) | What Bytescape is, who it's for |
| Architecture | [Architecture](architecture/README.md) | System design, components, decisions summary |
| Decision record | [Architecture decisions](architecture/decisions.md) | Full AD-00…AD-06 detail with rationale |
| Ship gates | [MVP scope & shelf](product/mvp-scope.md) | What ships next, density-based unlock gates |
| Screen designs | [Design screens](design/screens/README.md) | Per-screen specs (profile, feed, import, …) |
| Database | [Backend/database](backend/database.md) | Schema reference |
| Project guide | [`docs/README.md`](../docs/README.md) | Where everything lives, tools, how to run |

## The product in one paragraph

Bytescape lets you **import** your Facebook/Instagram archive, **reconnect** with friends
through two-way archive matching, and **customize** a profile worth showing — on a feed
you control, with truthful provenance and no engagement-maximizing algorithm. It runs on
AT Protocol: your content lives in your own PDS repository and federates with the wider
network. Design principles and the success ladder: `VISION.md`.

## How to run it

Local: Postgres + `cargo run` (server, :8080) + `npm run dev` (frontend, :1420).
Details and production deployment: [`docs/README.md`](../docs/README.md).
