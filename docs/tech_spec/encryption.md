## 🔐 Encryption

### Keychain Encryption

All sensitive credentials are encrypted at rest using:

| Component | Algorithm | Purpose |
|-----------|-----------|---------|
| **Encryption** | AES-256-GCM | Authenticated encryption |
| **Key Derivation** | Argon2id | Memory-hard password hashing |
| **Salt** | 128-bit random | Unique per encryption |
| **Nonce** | 96-bit random | Unique per operation |

### Encrypted Data

The following data is encrypted in the keychain:
- Iroh node secret key (P2P identity)
- Bluesky DID (decentralized identifier)
- Bluesky handle
- Access JWT (short-lived API token)
- Refresh JWT (long-lived refresh token)

### Key Derivation Parameters

```rust
Argon2id (default parameters)
- Memory: 19 MB
- Iterations: 2
- Parallelism: 1
```
