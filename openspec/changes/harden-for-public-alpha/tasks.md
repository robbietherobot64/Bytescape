# Tasks — harden-for-public-alpha

> Gate 1–2 are the pre-invite engineering path. Gate 3 starts in parallel because DMCA registration
> and policy review have external lead time. Every task closes with its verify evidence.

## 1. Containment (pre-invite)

- [x] 1.1 SSRF-guard every user-supplied URL fetch (`/api/og` first, then RSS/feed discovery and any
  media relay), reusing `ap::remote::guard_url`; reject private/link-local/metadata ranges, non-HTTP(S)
  schemes and redirects to them.
  Verify: internal-IP and redirect-to-internal fixtures are refused; public fixture still fetches.
- [x] 1.2 Bound the OG cache (LRU, max entries, max body) and add a fetch timeout.
  Verify: repeated unique fetches do not grow memory without limit; slow upstream aborts.
- [x] 1.3 Restore per-route body limits: imports keep a large streaming limit but `disable()` is gone;
  media streams and checks size while reading.
  Verify: oversized import/image returns 413 without buffering the body; normal uploads pass.
- [x] 1.4 Upload validation: magic-byte sniff + decode + dimension limits, reject active content,
  generated extension, safe content type/disposition/nosniff on serving.
  Verify: a renamed HTML/SVG payload is rejected; a real JPEG/PNG/WebP round-trips.
- [x] 1.5 CORS allowlist from config; remove `CorsLayer::permissive()`.
  Verify: listed origin passes; unlisted origin receives no permissive headers.
- [ ] 1.6 Secrets hygiene: confirm admin token required and fail-closed on all admin routes; remove
  live invite codes from the repo docs (published invite-codes file purged); rotate any credential that appeared in a shared
  working tree; add a secret scan.
  Verify: repo scan finds no live code/token; admin routes 401 without `ADMIN_TOKEN`.
  Progress: invite codes redacted from docs (incl. DECISIONS.md this pass); admin token
  fail-closed confirmed; git history purged (2 SQL dumps + Plane API key, remotes force-pushed,
  fresh-clone verified). CI secret scan still open.
- [ ] 1.7 Graceful shutdown + worker supervision: SIGTERM drain; supervised loops with panic logging
  and restart; heartbeats.
  Verify: deploy restart completes in-flight requests; a forced worker panic recovers.
  Progress: SIGTERM drain plus supervised firehose / AP-delivery / RSS loops done; heartbeat probe still open.

## 2. Abuse floor (pre-invite)

- [ ] 2.1 Rate-limit middleware with per-route classes (auth, og, import, feed, ap_inbox, geo,
  report), keyed by IP + account, configurable, 429 + `Retry-After`.
  Verify: login brute force, import burst and AP inbox flood each hit 429; normal traffic unaffected.
- [x] 2.2 Firehose poison policy: retry cap then logged skip/dead-letter with offset advance.
  Verify: a permanently failing event no longer stalls the consumer.
- [ ] 2.3 Reports: schema (`reports`, `moderation_actions`), report endpoint for post/listing/event/
  account/message, reason taxonomy, dedup/abuse guard.
  Verify: each target type files a queue item; “other” requires detail; duplicate spam is throttled.
- [ ] 2.4 Moderation queue + actions: role-gated list/filter, dismiss/hide/remove-index/label/
  restrict/suspend, audit rows, remote-suppression messaging.
  Verify: non-moderator 403; hide removes content from feed/profile/search; every action has an audit
  row; remote target shows “cannot delete remote record”.
- [ ] 2.5 Reporter outcomes + appeals.
  Verify: reporter sees actioned/dismissed; a suspended account can appeal without auto-restore.
- [ ] 2.6 Report UI wired (replace `alert()` stub) with guidelines link; report from listing and
  chat message.
  Verify: browser run files a report visible in the queue; the stub is gone.
- [ ] 2.7 Velocity limits for posts, listings and messages; repeatedly reported accounts surfaced.
  Verify: a burst is throttled; repeated reports appear flagged in the queue.
- [ ] 2.8 Label rendering + NSFW preference integration; internal labels applied by moderation.
  Verify: a labeled post obeys exclude/blur/show; internal label hides without publishing a label
  record.

## 3. Legal and compliance (pre-invite; start first)

- [ ] 3.1 Draft and publish Terms of Service, Privacy Policy, Community Guidelines; version them in
  config; link from signup, settings, footer and report dialog.
  Verify: every link resolves on test; versions are visible.
- [ ] 3.2 Signup compliance: terms + guidelines acceptance + 16+ attestation on all three providers,
  recorded with versions/timestamp; decline/under-age does not consume the invite.
  Verify: tests for all three providers; acceptance row written; invite untouched on decline.
- [ ] 3.3 Re-consent middleware: block writes when the accepted version is stale; reads still work.
  Verify: bumping the version blocks a post until acceptance.
- [ ] 3.4 DMCA: designate an agent, publish the contact, write the notice → review → disable →
  counter-notice runbook with recorded decisions.
  Verify: a test notice produces a recorded decision; the published contact is reachable.
- [ ] 3.5 Cookie/local-storage notice listing every key, purpose and lifetime; no third-party
  analytics.
  Verify: notice matches the actual storage keys used by the app.
- [ ] 3.6 `/.well-known/security.txt`, `SECURITY.md`, and a monitored security contact.
  Verify: both resolve; the contact is the same one used in the runbook.
- [ ] 3.7 Subprocessor list + data inventory (including imported contacts and archives); link from
  the privacy policy.
  Verify: inventory names each table/system and retention.
- [ ] 3.8 Paid-posting terms: fee/tax-inclusive disclosure, refund policy, receipt requirements, and
  counsel's seller-of-record/VAT decision; wire the `CLASSIFIED_FEE_MODE=live` gate to the recorded
  sign-off.
  Verify: a paid draft cannot go live in `live` mode without the recorded decision; the composer shows
  the terms; a test charge produces a compliant receipt.

## 4. Operations (pre-invite)

- [ ] 4.1 Nightly off-box `pg_dump` + media backup, 14-day retention, failure alert.
  Verify: a dump exists off-box; a forced failure alerts.
- [ ] 4.2 `restore.sh` + weekly restore drill into a scratch DB with migration replay and health
  check. Document it in `docs/deploy.md`.
  Verify: drill passes from the latest dump; a fresh empty DB replays all migrations.
- [ ] 4.3 Uptime probe (public host + `/api/health`) and worker-lag probe with phone-reaching alerts.
  Verify: stopping the backend and stalling a worker each alert within the window.
- [ ] 4.4 Error tracking with release identifiers; log retention 14 days; no secrets/message bodies.
  Verify: a thrown test error appears with a stack trace and a release id.
- [ ] 4.5 Support address + status page linked from the app; incident runbook with severities,
  first response, comms cadence and roles.
  Verify: links resolve; runbook covers outage, data loss, abuse/illegal content, security.
- [ ] 4.6 Rollback: previous binary + static restore path, forward-compatible migrations rule, and a
  manual-step note when a migration cannot be reversed.
  Verify: a deliberate bad binary rolls back without a DB restore.
- [ ] 4.7 Capacity guardrails: pool-wait, worker-lag, disk, memory alerts; documented cohort cap
  (250 registered) and a pause-invites procedure.
  Verify: synthetic pool saturation alerts before timeouts; docs state the cap.
- [ ] 4.8 Payment operations: daily ledger↔provider reconciliation, webhook-failure alert, unmatched
  payment/refund/chargeback queue, and documented provider-outage behavior.
  Verify: a deliberately dropped webhook alerts; a seeded unmatched payment appears in the queue; free
  categories keep working with the provider blocked.

## 5. Quality gates (pre-invite)

- [ ] 5.1 CI: add Postgres service, `cargo fmt --check`, `clippy -D warnings`, `cargo test`, fresh-DB
  migration replay; remove every `allow_failure`.
  Verify: a deliberately broken branch fails each job; a green branch runs real DB tests.
- [ ] 5.2 Make infrastructure-dependent tests fail loudly when `DATABASE_URL` is absent in CI.
  Verify: removing the service fails the job with a clear message.
- [ ] 5.3 Frontend: run `vitest` in CI; add coverage for pure utilities and new report/listing flows.
  Verify: a failing frontend test blocks merge.
- [ ] 5.4 Critical-surface backend tests: all three sign-in providers, invite consumption, upload
  validation, reports/moderation actions, listing lifecycle, paid-posting webhook/idempotency/refund,
  event create/RSVP, AP inbox signatures.
  Verify: each named test exists and fails when the behavior is reverted.
- [ ] 5.5 Playwright smoke: sign-in → feed → events → classifieds create/browse → report → export,
  plus a fee-bearing posting through provider test mode, run against the test host before production
  deploys.
  Verify: the suite passes on test and blocks a broken build.
- [ ] 5.6 Bug bash: execute the scripted pass (signup ×3, imports ×3, feed, chat, events, classifieds
  free + paid posting, report, export, delete); triage fix-or-defer; no severity-1 open at the wave.
  Verify: recorded result per step; defect list with owners.
- [ ] 5.7 Performance check: feed interactive <2 s, browse <2 s on test with a populated account;
  record p95s.
  Verify: measurements recorded and compared to the budget.
- [ ] 5.8 Dependency audit + secret scan in CI.
  Verify: a seeded vulnerable/secret fixture fails the job.

## 6. Contributor readiness (parallel, before public repo)

- [ ] 6.1 Root `README.md`, `LICENSE` (AGPL-3.0-only), `CONTRIBUTING.md` (linking the wiki process),
  `CODEOWNERS`, `SECURITY.md`, issue/MR templates; finish the dependency-license audit (initial pass:
  no incompatible license) and add third-party notices.
  Verify: a developer who did not build the project follows the README from a clean clone to a
  running app and open test suite; the audit reports no incompatible license; notices are present.
- [ ] 6.4 AGPL source offer: a visible “Source code” link in the app footer (web and events) that
  resolves to the corresponding deployed version, and a README statement of the §13 offer.
  Verify: both deployed hosts link to a resolvable source tree for the running commit.
- [ ] 6.2 Verify clean-clone setup on a fresh machine/container; remove undocumented manual steps
  (including any schema patch); mark operator-only secrets with local defaults.
  Verify: setup script/CI job reproduces a running app from scratch.
- [ ] 6.3 Ensure blocking CI is in place before outside PRs are accepted; publish which lanes are
  open for contribution.
  Verify: an external-style PR cannot merge without review and green checks.

## 7. Rollout and review

- [ ] 7.1 Declare the opening only when gates 1–7 are verified — no date assumption. Mint 10–25 codes
  out-of-band, keep the rest offline; run a deliberate failure drill (stop backend, fail a job, submit
  a test report, restore a backup, drop a payment webhook).
  Verify: drill results recorded; every gate has evidence, not a checklist claim.
- [ ] 7.2 Decide fee mode for the first wave (`test` vs `live`) from the recorded tax/refund sign-off;
  if live, verify one real paid posting and receipt end to end with a refund test.
  Verify: the decision and its evidence are recorded in DECISIONS.md.
- [ ] 7.3 Two-week review: report volume, error rate, latency, saturation, payment reconciliation;
  decide whether the cohort cap moves and whether scaling work starts.
  Verify: review note in STATUS/DECISIONS.
