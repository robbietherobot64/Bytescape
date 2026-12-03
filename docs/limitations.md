# Capability parity — limitations (Phase D)

Honest scope statement for the Phase D outbound/parity harness. Nothing here
is a roadmap item; these are the concrete boundaries of what the suites prove.

## What the suites prove vs. not

### AP S2S outbound (`capabilities_ap_outbound_tests`)
- **Proves:** the real delivery worker (`ap::delivery::process_due`) claims a
  queued `Create`, ships the stored payload byte-identically, derives
  host/path from the inbox URL, covers the body with `Digest`, and produces a
  `Signature` header whose keyId/digest/date/host signing string **verifies
  locally under the actor's published public key** (`ap_public_key_pem`).
- **Does NOT prove:** that any remote server (Mastodon, etc.) accepts that
  signature or delivers to a real inbox. The crypto proof is local
  (`prepare_verify` + `verify_signature` round-trip); remote acceptance,
  TLS/delivery retries, and 4xx/5xx handling paths are unexercised. The
  recorded sender short-circuits network delivery by design.

### AT outbound (`capabilities_at_outbound_tests`)
- **Proves:** the crawl ping emits `POST /xrpc/com.atproto.sync.requestCrawl`
  carrying the hostname; a linked AT identity's `createRecord` produces the
  correct XRPC request line, `Authorization: DPoP` + `DPoP` proof header, and
  `{repo, collection: app.bsky.feed.post, record}` body — against a local
  stub PDS via the injectable `pds_url` seam.
- **Does NOT prove:** a real relay or PDS accepts the crawl ping/DPoP proof,
  DPoP nonce-retry behavior against a live server, or firehose visibility of
  the written record. Native AT write paths are only asserted at the
  `pds_firehose_seq` row level (existing suite), not via a live PDS.

### Provider contract — Mastodon home-REST (`capabilities_provider_contract_tests`)
- **Proves:** `favourite_status`, `lookup_status_id`, and `resolve_status_id`
  emit the exact wire contract against a stub HTTP server: request
  line (`POST /api/v1/statuses/{id}/favourite`, `GET .../lookup?uri=…`,
  `GET /api/v2/search?q=...&resolve=true`), `Authorization: Bearer`, target
  host, and lookup→search fallback sequencing (exactly two calls consumed).
- **Does NOT prove:** compatibility with any specific Mastodon version in
  production, response variants beyond the stubbed shapes (pagination,
  rate limits, alternate error bodies), or `unfavourite_status` /
  same-host id-tail fallback (not covered by a Phase D case).

### External smoke (`capabilities_smoke_tests`)
- **Designed, NOT run.** Every case is `#[ignore]`; a plain `cargo test` never
  touches the network. With `--ignored` but env absent, each prints
  `SMOKE <key>: NOT-RUN` and returns — never a silent pass. The parity report
  renders smoke cases `not-run` unless the log carries a
  `SMOKE <key>: PASS` sentinel; a sentinel can never convert an unrun or
  internally-failed case into a pass.
- Live endpoints (`BYTESCAPE_SMOKE_MASTODON_BASE`,
  `BYTESCAPE_SMOKE_BSKY_PDS`, `BYTESCAPE_SMOKE_AP_ACTOR_URL`) were never
  exercised in Phase D — no claim of external interoperability is made.

## Report generator (`parity_report`)
- Hand-rolled line-based TOML reader: parses only the manifest subset used
  (`[[capability]]`, `[[capability.case]]`, `key = value`, single-line
  quoted strings). Multi-line or exotic TOML would be misparsed — the current
  manifest is single-line-valued throughout.
- Test-log matching is by convention (module path last segment ==
  `test_module`, fn name contains `<key with - → _>`); a manifest key that
  contains another key's snake form can only be disambiguated by exact-suffix
  preference. Cases without `test_module` always render `not-run`.
- Failure detail is the test name only; per-assertion messages live in the
  raw `capability-tests.log` artifact, not the JSON/MD report.
- No `toml` crate, no new Cargo dependencies; `chrono`/`serde_json` reuse
  existing direct deps.

## CI (`.gitlab-ci.yml`)
- Both capability jobs are `allow_failure: true`, mirroring the
  `backend-check` shape: parity gaps surface as red-but-non-blocking signal,
  artifacts always publish. If the team wants parity gaps to block merges,
  flip `allow_failure` — an open question, not a settled decision.
- Jobs provision a throwaway `postgres:16` service; schema comes from the
  test harness's first-connect `db::run_migrations` (idempotent, `IF NOT
  EXISTS`). No external services (relay, PDS, Mastodon) exist in CI — every
  external claim in CI is stub-only; only the scheduled
  `capability-smoke-nightly` job can make live calls, gated on
  `BYTESCAPE_SMOKE_*` project variables.
- The nightly job opted IN to the existing daily schedule (which previously
  ran only `wiki-publish`); it runs both the internal suite and `--ignored`
  smoke cases and merges both logs into one report.

## Production seams
- **No production code was modified.** All seams are argument injection
  points that already existed: `process_due`'s `&dyn DeliverySender`,
  `request_crawl_to(relay_base, …)`, `BlueskyApiClient::new(…, pds_url)`, and
  `stub_http_seq` from `pds::test_support`. The only `src/main.rs` change is
  the `mod capabilities;` declaration.

## Known open questions
1. Should a red parity gap block the MR (`allow_failure: false`) once the
   suite is trusted?
2. Remote acceptance of AP signatures (Mastodon, etc.) requires a live
   federation partner — out of Phase D scope, needs an owner decision on
   staging infra.
3. Report granularity: per-case failure *detail* (assertion message) in JSON,
   or keep the log artifact as the sole detail source?
