## 🚨 Security Incident Response

### If Credentials Are Compromised

1. **Revoke Bluesky session**
   - Go to bsky.app/settings
   - Revoke all app passwords
   - Create new app password

2. **Rotate Iroh identity**
   - Delete `$APPDATA/keychain.json`
   - Restart Bytescape (generates new identity)

3. **Clear P2P connections**
   - Disconnect from all peers
   - Create new sync documents

### Reporting Security Issues

Report security vulnerabilities to:
- GitHub Security Advisories (private)
- Do not disclose publicly until patched
