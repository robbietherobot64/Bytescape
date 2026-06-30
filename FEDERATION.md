# Bytescape Federation Guide

This document describes Bytescape's ActivityPub federation capabilities, policies, and known limitations.

## Supported ActivityPub Features

### Server-to-Server (S2S)

| Feature | Status | Spec Reference |
|---------|--------|----------------|
| Follow / Accept / Reject | Working | W3C AP §7.1, §7.6 |
| Create (Note) | Working | W3C AP §7.1 |
| Delete (Tombstone) | Working | W3C AP §7.4 |
| Undo (Follow, Like) | Working | W3C AP §7.12 |
| Like | Partial | W3C AP §7.5 |
| Announce (Boost) | Partial | W3C AP §7.5 |
| HTTP Signatures | Working | draft-cavage-http-signatures |
| WebFinger Discovery | Working | RFC 7033 |
| NodeInfo | Working | FEP-f1d5 |
| Shared Inbox | Working | W3C AP §7.1.3 |

### Client-to-Server (C2S)

| Feature | Status | Notes |
|---------|--------|-------|
| Outbox POST | Working | JWT authentication required |
| Create via outbox | Working | Creates post and delivers to followers |
| Delete via outbox | Working | Federates deletion |
| Follow via outbox | Working | Sends Follow activity |
| Undo via outbox | Working | Sends Undo(Follow) |

## Federation Policies

### Auto-accept Follows

Bytescape automatically accepts all incoming Follow requests. There is no approval queue.

### Post Visibility

- **public**: Federated to all followers via their inboxes
- **followers**: Not federated (local only)
- **friends**: Not federated (local only)

### Delivery Queue

Activities are delivered asynchronously via a background worker that:
- Polls the delivery queue every 30 seconds
- Signs requests with Ed25519 HTTP Signatures
- Retries failed deliveries with exponential backoff (up to 1 hour)
- Marks deliveries as failed after max retries

### HTTP Signatures

Bytescape uses Ed25519 HTTP Signatures (draft-cavage-http-signatures) for:
- Signing outbound activities delivered to remote inboxes
- Verifying inbound activities from remote servers

When verification fails (e.g., key fetch error), the activity is accepted with a warning log.

## Discovery

- **WebFinger**: `https://{domain}/.well-known/webfinger?resource=acct:{username}@{domain}`
- **NodeInfo**: `https://{domain}/.well-known/nodeinfo` → `https://{domain}/nodeinfo/2.0`
- **Actor**: `https://{domain}/@{username}`

## Contact

For federation issues, open an issue at the project repository or contact the server administrator.

## Known Limitations

- Media attachments on outbound posts are not yet federated (images/videos are dropped)
- Like and Announce (boost) are stub implementations — they are recorded locally but not delivered
- No support for actor migration (FEP-7628)
- No support for portable objects (FEP-ef61)
- No support for privacy circle federation (FEP-7502/750e)
- No relay support
- No Mastodon-compatible threading (in-reply-to handling is limited)
