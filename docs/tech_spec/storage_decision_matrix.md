## Storage Decision Matrix

### What Goes Where

| Data Type | Storage | Rationale |
|-----------|---------|-----------|
| **User sessions** (JWT, DID) | redb (keychain file) | Local-only, security-sensitive |
| **Iroh node keys** | redb (keychain file) | Local-only, security-sensitive |
| **Bluesky posts** (imported) | redb `ITEMS_TABLE` | Local archive, fast queries |
| **Facebook posts** (imported) | redb `ITEMS_TABLE` | Local archive, fast queries |
| **P2P messages** | redb `MESSAGES_TABLE` | Local cache of received messages |
| **Contacts** | redb `CONTACTS_TABLE` | Local address book |
| **Conversations** | redb `CONVERSATIONS_TABLE` | Local conversation metadata |
| **Vault files** (metadata) | Iroh Docs `vault_namespace` | P2P synced file catalog |
| **Vault files** (content) | Iroh Blobs | P2P synced binary data |
| **Sync documents** | Iroh Docs | P2P CRDT state |
| **Followed hashtags** | redb `FOLLOWED_HASHTAGS_TABLE` | Local preferences |

---
