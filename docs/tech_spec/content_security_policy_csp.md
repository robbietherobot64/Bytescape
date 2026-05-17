## 🛡️ Content Security Policy (CSP)

Bytescape enforces a strict CSP to prevent XSS and code injection attacks:

```
default-src 'self'           # Only load resources from app origin
script-src 'self'            # No inline scripts, no eval
style-src 'self' 'unsafe-inline'  # Inline styles needed for dynamic theming
img-src 'self' asset: https: data: blob:  # Allow app images and blobs
media-src 'self' asset: blob:  # Media from app and blob URLs
connect-src 'self' https: wss:  # API calls and WebSocket connections
font-src 'self'              # Only local fonts
frame-src 'none'             # No iframes
object-src 'none'            # No plugins
base-uri 'self'              # Prevent base tag hijacking
form-action 'self'           # Forms only submit to app
```

### CSP Restrictions

| Directive | Policy | Rationale |
|-----------|--------|-----------|
| `script-src` | `'self'` | Prevents XSS via injected scripts |
| `frame-src` | `'none'` | Prevents clickjacking |
| `object-src` | `'none'` | Prevents plugin-based attacks |
| `base-uri` | `'self'` | Prevents base tag hijacking |
| `form-action` | `'self'` | Prevents form data exfiltration |
