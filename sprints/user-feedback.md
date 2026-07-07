# Sprint 4 User Feedback

**Sprint:** 4 — AP Completion + PDS→AP Bridge  
**Date:** July 2026  

## Summary for Rob

Sprint 4 is complete. The AP server is verified compliant and the PDS→AP bridge is built — native posts now federate to both ATProto (firehose) and ActivityPub (delivery) followers.

### Key finding
The AP server (Sprint A) was much more complete than we thought during the party-mode discussion. All the "wiring gaps" (Accept delivery, Create enqueue, Delete federation, Undo delivery) were already implemented. The real work was building the PDS→AP bridge and verifying compliance.

### What works now
- **PDS→AP bridge**: when a user creates/deletes a post via PDS `createRecord`/`deleteRecord`, an AP Create/Delete activity is also enqueued to their AP followers
- **Actor JSON**: fully compliant with AP spec + Mastodon extensions (sharedInbox added)
- **WebFinger**: resolves handles to actor URLs correctly
- **HTTP Signatures**: RSA-SHA256 signing (Mastodon-compatible) with proper headers
- **Delivery worker**: signs and delivers with retry/backoff

### What's still needed (Sprint 5)
- **AP→PDS reverse bridge**: when an AP Create arrives in the inbox, create a PDS record (currently just stores in Postgres)
- **Conversation-coherence test**: post on ATProto → federates to AP → reply from Mastodon → appears in ATProto thread
- **Real instance interop testing**: test against actual Mastodon/GoToSocial instances

### Test results
All 8 acceptance criteria pass. 17/17 existing tests pass.

### Kanban state
- BS-1 through BS-4: Done
- BS-5 (Sprint 4: AP completion): Review — awaiting your sign-off
- BS-6 (Sprint 5: Integration): Next

### What I need from you
1. **Approve BS-5** — AP completion ready for review
2. **Approve Sprint 5 dispatch** — dual-protocol integration + conversation-coherence test is next