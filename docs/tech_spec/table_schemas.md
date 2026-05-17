## Table Schemas

### redb Tables

```rust
// Local posts (Bluesky, Facebook imports)
ITEMS_TABLE: TableDefinition<&str, &str>  // Key: source:original_id, Value: JSON<BytescapeItem>

// P2P and Bluesky messages
MESSAGES_TABLE: TableDefinition<&str, &str>  // Key: message_id, Value: JSON<Message>

// Known contacts
CONTACTS_TABLE: TableDefinition<&str, &str>  // Key: did, Value: JSON<Contact>

// Conversation metadata
CONVERSATIONS_TABLE: TableDefinition<&str, &str>  // Key: conversation_id, Value: JSON<Conversation>

// User preferences
FOLLOWED_HASHTAGS_TABLE: TableDefinition<&str, &str>  // Key: tag, Value: timestamp
```

### Iroh Docs Entries

```
// Vault file metadata
vault/file/{file_id} → JSON<VaultFile>

// Sync documents (created per sharing session)
doc/{namespace_id} → CRDT state
```

### Iroh Blobs

```
// Media content addressed by hash
{hash} → bytes (image, video, etc.)
{hash}:thumb → bytes (WebP thumbnail)
```

---
