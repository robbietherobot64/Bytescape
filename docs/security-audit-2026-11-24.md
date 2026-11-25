# Security Audit — Pre-Alpha (2026-11-24)

Read-only audit of `rewrite/v2` (HEAD `955e1a1`). Light unauthenticated probes only;
no destructive testing, no authenticated bypass attempts. Severities: **P0**
compromise/data leak, **P1** high, **P2** medium, **P3** hardening. Effort:
**S** <1h, **M** hours, **L** days. Disposition: fix now / fix soon / acknowledge.

## Was there an existing "pre-alpha gate" record?

**No dedicated record exists.** Verified: `git log --all -i --grep="pre-alpha"` → empty;
grep across `docs/`, `wiki/`, `openspec/`, `STATUS.md`, `DECISIONS.md`, `ROADMAP.md`
for "pre-alpha|security gate|security findings" → no matches. The "known pre-alpha-gate
issues" are therefore only reconstructable from git history: the repo-write XRPC
protection (Stage 1 = `139d168`, Stage 2 = server-side, verified present below) and the
SEC-1/SEC-2/SEC-8..SEC-12 commits. **The absence of a gate record is itself a finding
(F-8).**

## Findings

| ID | Sev | Component | Description | Evidence | Effort | Disposition |
|----|-----|-----------|-------------|----------|--------|-------------|
| F-1 | P0 (closed) | Repo-write XRPC | Unauthenticated `com.atproto.repo.*` writes — **fixed, verified**. Stage 1 edge guard: POST to `/xrpc/com.atproto.repo.createRecord` and slash-form returns **403** on both `bytescape.social` and `test.bytescape.social` (4/4 probes). Stage 2 server gate `require_repo_write` exists and is called by **all four** write handlers. | `deploy/Caddyfile` (`repo_write_guard`, commit `139d168`); probe 2026-11-24; `bytescape-server/src/pds/mod.rs:109` (def), call sites `:291` createRecord, `:616` uploadBlob, `:898` putRecord, `:1027` deleteRecord | S | **Fixed — keep both layers** (edge = belt, server = suspenders) |
| F-2 | P1 | Edge (Caddy) | **No security headers on either host**: no HSTS, no `X-Content-Type-Options`, no CSP, no `X-Frame-Options`. Missing HSTS on an HTTPS-only auth site allows downgrade; missing CSP widens XSS blast radius (app renders remote fediverse content). | `curl -sSI https://bytescape.social/` and `https://test.bytescape.social/` — all four header lookups absent (probe 2026-11-24); no header/rate-limit config anywhere in `deploy/Caddyfile` | S–M | **Fix now** (site block in Caddyfile, ~1h) |
| F-3 | P1 | OAuth PAR endpoint | **SSRF: unauthenticated server-side fetch of attacker-controlled URL.** `par_endpoint` takes `client_id` from the (pre-login) PAR form and passes it to `fetch_client_metadata`, which does a bare `reqwest::get(client_id)` — no `guard_url`, no scheme/IP check (beyond a `http://localhost` shortcut that *constructs* virtual metadata). An unauthenticated party can make the server request internal addresses (`http://10.x…`, cloud metadata) at will. The codebase already has a working SSRF guard (`ap/remote.rs` `is_blocked_ip`/`guard_url`, also `api/classifieds.rs:2006`) — it is simply not applied here. | `bytescape-server/src/oauth_server/mod.rs:106-108` (fetch from `client_id`), `:498-516` (`reqwest::get`, no guard); guard reference `ap/remote.rs:53-104` | M | **Fix now** — reuse `ap::remote::guard_url` + HTTPS-only + redirect cap |
| F-4 | P2 | RSS import / Stories media | **Authenticated SSRF**: user-supplied URLs fetched with bare `reqwest::get` — no private-IP/scheme guard, unlike the AP paths. Reachable by any logged-in user; can probe the host's internal network (both services share one box with the DB cluster). | `bytescape-server/src/api/rss.rs:110,162` (`normalize_to_rss_url` only rewrites known hosts, then fetches), `bytescape-server/src/api/stories.rs:862`; guard exists at `ap/remote.rs:53` but unused here | M | **Fix soon** (same `guard_url` reuse; P1 if unauthenticated callers surface) |
| F-5 | P2 | Edge + server | **No inbound HTTP rate limiting.** Zero `tower`/`governor`/concurrency-limit middleware in server code; nothing in `Caddyfile`. The only `RateLimiter` found is an *outbound* 1 req/s pacing loop for Nominatim politeness (`geo.rs:36-65`) — it does not protect any endpoint. Login, signup, XRPC, inbox, and search are all unthrottled → credential-stuffing and cheap DoS. | grep `RateLimit\|governor\|ConcurrencyLimit\|tower::limit` over `bytescape-server/src/` → only `geo.rs` outbound limiter; no `rate_limit` directive in `deploy/Caddyfile` | M | **Fix soon** (Caddy `rate_limit` for auth+XRPC first); acknowledge the rest pre-alpha |
| F-6 | P2 | `apps/web` dev tooling | Dependency advisories: `npm audit` reports **2 critical + 1 moderate**, all in the **test stack** (`tinypool` RCE gadget via `vitest`/`@vitest/mocker`). Not in the production bundle; risk = compromised CI/test run, not runtime exposure. Fix requires breaking `vitest@5` upgrade. Rust side: **`cargo audit` unavailable** (subcommand not installed) — Rust dependency audit **not exercised** `[INFERENCE: unknown]`. | `npm audit --audit-level=high` in `apps/web/` (2026-11-24); `cargo audit` → "no such command" | M | **Fix soon** (upgrade vitest post-vacation); **acknowledge** Rust-audit gap |
| F-7 | P1/P2 | Topology | **Test deployment is publicly reachable on the same host as production** (`test.bytescape.social`, :8081, `/opt/bytescape-test`, one PostgreSQL cluster / two DBs, host `46.62.132.214`). Test surface on prod IP expands attack area and a test-DB compromise reaches the prod DB's cluster; probe confirmed test host serves the full app incl. the 403-guarded XRPC surface. | Task brief/topology record; live probe of `https://test.bytescape.social` 2026-11-24 (responds like prod) | L | **Acknowledge now** (firewall to admin IPs = fix soon, M) |
| F-8 | P3 | Process/docs | **No pre-alpha gate / security-findings record exists anywhere in the repo** (see section above) — known issues live only in commit messages, so a reviewer cannot see current risk posture without archaeology. | Empty greps + empty `git log --grep` (2026-11-24) | S | **Fix now** — this document is the first record |
| F-9 | P3 | CI (`.gitlab-ci.yml`) | All check jobs are `allow_failure: true` — `cargo check`, web build, and events build never block a merge. `StrictHostKeyChecking no` on deploy SSH. No plaintext secrets in the file (uses `$DEPLOY_SSH_KEY` / `$DEPLOY_SERVER` CI variables). | `.gitlab-ci.yml` (whole file read 2026-11-24) | S | **Acknowledge** (pre-alpha CI is informational); tighten later |

## Checked — no finding

- **`.env`**: untracked *and* gitignored (`git ls-files --error-unmatch` fails;
  `git check-ignore` matches) — no secret in git.
- **String-built SQL**: every `format!`-built query interpolates only static literals
  (const table-name arrays, `EVENT_SELECT` const fragments) with `$1` binds; no
  user-controlled interpolation found.
- **AP inbox**: HTTP-signature verification over exact raw bytes with mandatory
  signed `Digest` + `Date` freshness *before* any parse/write, body capped at 256 KiB,
  signer-owns-actor check (`ap/inbox.rs:1-33`, `ap/http_sig.rs:111-165`).
- **Admin routes**: fail closed when `ADMIN_TOKEN` unset; bearer-gated with a
  regression test (`config.rs:44-47`, `api/auth.rs:754-763`, test `:907-927`).
- **Repo-write Stage 2**: three credential types (user JWT + repo ownership,
  OAuth session + DPoP binding, PDS session) — see F-1.
- **CI file**: no embedded secrets.

## Draft — "Known security limitations (pre-alpha)"

*DRAFT for owner review — intentionally kept inside this document. Not to be
published to README/SECURITY.md/wiki without the owner's explicit decision.*

> Bytescape is pre-alpha software. The following limitations are known and
> accepted at this stage:
>
> 1. **No rate limiting** on inbound HTTP endpoints (login, signup, XRPC, AP
>    inbox). Credential stuffing and cheap denial-of-service are currently
>    possible.
> 2. **Authenticated SSRF surface** in RSS import and Stories media fetching;
>    the AP stack already uses a private-IP guard that these paths have not yet
>    adopted.
> 3. **No HSTS/CSP/security headers** served by the edge.
> 4. **A test deployment runs publicly on the production host** against a second
>    database in the same PostgreSQL cluster.
> 5. **Rust dependencies have not been audited** (`cargo-audit` not installed in
>    the environment); frontend test dependencies carry known critical
>    advisories that do not ship to the browser bundle.
> 6. **CI checks are non-blocking** (`allow_failure: true`) and do not gate
>    merges.
>
> Unauthenticated repo-write XRPC protection (the previous top risk) is
> **closed**: blocked at the edge (403 verified on both hosts, 2026-11-24) and
> enforced server-side in every repo-write handler.

## Direct answer: fix vs. acknowledge

**Fix before showing the project (in order):**

1. **F-3 OAuth PAR SSRF (P0-adjacent, M)** — the only finding where an
   *unauthenticated* outsider makes the server fetch arbitrary internal URLs.
   Fix = apply the existing `ap::remote::guard_url` + HTTPS-only in
   `fetch_client_metadata`. Defer risk if unfixed: internal network/metadata
   probing from the internet — do **not** defer.
2. **F-2 security headers (P1, S–M)** — one Caddyfile `header` block; cheapest
   P1 on the board. Defer risk: HSTS-less HTTPS + no CSP while the app renders
   untrusted fediverse content. Do not defer.
3. **F-8 publish this record (P1 process, S)** — commit this doc; it is the
   missing gate record.

**Fix soon (post-vacation, before any real user data):**

4. **F-4 authenticated SSRF** (reuse same guard) and **F-5 rate limiting**
   (Caddy `rate_limit` on `/api/auth*` + XRPC first). Deferring is acceptable
   *only* while the user base is test accounts — deferring either past real
   signups is not.
5. **F-6** vitest/tinypool upgrade; **install `cargo-audit`** and run it once.

**Acknowledge (accept the risk, this document is the record):**

- **F-7** test host on prod box — full fix is infra work (separate host or
  firewall to admin IPs); acknowledging for pre-alpha is reasonable, but
  firewalling is recommended as first post-vacation task.
- **F-9** non-blocking CI — fine while solo; tighten when merges stop being
  owner-only.

**Already done — no action:** F-1 repo-write XRPC (both layers verified), and
the checked-OK items (`.env`, SQL building, inbox signatures, admin token
fail-closed).
