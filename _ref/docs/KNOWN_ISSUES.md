# Known Issues

Tracked bugs and gaps. Note: this project has been restructured from a Tauri desktop app to a web-first server architecture. Many old issues are now obsolete.

## Open

### SVR-001: Server auth not implemented
Routes `POST /api/auth/signup` and `POST /api/auth/login` return stub responses. No user can sign up yet.

### SVR-002: AP inbox/outbox not implemented
`POST /@{username}/inbox`, `GET /@{username}/outbox`, followers, following all return stubs. Federation does not work yet.

### SVR-003: Frontend still uses Tauri IPC
`bytescape-web/` is still wired to Tauri `invoke()` calls. Needs `RestDataProvider` to connect to server REST API.

### SEC-001: Client-side key recovery not implemented
The server stores public keys but the Web Crypto API key generation + escrow recovery flow isn't built yet.

## Resolved

### Previous sprint issues
Loading screen hang (v29), Bluesky link embeds, database lock race, memory leak in feed cache, Mastodon pagination — all resolved in previous sprints. See `archive-prompt-archive/` for details.
