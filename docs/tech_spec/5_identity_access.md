## 5. Identity & Access

### 5.1 Identity Hierarchy (Phase 4.5)

Every Bytescape user has a layered identity:

| Level | Identifier | Purpose |
|-------|-----------|---------|
| **1. Umbrella** | `did:web:bytescape.social:{username}` | Universal root. DID Document links all protocol identities via `alsoKnownAs`. Set when username is chosen. Permanent. |
| **2. AT Protocol** | `did:plc:abc...` | Real PLC registered at `plc.directory`. PDS service endpoint → `pds.bytescape.social`. Only for Bluesky-connected users. |
| **3. ActivityPub** | `https://bytescape.social/@username` | Standard AP actor. Discovery via WebFinger `acct:username@bytescape.social`. No DID fabrication — AP does not use DIDs. |
| **4. P2P / Iroh** | `did:key:z6Mk...` | Self-certifying from Ed25519 keypair. Offline-capable. Used for P2P sync, device pairing, vault signing. |

`get_owner_did()` resolves via 3-level fallback: `did:web` → `did:plc` → `did:key`.

**Custom Domain Handles:** Users can bring their own domain (`alice.com`) as both an AT Protocol handle and a fediverse handle, making their personal website their identity root.

### 5.2 The "Two Doors" Flow
1.  **Door 1 (Verified Sovereign):**
    - Create a local DID.
    - "Blind Escrow" recovery: Encrypted key shard stored on a server, unlockable only with Master Password + 2FA.
2.  **Door 2 (OAuth Bridge):**
    - Log in with existing Bluesky/ActivityPub identity.
    - Instantly import social graph and establish sync.

### 5.2 Meadowcap Capabilities
Access control uses capability-based permissions (inspired by Willow's Meadowcap):
- Read/write permissions per namespace, subspace, or path prefix
- Delegatable capabilities for sharing specific folders
