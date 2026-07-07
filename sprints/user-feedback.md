# Sprint 3 User Feedback

**Sprint:** 3 — ATProto OAuth Server  
**Date:** July 2026  

## Summary for Rob

Sprint 3 is complete. The ATProto OAuth server is built and the full OAuth flow works end-to-end.

### What works now
- **OAuth metadata endpoints** — Resource Server and Authorization Server metadata at `/.well-known/`
- **PAR endpoint** — clients submit pushed authorization requests, get back `request_uri` + DPoP nonce
- **Authorization endpoint** — issues auth codes with `state` + `iss` redirect parameters
- **Token endpoint** — exchanges code for access (15min) + refresh tokens with PKCE S256 verification
- **Token refresh** — rotation works (old refresh token invalidated, new pair issued)
- **Full flow tested**: PAR → Authorize → Token → Refresh, all passing

### What doesn't work yet (deferred to post-Sprint-3)
- **Login UI** — authorization endpoint auto-approves without password verification. A proper login form is needed for production.
- **DPoP proof verification** — nonces are issued but not verified. Tokens are not yet truly DPoP-bound.
- **Access token validation on PDS endpoints** — createRecord etc. don't check OAuth tokens yet
- **Confidential client support** — no `private_key_jwt` validation
- **Token revocation endpoint** — no `/oauth/revoke`

### Test results
9 of 11 acceptance criteria pass. 2 deferred (login UI deprecation, DPoP verification). 17/17 existing tests pass. Full OAuth flow verified: PKCE S256, code exchange, token rotation, old token rejection.

### Kanban state
- BS-1 (Spike): Done
- BS-2 (Sprint 1: PDS Foundation): Done
- BS-3 (Sprint 2: Firehose): Done
- BS-4 (Sprint 3: OAuth): Review — awaiting your sign-off
- BS-5 (Sprint 4: AP completion): Next

### What I need from you
1. **Approve BS-4** — OAuth sprint ready for review
2. **Approve Sprint 4 dispatch** — AP server completion + HTTP Signature interop is next