# AP_DELIVERY Protocol Extension Design Note

## Context

Sprint v29 task B29-9 extends the `bytescape/1.0` P2P protocol with an `AP_DELIVERY` message type, enabling two Bytescape peers to federate ActivityPub activities over Iroh QUIC without any external server.

## Current Protocol Structure

`protocol.rs` uses a string-based request envelope:

```rust
pub struct ProtocolRequest {
    pub request: String,       // "PING", "PROFILE_EXCHANGE", "CHAT_MESSAGE", "FEED_REQUEST"
    pub profile: Option<PeerProfile>,
    pub message: Option<ChatMessagePayload>,
    pub feed_params: Option<FeedRequestParams>,
}
```

## Proposed AP_DELIVERY Addition

### Option A: Extend ProtocolRequest (Recommended)

Add an `ap_activity` field to the existing `ProtocolRequest`:

```rust
pub struct ProtocolRequest {
    pub request: String,       // "PING", "PROFILE_EXCHANGE", "CHAT_MESSAGE", "FEED_REQUEST", "AP_DELIVERY"
    pub profile: Option<PeerProfile>,
    pub message: Option<ChatMessagePayload>,
    pub feed_params: Option<FeedRequestParams>,
    pub ap_activity: Option<String>,  // NEW: JSON-serialized AP activity
}
```

**Pros:** Minimal change, backward compatible (existing peers ignore unknown fields via `#[serde(default)]`), consistent with existing pattern.
**Cons:** `ProtocolRequest` grows with each new message type.

### Option B: New Enum (Future Refactor)

Replace string-based dispatch with a proper enum:

```rust
pub enum ProtocolRequest {
    Ping { profile: PeerProfile },
    ProfileExchange { profile: PeerProfile },
    ChatMessage { profile: PeerProfile, message: ChatMessagePayload },
    FeedRequest { profile: PeerProfile, params: FeedRequestParams },
    ApDelivery { profile: PeerProfile, activity: String },
}
```

**Pros:** Type-safe, self-documenting, compiler-enforced exhaustiveness.
**Cons:** Breaking change — requires coordinated update on all peers. Defer to a future refactor sprint.

**Recommendation:** Use Option A for v29. Plan Option B for a protocol v2 refactor.

## Size Considerations

**Current limit:** `MAX_REQUEST_BYTES = 65_536` (64 KiB)

**AP activity sizes:**
- Typical `Create(Note)`: 1-5 KB
- `Create(Note)` with attachments: 5-20 KB
- `Announce` with embedded object: 10-50 KB
- Edge case: `Create(Page)` with full HTML content: up to 100 KB

**Risk:** Large AP activities could exceed the 64 KiB limit.

**Mitigation:**
1. For activities under 64 KiB: send inline in `ap_activity` field
2. For activities over 64 KiB: split into chunks or store as Iroh blob and send hash reference
3. Alternative: increase `MAX_REQUEST_BYTES` to 256 KiB for AP_DELIVERY specifically (requires parsing request type before size check)

**Recommendation for v29:** Keep 64 KiB limit. Most AP activities fit. If an activity is too large, the sender should strip embedded content and send a reference URL instead. Document this constraint. Add a warning log when an AP activity exceeds 32 KiB (half the limit).

## Security Considerations

1. **Signature verification:** AP activities received via P2P must be verified against the sender's public key (from `PeerProfile` or their AP actor document). Reuse `activitypub/inbox.rs` signature verification.

2. **Rate limiting:** AP_DELIVERY messages count against the existing per-peer rate limit (60 requests/minute). Consider a separate sub-limit for AP activities if spam becomes an issue.

3. **Content validation:** Validate AP activity structure before processing. Reject malformed JSON, missing required fields (`id`, `type`, `actor`, `object`).

4. **Replay protection:** Track processed activity IDs to prevent duplicate processing. Use a bounded LRU cache of recently seen activity IDs.

## Handler Flow

```
Peer A                          Peer B
  │                               │
  │── ProtocolRequest ───────────▶│
  │   request: "AP_DELIVERY"      │
  │   ap_activity: "{...}"        │
  │                               │
  │                          Parse JSON
  │                          Verify signature
  │                          Check replay cache
  │                          Process through inbox.rs
  │                          Store in vault
  │                               │
  │◀── ProtocolResponse ─────────│
  │   status: "ok"                │
  │   or status: "error"          │
  │   error: "..."                │
```

## Handoff

**Implementing agent:** Backend (Track A), task B29-9

**Backend agent should:**
1. Add `ap_activity: Option<String>` field to `ProtocolRequest`
2. Add `"AP_DELIVERY"` case to the request handler match
3. Route to `activitypub/inbox.rs` for processing
4. Implement signature verification + replay protection
5. Add warning log for activities > 32 KiB
