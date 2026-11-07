# Test Server — Quick Reference

## Hosts (each has its own DB and invite codes!)

| Host | Purpose | Invite gate |
|---|---|---|
| `https://test.bytescape.social` | **Test server (use this one)** | `REQUIRE_INVITE_CODE=true` |
| `https://bytescape.social` | Prod/other deployment | `REQUIRE_INVITE_CODE=true` |

Codes are **per-host** — a code minted on one host is invalid on the other.
The user-facing test server is `test.bytescape.social`.

## Invite codes (signup gate)

Enter the code in the "invite code" field on the Bluesky signup landing page.

### test.bytescape.social (minted 2026-11-07)

| Code | Uses | Notes |
|---|---|---|
| `REDACTED-INVITE-CODE` | 25 | reusable — use this one |
| `REDACTED-INVITE-CODE` | 5 | unused spare |
| `REDACTED-INVITE-CODE` | 5 | partially used |
| `REDACTED-INVITE-CODE` | 5 | partially used |
| `REDACTED-INVITE-CODE` | 5 | partially used |

### bytescape.social (minted 2026-11-07)

| Code | Uses | Notes |
|---|---|---|
| `REDACTED-INVITE-CODE` | 25 | reusable |
| `REDACTED-INVITE-CODE` | 1 | single-use spare |

## Mint a new code (per host)

```sh
# test server
curl -X POST "https://test.bytescape.social/api/admin/invite-codes?max_uses=25"

# bytescape.social
curl -X POST "https://bytescape.social/api/admin/invite-codes?max_uses=25"
# → {"code":"...","max_uses":25}
```

Gotchas:
- `max_uses` is a **query param**, not JSON body (a body value is silently ignored → defaults to 1 use).
- List existing codes: `GET https://<host>/api/admin/invite-codes`
- ⚠️ The admin endpoint is **unauthenticated** (flagged in `wiki/product/code-audit.md`).
  Must get admin-token protection before the URL is public. Fine for private testing.

## Server facts

- Production env: `REQUIRE_INVITE_CODE=true`; Bluesky/Mastodon OAuth + `FRONTEND_URL`
  point at the deployment's own host.
- Invite codes live in the deployed server's Postgres (`invite_codes` table,
  migration 042) — not in this repo. Regenerate via the endpoint above; never
  commit live codes to source control other than this file.
