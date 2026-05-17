## 🔑 Token Management

### JWT Token Lifecycle

| Token | Lifetime | Storage | Refresh |
|-------|----------|---------|---------|
| Access JWT | ~1 hour | Encrypted keychain | On expiration |
| Refresh JWT | ~90 days | Encrypted keychain | On use |

### Token Refresh Strategy

```rust
// Check if tokens need refresh (older than 1 hour)
if keychain.session_needs_refresh()? {
    let new_session = auth_manager.refresh_session(old_refresh_jwt).await?;
    keychain.save_session(new_session)?;
}
```

### Security Best Practices

1. **Never log tokens** - Tokens are never written to console or logs
2. **Secure deletion** - Session deletion overwrites with new encrypted data
3. **Memory protection** - Tokens cleared from memory when no longer needed
