## 📁 File System Security

### Asset Protocol Scope

```json
{
  "assetProtocol": {
    "enable": true,
    "scope": ["$APPDATA/**", "**"]
  }
}
```

Files are only accessible within:
- `$APPDATA` - Application data directory
- Explicit user-selected paths (via file picker)

### Media Blob Cache

Media blobs fetched from Iroh are cached in:
```
$APPDATA/blob_cache/{hash}.{ext}
```

Access is restricted to:
- Application process only
- OS file permissions (user-only access)
