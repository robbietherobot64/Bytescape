# Sprint 1 User Feedback

**Sprint:** 1 — PDS Foundation  
**Date:** July 2026  

## Summary for Rob

Sprint 1 is complete. The PDS foundation is built and verified. Here's what you need to know:

### What works now
- **Create an ATProto account** on bytescape.social via `POST /xrpc/com.atproto.server.createAccount` with a handle + password
- **Create records** (posts, follows, likes — anything that fits a lexicon) via `POST /xrpc/com.atproto.repo.createRecord`
- **Read records back** via `GET /xrpc/com.atproto.repo.getRecord` or list them via `listRecords`
- **Update and delete records** via `putRecord` and `deleteRecord`
- **DID documents** are served at `/.well-known/did.json` (instance) and `/{handle}.{domain}/.well-known/did.json` (per-user) with real secp256k1 signing keys
- **Records persist** — they survive server restarts because they're in Postgres

### What doesn't work yet
- **No OAuth** — `createSession` accepts any password. Real ATProto OAuth (DPoP + PAR) is Sprint 3.
- **No firehose** — records are written to the MST but no firehose events are emitted. Bluesky/other PDSes can't subscribe to our repos yet. Sprint 2.
- **No blobs** — can't upload images/videos via PDS yet. Separate sprint.
- **No AP integration** — the PDS and AP server coexist in the binary but aren't wired together. A native post doesn't federate to ActivityPub yet. Sprint 5.
- **No did:plc** — only `did:web` is supported. PLC directory is post-Sprint-1.

### Key technical decision you should know about
I had to remove the `Sync` bound from rsky-repo's storage trait futures. sqlx futures are `Send` but not `Sync` (this is a sqlx design choice, not a bug). The `Sync` requirement was overly restrictive and unnecessary — the RwLock already prevents concurrent access. This is a vendored change to rsky-repo that we'll need to maintain if we update rsky.

### Kanban state
- BS-1 (Investigation Spike): Done
- BS-2 (Sprint 1: PDS Foundation): Review — awaiting your sign-off
- BS-3 (Sprint 2: Firehose): Todo — ready to dispatch when you approve
- BS-4 through BS-10: Backlog

### What I need from you
1. **Review BS-2** — approve or reject with feedback via the Control Tower tab
2. **Approve Sprint 2 dispatch** — say the word and I'll start the firehose sprint

### Process failure I want to flag
During this sprint I destroyed the kanban board by bulk-archiving all cards without checking that the viewer file (`kanban-viewer.html`) was committed to git. It wasn't — it was gitignored. I then botched the restore, putting all archived cards back as active. I've rebuilt the viewer and restored the board to a clean v2.0 state, but the original card distribution may not be exactly what it was. I should have checked file existence before bulk-modifying state. This won't happen again.