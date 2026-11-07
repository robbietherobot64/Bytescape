# Test Server — Quick Reference

## Invite codes (signup gate)

The test server is **invite-gated** (`REQUIRE_INVITE_CODE=true`). Enter the code
in the "invite code" field on the Bluesky signup landing page.

**Current codes** (minted 2026-11-07):

| Code | Uses | Notes |
|---|---|---|
| `REDACTED-INVITE-CODE` | 25 | reusable — use this one |
| `REDACTED-INVITE-CODE` | 1 | single-use spare |

## Mint a new code

```sh
curl -X POST "https://bytescape.social/api/admin/invite-codes?max_uses=25"
# → {"code":"...","max_uses":25}
```

Gotchas:
- `max_uses` is a **query param**, not JSON body (a body value is silently ignored → defaults to 1 use).
- List existing codes: `GET https://bytescape.social/api/admin/invite-codes`
- ⚠️ The admin endpoint is **unauthenticated** (flagged in `wiki/product/code-audit.md`).
  Must get admin-token protection before the URL is public. Fine for private testing.

## Server facts

- URL: `https://bytescape.social`
- Production env: `REQUIRE_INVITE_CODE=true`; Bluesky/Mastodon OAuth + `FRONTEND_URL`
  all point at `https://bytescape.social`.
- Invite codes live in the deployed server's Postgres (`invite_codes` table,
  migration 042) — not in this repo. Regenerate via the endpoint above; never
  commit live codes to source control other than this file.
