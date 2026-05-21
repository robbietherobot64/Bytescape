## Error Handling

| Error | Storage | Recovery |
|-------|---------|----------|
| redb corruption | redb | Delete + re-import from source |
| Iroh blob missing | Iroh Blobs | Fetch from P2P peers |
| Iroh doc conflict | Iroh Docs | CRDT auto-resolution |
| Keychain lost | File | User must re-login |

---
