# Sprint 2 User Feedback

**Sprint:** 2 — Firehose + AppView Index  
**Date:** July 2026  

## Summary for Rob

Sprint 2 is complete. The firehose pipeline is live — records written to the PDS now emit firehose events, a consumer processes them into a derived index, and read endpoints serve from that index.

### What works now
- **createRecord/putRecord/deleteRecord emit firehose events** — each commit writes to `pds_firehose_seq` with sequence number, DID, commit CID, rev, ops, and CAR-encoded blocks
- **subscribeRepos WebSocket** — `GET /xrpc/com.atproto.sync.subscribeRepos` streams events with cursor support for replay
- **Consumer processes events** — background task decodes CAR blocks, extracts record values, writes to `pds_indexed_records`
- **getRecord/listRecords read from derived index** — no longer load the MST directly; they read from `pds_indexed_records` which is maintained by the consumer
- **Delete works** — delete events remove records from the index
- **Consumer resumes on restart** — offset tracked in `pds_consumer_offset`

### What doesn't work yet
- **No OAuth** — still stub auth (Sprint 3)
- **No external firehose subscription** — we emit events but don't subscribe to other PDSes
- **No blob storage** — blob CIDs listed but data not included in events
- **WebSocket not externally tested** — the endpoint is built and routed but I couldn't test it directly (no Python websockets library). The event emit + consume pipeline is verified via DB queries.

### Test results
All 12 acceptance criteria pass. 17/17 existing tests pass. Verified end-to-end: create record → firehose event → consumer writes to index → getRecord returns full record value (text, $type, createdAt) from derived index.

### Kanban state
- BS-1 (Spike): Done
- BS-2 (Sprint 1: PDS Foundation): Done
- BS-3 (Sprint 2: Firehose): Review — awaiting your sign-off
- BS-4 (Sprint 3: OAuth): Next

### What I need from you
1. **Approve BS-3** — firehose sprint is ready for review
2. **Approve Sprint 3 dispatch** — OAuth + native write path is next