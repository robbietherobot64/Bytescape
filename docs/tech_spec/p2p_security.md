## 🔒 P2P Security

### Iroh Node Security

- **Secret Key**: Generated once, stored encrypted in keychain
- **ALPN**: Custom protocol `bytescape/1.0` prevents cross-protocol attacks
- **Connection Encryption**: TLS 1.3 via QUIC
- **Peer Verification**: Public key-based identity

### Sync Document Capabilities

| Capability | Access Level | Use Case |
|------------|--------------|----------|
| `Write` | Full read/write | Document owner |
| `Read` | Read-only | Shared with peers |
