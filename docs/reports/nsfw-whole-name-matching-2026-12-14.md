# NSFW whole-name matching + 396-tag vocabulary audit — 2026-12-14/15

## Scope / Summary

- Owner rule (2026-12-14, unchanged here): NSFW matching is whole-name only — a hashtag is evidence only when the WHOLE tag equals a listed tag (case-insensitive); a link is evidence only when the hostname equals a listed domain or is its subdomain.
- Commit `ea427d03` (2026-12-14) added 396 tags to `NSFW_TAGS` and its `SWEEP_PRIORITY_TAGS` mirror. This correction audits all 396 added tags against the test DB (stored row count + up to 15 sample post texts per tag, LEFT JOIN so orphaned/empty-text samples are visible), classifies each tag `adult` / `mixed` / `non_adult` (samples first; name-only fallback when samples are missing, empty or ambiguous), and prunes every tag that is not predominantly adult from BOTH lists.
- Result: 357 of the 396 additions kept (all class `adult`); 39 pruned overall — 6 of the 9 clean-context names pruned earlier the same day in `0fa6cc42`, plus 33 pruned by this correction's fix commit `a241125b` (2 `adult` spot-check overrides, 1 `mixed`, 36 `non_adult`/name-ambiguous). Two same-day review findings restored 10 over-pruned names — first 8 (`#hornyasfuck` `#penisfunfacts` `#pornograf` `#pornografiaesesso` `#pornografiainfantil` `#pornografic` `#pornographie` `#pornos` — 7 of `a241125b`'s 40 plus `#penisfunfacts` from the 9), then in a further same-day pass `#peniseducation` and `#penishealth` (2 more of the 9): their samples were news/educational or missing and read non-adult, but their names are unambiguous porn/sex-organ terms, so the name-fallback rule governs and they are kept. The owner-asserted six (`#topless` `#thong` `#booty` `#butt` `#culo` `#fucktographer`) are kept regardless of samples.
- `NSFW_TAGS` and `SWEEP_PRIORITY_TAGS` were edited identically (mirror set-equality test unaffected); stale count comments and the stale `DECISIONS.md` 2026-12-15 line were corrected. No test asserted any pruned tag, so no test changed (evidence below). Backend deployed to TEST; post-deploy probes re-verified the leaked-post gating.

## Git status at start (2026-12-15)

Clean for every file in scope except `M wiki/architecture/decisions.md` — the owner's own edit, out of scope, left untouched. During the run further owner-owned edits appeared (`VISION.md`, `apps/web/…`, `homepage/…`, wiki deletions, a nested `Bytescape/` deletion inside the dispatch checkout) — all unrelated and left untouched.

## Root causes (FP classes) with pre-fix repro

B-1 — owner repro (verbatim, test DB): leaked post `at://did:plc:o2zxlwsm7nwqh4q4iz7yj3bw/app.bsky.feed.post/3n4nx4e3ncs2p`, author `did:plc:o2zxlwsm7nwqh4q4iz7yj3bw`, created `2026-12-14 22:07:30.971+00`:

> That booty nice and round! #fucktographer #hotel #butt #bigpoppamexmodels #culo #hotelfun #savannah #booty #thong #tattoos #topless

It escaped filtering: its adult tags were simply not listed (fixed by the `ea427d03` vocabulary extension; this correction prunes that extension). The whole-name fix in the same commit killed two FP classes that were hiding innocent posts:

1. **FP class 1 — substring/stem hashtag matching.** Pre-edit `bytescape-server/src/api/feed/filter.rs:244` (prefix/suffix-stem block): a stem like `tit` matched `#titans` (also `#titanic`, `#titanium`, `#title`, …), so innocent posts were NSFW-gated. Pre-fix repro: the assertion `is_nsfw_tag("#titans")` failed as expected-clean; the full pre-fix run ended `689 passed; 1 failed` (2026-12-14, captured verbatim in prior history).
2. **FP class 2 — substring/domain-list matching.** Pre-edit `bytescape-server/src/api/feed/filter.rs:325` (the `mastodon.baum.me` instance-list entry / domain matching): `cum` inside `baum` treated the instance `mastodon.baum.me` as adult evidence. Whole-hostname matching plus the instance-list removal fixed it (doc comment at `filter.rs:400` now records `#cumulative` is not `#cum`).

## Change brief

This change is a vocabulary cleanup, not a matching-logic change. Yesterday's extension cast a wide net (396 new tags from the reviewer verdict, the leaked post, and a DB survey). We then looked at what those tags actually catch in the test DB — how many rows each has and what people were posting. Forty of them mostly mark ordinary content (OnlyFans business/admin tips, sexual-health and sex-ed discussion, adult-industry law/policy, novelty jokes), or their name alone is not clearly adult and there was no usable sample text — keeping them would hide innocent posts. Those 40 come out of both lists; the 347 that are predominantly sexual stay. A same-day review finding then restored 8 of the removed names (the porn/sex-organ names listed under Scope) — their samples read non-adult but the names are blunt porn/sex-organ terms, and the name-fallback rule governs ambiguous samples — and a further same-day review pass restored 2 more of the 9 clean-context names on the same name-fallback grounds (`#peniseducation`, `#penishealth` — unambiguous sex-organ terms whose only samples were missing/educational), giving the true final 357 kept / 39 removed. Stale counts in the code comments and in `DECISIONS.md` are corrected to the final numbers.

## Hunk-by-hunk walkthrough (fix commit `a241125b`)

- `DECISIONS.md` `@@ -471,5 +471,5` — the 2026-12-15 review-verdict line (line 474) rewritten: stale "387 listed additions = 379 + 6 + 2 at the time" phrasing replaced with the then-audited counts (40 of the 387 removed, 347 surviving additions, 396 audited, 49 pruned overall incl. the 9 clean-context names) — superseded the same day by the restore commit below. Earlier dated lines untouched.
- `bytescape-server/src/api/feed/filter.rs` `@@ -317,21 +317,24` — extension comment block above `NSFW_TAGS` rewritten: stale "387 additions (379+6+2)" wording replaced with the audited counts (347 surviving additions of the 396 audited) and the block start.
- `bytescape-server/src/api/feed/filter.rs` `@@ -340,46 +343,46` — `NSFW_TAGS` extension-block body: 40 entries removed, alphabetical order preserved (packed lines rewritten).
- `bytescape-server/src/api/feed/sources.rs` `@@ -2789,12 +2789,12` — `SWEEP_PRIORITY_TAGS` mirror comment rewritten with the same corrected counts.
- `bytescape-server/src/api/feed/sources.rs` `@@ -2803,46 +2803,46` — `SWEEP_PRIORITY_TAGS` mirror body: the same 40 removals, order preserved; both lists remain set-equal.

No test hunks: no test asserted any of the 40 pruned tags (proof: the post-edit full run is green with 0 failed — an `is_nsfw_tag("<pruned>") == true` assertion would have failed after removal). The leaked-caption test (`3n4nx4e3ncs2p`) keeps its caption gated — its owner-kept tags keep tagging.

Restore commit (review finding, this file's update): the 8 over-pruned names restored to both lists (`#hornyasfuck` before `#hotwife`, `#penisfunfacts` in the penis block, the 6 `pornograf*`/`pornographie`/`pornos` names back in the porn block — alphabetical order preserved); `filter.rs` and `sources.rs` comment counts re-reconciled to the then-true 355 kept / 41 removed; `DECISIONS.md` line 474 extended with the same-day restore; this report's 8 rows flipped to `kept`, tallies corrected, and the 8 sample sections dropped. No test hunks again: no test names any of the 8 (the mirror set-equality test and the leaked-caption test both stay green).

Pass-3 restore (this commit): `#peniseducation` and `#penishealth` restored to both lists (both in the penis block, alphabetical order preserved) under the same name-fallback rule — both unambiguous sex-organ names whose only samples were missing/educational, both pruned with the 9 clean-context names in `0fa6cc42`; every count re-reconciled to the true final **357 kept / 39 removed** (396 audited); the two stale `388` residual test comments corrected to `379` (the 388 judged minus the 9 clean-context names); this report's 2 rows flipped to `kept`, tallies corrected, and the 2 sample sections dropped. No test hunks again: no test names either tag (the mirror set-equality test and the leaked-caption test both stay green).

## Test output verbatim (Before / After)

Before (full run at HEAD before this correction, 2026-12-15):

    test result: ok. 694 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 60.44s

After (full run at fix commit `a241125b`):

    test result: ok. 694 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 64.69s

After the restore (full run with all 8 names back in both lists, 2026-12-15):

    test result: ok. 694 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 80.86s

After the pass-3 restore (full run with `#peniseducation` and `#penishealth` back in both lists, 2026-12-15):

    test result: ok. 694 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 83.83s

## Commits

- Fix (this correction): `a241125bfb159716647303a2f35e74a6f3d52060` — `fix(nsfw): drop 40 non-adult tags from the review-verdict vocabulary extension` — files: `bytescape-server/src/api/feed/filter.rs`, `bytescape-server/src/api/feed/sources.rs`, `DECISIONS.md`.
- Report: `b8ab949d` — the commit adding this file (its hash could not be embedded here at creation — self-reference; see Unverified items).
- Restore (review finding, same work stream): the 8 over-pruned names (`#hornyasfuck` `#penisfunfacts` `#pornograf` `#pornografiaesesso` `#pornografiainfantil` `#pornografic` `#pornographie` `#pornos` — 7 removed by `a241125b`, `#penisfunfacts` by `0fa6cc42`) restored to both lists, every count reconciled to the true final **355 kept / 41 removed** — files: `bytescape-server/src/api/feed/filter.rs`, `bytescape-server/src/api/feed/sources.rs`, `DECISIONS.md`, this file — commit `75649194dce8e2c1f0d0bdce46c5aa441512b6c0`. The follow-up docs commit (this deploy-evidence + probe update) is now the self-reference whose hash cannot be embedded here (see Unverified items).
- Pass-3 restore (this commit): `#peniseducation` `#penishealth` — 2 more of the 9 clean-context names — restored to both lists under the name-fallback rule; every count re-reconciled to the true final **357 kept / 39 removed**; stale `388` residual test comments corrected to `379` — files: `bytescape-server/src/api/feed/filter.rs`, `bytescape-server/src/api/feed/sources.rs`, `DECISIONS.md`, this file. This commit's own hash cannot be embedded here (self-reference; see Unverified items), and its post-commit TEST deploy evidence (binary sha256, health gate, mandated login/signup probes, ledger + refs updates) is recorded verbatim in the delivery report and `deploys/test-ledger` rather than here — embedding it would require a second commit.
- Context (same work stream): `ea427d033cbddccf0bbc10cb33cd3b3cfece02d6` — `fix(nsfw): whole-name hashtag/domain matching + 396-tag vocabulary extension`; `0fa6cc421d0d9987d748c9e3601e064552521689` — `fix(nsfw): whole-name tag/domain matching; review-verdict vocabulary extension pruned of clean-context names`.

## Deploy evidence (TEST only, `docs/deploy.md` scripted backend path)

Path per `docs/deploy.md`: backup → build → scp → mv → restart → health gate. Production (`/opt/bytescape`, bytescape.social) untouched.

- Local binary `bytescape-server/target/release/bytescape-server`: 65020632 bytes, sha256 `d341be283e01584d2e0c6b5ae463fdb2b06297c4241b65522eb5b8f8c41e1cb`
- Server `/opt/bytescape-test/bytescape-server`: 65020632 bytes, sha256 `d341be283e01584d2e0c6b5ae463fdb2b06297c4241b65522eb5b8f8c41e1cb` (identical)
- Health gate: `curl http://127.0.0.1:8081/health` → `health:200`; gate passed 2026-12-15 13:30:37 (deploy run)
- Ledger (`/home/korendian/Bytescape-dispatch/deploys/test-ledger`) line appended:
  `a241125bfb159716647303a2f35e74a6f3d52060 2026-12-15T13:33:17Z deployed (owner task 2026-12-15; no issue)`
- `refs/bytescape/test-deploy` (Bytescape repo) → `a241125bfb159716647303a2f35e74a6f3d52060`
- `test-ledger` is untracked in the Bytescape-dispatch repo (`git status` shows `??`), so no dispatch-repo commit was made for the ledger line per the conditional ("if that repo tracks it").

Restore deploy (commit `75649194dce8e2c1f0d0bdce46c5aa441512b6c0`) — same scripted path:

- Local binary `bytescape-server/target/release/bytescape-server`: 65021440 bytes, sha256 `fc7655738e6275d6d1596052b4697dc2784714f1a034846921f048a5b5f1c062`
- Server `/opt/bytescape-test/bytescape-server`: 65021440 bytes, sha256 `fc7655738e6275d6d1596052b4697dc2784714f1a034846921f048a5b5f1c062` (identical)
- Health gate: `curl http://127.0.0.1:8081/health` → `health:200`; gate passed 2026-12-15T15:42:05Z (startup DDL/migrations ran before the port bound; the gate poll covered the full restart window)
- Ledger (`/home/korendian/Bytescape-dispatch/deploys/test-ledger`) line appended:
  `75649194dce8e2c1f0d0bdce46c5aa441512b6c0 2026-12-15T15:46:36Z deployed (owner task 2026-12-15; no issue)`
- `refs/bytescape/test-deploy` (Bytescape repo) → `75649194dce8e2c1f0d0bdce46c5aa441512b6c0`

## Post-deploy probes (verbatim)

Restore-deploy probe run (commit `75649194`, 2026-12-15 15:45Z; fresh-invite signup + mandated login-path probes; response bodies shown as captured, capture-side truncation marked `…`):

```
== insert clean-neighbour fixture (tags-only: hotel, savannah, tattoos) ==
INSERT 0 1
INSERT 0 3
== mint invite ==
INSERT 0 1
invite minted (code redacted)
== fresh-invite signup ==
signup http: 200 | {"status":"active","access_token":"eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIzMmYzZmJhNi1kMWVhLTQ2YjItOGIzNi05ZDI4ZmFkODBmNTQiLCJ1c2VybmFtZSI6Im5zZndyZXMxNzk3MzQ5NTM1IiwiaWF0IjoxNzk3MzQ5NTM4LCJl
== LOGIN PROBE A: native login ==
native login http: 200 | {"access_token":"eyJ0eXAiOiJKV1QiLCJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIzMmYzZmJhNi1kMWVhLTQ2YjItOGIzNi05ZDI4ZmFkODBmNTQiLCJ1c2
== LOGIN PROBE B: Bluesky OAuth start ==
bsky oauth start http: 200 | {"url":"https://bsky.social/oauth/authorize?client_id=https%3A%2F%2Ftest.bytescape.social%2Foauth%2Fclient-metadata.json&request_uri=urn%3Aietf%3Aparams%3Aoauth
== LOGIN PROBE C: Mastodon OAuth start ==
mastodon oauth start http: 200 | {"url":"https://mastodon.social/oauth/authorize?response_type=code&client_id=QYR_WvYE7a-h8WwnAei5sImhMFFmIdCnS-U5nn4w58E&redirect_uri=https://test.bytescape.soc
== PROBE 1: Exclude - leaked post must be HIDDEN with nsfw reason ==
pref=exclude http: 200
leaked post: {"posts":[],"unavailable":true,"reason":"nsfw"} | HTTP 200
== set pref show ==
== PROBE 2: Show - leaked post must be VISIBLE ==
pref=show http: 200
leaked post: {"posts":[{"uri":"at://did:plc:o2zxlwsm7nwqh4q4iz7yj3bw/app.bsky.feed.post/3n4nx4e3ncs2p","cid":"bafyreiaa…
== set pref exclude ==
== PROBE 3: Exclude - clean-neighbour post must be VISIBLE ==
pref=exclude http: 200
clean post: {"posts":[{"uri":"https://did:plc:nsfwprobefeed00000000000/app.bsky.feed.post/nsfwprobeclean1","cid":"bafyr…
== cleanup ==
DELETE 3
DELETE 1
DELETE 1
DELETE 1
== probes complete ==
```

Earlier probe run (fix deploy `a241125b`, 2026-12-15 13:26Z — predates the login-path probe mandate, so it has no login probes):

```
== insert clean-neighbour fixture (tags-only: hotel, savannah, tattoos) ==
INSERT 0 1
INSERT 0 3
== mint invite ==
invite minted (code redacted)
== fresh-invite signup ==
signup http: 200
== PROBE 1: Exclude - leaked post must be HIDDEN with nsfw reason ==
pref=exclude http: 200
leaked post: {"posts":[],"unavailable":true,"reason":"nsfw"} | HTTP 200
== PROBE 2: Show - leaked post must be VISIBLE ==
pref=show http: 200
leaked post: {"posts":[{"uri":"at://did:plc:o2zxlwsm7nwqh4q4iz7yj3bw/app.bsky.feed.post/3n4nx4e3ncs2p","cid":"bafyreiaann2yuynd3nnvutvssua5flrl76fsbzpjfipytm3vaovweogivi","author":{"did":"did:plc:o2zxlwsm7nwqh4q4iz7yj3bw","handle":"bigpoppamex.bsky.social","displayName":"BigPoppaMex Models","avatar":"https://cdn.bsky.app/img/avatar/plain/did:plc:o2zxlwsm7nwqh4q4iz7yj3bw/bafkreiajmjgiwb74abagx6u7dfucdnh2indpgjmqlemmgl7pvvdo6ysmdi"},"record":{"text":"That booty nice and round! 🖤\n\n#fucktographer #hotel #butt #bigpoppamexmodels #culo #hotelfun #savannah #booty #thong #tattoos #topless","createdAt":"2026-12-14T22:07:30.971+00:00","labels":{"values":[]}},"labels":[],"embed":{"$type":"app.bsky.embed.images#view","images":[{"fullsize":"https://cdn.bsky.app/img/feed_fullsize/plain/did:plc:o2zxlwsm7nwqh4q4iz7yj3bw/bafkreieejztxu7ic54hgy3e74hhogkd2elqdbqjfr7apjdtexk2rzudaai@jpeg","thumb":"https://cdn.bsky.app/img/feed_thumbnail/plain/did:plc:o2zxlwsm7nwqh4q4iz7yj3bw/bafkreieejztxu7ic54hgy3e74hhogkd2elqdbqjfr7apjdtexk2rzudaai@jpeg","alt":"","image":{"ref":{"$link":"bafkreieejztxu7ic54hgy3e74hhogkd2elqdbqjfr7apjdtexk2rzudaai"}}}]}}]} | HTTP 200
== PROBE 3: Exclude - clean-neighbour post must be VISIBLE ==
pref=exclude http: 200
clean post: {"posts":[{"uri":"https://did:plc:nsfwprobefeed00000000000/app.bsky.feed.post/nsfwprobeclean1","cid":"bafyreiprobeclean","author":{"did":"did:plc:nsfwprobefeed00000000000","handle":"nsfwprobefeed","displayName":"Probe One","avatar":""},"record":{"text":"fixture: clean neighbour with only clean tags","createdAt":"2026-12-15T13:26:44.805049+00:00","labels":{"values":[]}},"labels":[]}]} | HTTP 200
== probes complete ==
== cleanup ==
DELETE 3
DELETE 1
DELETE 1
DELETE 1
```

## DECISIONS.md corrections

- `DECISIONS.md` line 474 (2026-12-15 review-verdict line) rewritten in fix commit `a241125b` (hunk `@@ -471,5 +471,5`): the stale "387 listed additions = 379 + 6 + 2 at the time" phrasing then carried the audit's state at that commit (superseded by the restore correction below) — "the same-day sample-and-name audit of all 396 added tags against the test DB — stored row counts + up to 15 sample post texts per tag — then removed 40 of the 387 as predominantly non-adult/mixed or name-ambiguous where samples were missing, leaving 347 surviving additions — 396 audited, 49 pruned overall incl. the 9 clean-context names above". Earlier dated lines untouched; the correction is self-contained and points at this report for the per-tag detail.
- The same commit corrected the stale extension-comment counts ("387 additions (379+6+2)" wording) in `filter.rs` (`@@ -317,21 +317,24`) and the `SWEEP_PRIORITY_TAGS` comment in `sources.rs` (`@@ -2789,12 +2789,12`).
- The restore commit extends line 474 again (same-day review finding): the 8 over-pruned names restored (`hornyasfuck` `penisfunfacts` `pornograf` `pornografiaesesso` `pornografiainfantil` `pornografic` `pornographie` `pornos`) and the totals put at the true final — 355 surviving additions, 41 pruned overall (33 of `a241125b`'s 40 plus 8 of `0fa6cc42`'s 9); the same commit re-reconciles the `filter.rs` and `sources.rs` comment counts and restores the 8 entries in both list bodies.

## Unverified items

- The exact full-line wording of the 2026-12-14 pre-fix panic (the `is_nsfw_tag("#titans")` assertion) and of the `689 passed; 1 failed` result line is carried from prior session history — the pre-fix run predates this session's logs and was not re-executed; the fragments quoted under Root causes are summary-level, not byte-exact.
- The report commit's own hash cannot be embedded in the report (self-reference); it is the commit that adds this file. The restore commit's hash (`75649194dce8e2c1f0d0bdce46c5aa441512b6c0`) is now cited under Commits via this follow-up docs commit; the follow-up commit's own hash is the remaining self-reference (it is the commit carrying this update).
- One archived DB capture of the leaked-post text dropped the emoji rendering (`That booty nice and round! #fucktographer …`); the live probe capture above (record text with `🖤`) is authoritative.

## Capability IDs / identity contexts / target groups

- Capability: **POST-001** — Composer post identity selection (`src/api/posts/create.rs:108`; `docs/CAPABILITIES.md:46`). The leaked post is a native, at-origin composer post under POST-001.
- Identity contexts: `native`, `at-origin` (POST-001). `multi-identity` / `ap-origin`: **undetermined** (not exercised; REPOST-001 multi-identity federation untouched).
- Target groups: `at`, `bytescape` (POST-001). `ap-social`, `ap-community`: **undetermined** (no AP route exercised by these probes).
- Files (this correction): `bytescape-server/src/api/feed/filter.rs`, `bytescape-server/src/api/feed/sources.rs`, `DECISIONS.md` (fix commit); `docs/reports/nsfw-whole-name-matching-2026-12-14.md` (report commit). The restore update touches `bytescape-server/src/api/feed/filter.rs`, `bytescape-server/src/api/feed/sources.rs`, `DECISIONS.md` and `docs/reports/nsfw-whole-name-matching-2026-12-14.md`. The pass-3 restore (this commit) touches the same four files.

## Audit table (396 rows)

All 396 tags added by `ea427d03` (its list minus its parent's), in list order. `rows` = rows in `appview_post_tags` (test DB). Class via samples-first judgment with name-only fallback (missing/empty/orphaned samples → name-only). Decision: keep iff `adult`, plus the owner-asserted six; everything else removed. The same-day review findings restored 10 removed names (`#hornyasfuck` `#penisfunfacts` `#pornograf` `#pornografiaesesso` `#pornografiainfantil` `#pornografic` `#pornographie` `#pornos`, then `#peniseducation` `#penishealth`) — unambiguous porn/sex-organ names whose samples read non-adult, were educational or were missing — so their rows read `kept`. Tallies: **357 kept (all `adult`)** / **39 removed** (2 `adult` spot-check overrides, 1 `mixed`, 36 `non_adult`). The 39 = 33 of the 40 removed by `a241125b` + 6 of the 9 clean-context names pruned in `0fa6cc42` (`#penisfunfacts`, `#peniseducation` and `#penishealth` of the 9 were restored).

| tag | rows | class | decision | one sample (truncated ~220 chars) |
|---|---|---|---|---|
| `#adultfuck` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#anal_creampie` | 6 | adult | kept | Connie Maheswaran Love 2 (Leni Loud) @ShoSho [REMAKE] [Steven Universe] Pixiv: https://www.pixiv.net/en/users/115652709 #connie #connie_maheswaran #loli #lolicon #nsfw #blonde #sexy #cute #BBC #darkskin #r18 #girl #nude … |
| `#analcreampie` | 15 | adult | kept | 🌟 💦 👁️ ❤️ Check out some LIVE CREAMPIE Action: 👉👉👉 Live Creampie Models ⚡ 🍆 👁️ 🧡 #impregnation #rawsex #analcreampie #pornsky #pussycreampie #squirting #nsfw #moaning #cum #bareback #goonsky #filledup |
| `#analdildo` | 7 | adult | kept | (orphaned: post absent from appview_posts) |
| `#analdildoplay` | 1 | adult | kept | Watch me trying to be extra silent while training my hole some more and not waking @pupmex.bsky.social in the room next door, who had to get up in two hours. 🤫😇 #donotgetcaught #gaypuppy #analdildoplay #hotelbathroom |
| `#analfuck` | 8 | adult | kept | #nsfw #porn #xxx #adult #anal #pussy #hardfuck #asshole #analfuck #fuckasshole #roughfuck #butthole #bigass #goon #fuck #bbc #bigcock |
| `#analfucking` | 2 | adult | kept | Ebony slut gets tag teamed🥵💦 #SkyyBlack #Anal #AnalFucking #Threesome #MFM #TagTeam #Blowjob #Head #Cum #CumInMouth |
| `#analgangbang` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#analmasturbation` | 23 | adult | kept | #YourVids🚀 New video just dropped: Showing Off my Buttplug & Bad Dragon Anal Skills 💖✨ #Anal #AnalMasturbation #AnalPlay #BadDragon #BigDildo https://yourvids.com/vids/showing-off-my-buttplug-bad-dragon-anal-skills#WXssl… |
| `#analorgasm` | 7 | adult | kept | (orphaned: post absent from appview_posts) |
| `#analsquirt` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#assfucked` | 4 | adult | kept | #jos #qos #jackofspade #jackofspades #interracial #assfucked #roughsex #pnp |
| `#assholesdontgiveafuckaboutanyoneelse` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#assistedmasturbation` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#bbwcumslut` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#blowjob_art` | 0 | adult | kept | (no stored samples) |
| `#blowjob_face` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#blowjobcumshot` | 5 | adult | kept | (orphaned: post absent from appview_posts) |
| `#blowjobencouragement` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#blowjobfun` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#blowjobpov` | 5 | adult | kept | Hot Stepmom Fucks Stepdaughter’s Tutor - Mom is Horny #MomisHorny #MariaMay #PeterFitzwell #ScarlettRosewood #Baldpussy #Tattoo #Piercing #Enhanced #Brunette #Blowjobpov |
| `#blowjobqueen` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#blowjobsforever` | 15 | adult | kept | ╔💞═══🌟🔥🌟═══💞╗ 👄 #BlowjobsForever 👄 ╚💞═══🌟🔥🌟═══💞╝ Part 2 of 4 @simply-heinz.bsky.social @cecie69.bsky.social @erosensual.bsky.social @jesstori.bsky.social @letmeuseyou.bsky.social @coach0302.bsky.social @cumvideo18.bsky.s… |
| `#blowjobvideo` | 4 | adult | kept | (orphaned: post absent from appview_posts) |
| `#booty` | 1518 | adult | kept | boyshorts ❤️ #gothgirls #altgirl #alt #alternative #girlswithtattoos #tattoos #tattooed #tatted #traditionaltattoos #androgynous #inkedmag #calvinklein #milf #redhead #ginger #milfs #thong #ass #booty #redheads #tattooed… |
| `#butt` | 1950 | adult | kept | #briefs #bulge #tightywhite #boxer #male #masculinity #hot #sexy #chest #pecs #abs #hairy #speedo #cockline #tatoo #heavy #sea #beach #cock #dick #balls #young #jockstrap #butt #ass #showdaddywhatyou’vegot #daddy’snakedb… |
| `#cockfucking` | 1 | adult | kept | Furry: Nudity/ Genitals, Feral cockfucking Commission for firondraak Art by Me #SpicyDS #Commission #Furry #Feral #Penis #Gay #slit #cockfucking |
| `#creampiefetish` | 5 | adult | kept | (orphaned: post absent from appview_posts) |
| `#creampieporn` | 11 | adult | kept | ⚡ 👄 🤤 💘 Check out some LIVE CREAMPIE Action: 👉👉👉 Live Creampie Models 🎯 🥵 😏 💓 #orgasm #nobracontrol #impregnation #squirts #pornsky #cumslut #wetpussy #creampieporn #fuck #stuffed #slut #naked |
| `#creampieslut` | 4 | adult | kept | (orphaned: post absent from appview_posts) |
| `#culo` | 105 | adult | kept | Buona Notte 😘 #Italiancock #twink #cazzoitaliano #Cazzoduro #Bsx #fuckboy #bigcock #daddy #fucktoy #fuckme #venerdipesce #merculedì #gay #Culo #Bisex #bigdick #dotado #hot #porn #porngay #bareback #bigbutt #thirst #nsfwt… |
| `#cum_in_vagina` | 1 | adult | kept | Cum, Quad, Vagina A Tactile Mess Amara is laid back in her quad form. Her legs have been spread wide post coitus. She has pulled back her labia letting out a sticky flow of cum dripping across her anus and tail base. Art… |
| `#cumdumpaholic` | 1 | adult | kept | After I shot, the third top took his turn… I got hard again and wanted another go… like a lazy top, on my side, getting deeper until the sexy dump finally shared what he’d been collecting… #cumdumpaholic Short vid: https… |
| `#cumdumpberlin` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#cumdumplover` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#cumdumpparis` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#cumdumpparty` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#cumdumppig` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#cumdumps` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#cumdumpslut` | 8 | adult | kept | (orphaned: post absent from appview_posts) |
| `#cumdumpsluts` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#cumdumpster` | 12 | adult | kept | #ChurchKink #ConfessionBooth #AltarSlut #SacredBDSM #ConventBondage #UnholyPenance #JEXXXUS #LilBible #DivineSin #UnholySacrament #ForbiddenFruit #ChristianCorruption #HolyWhore #CumDumpster |
| `#cumdumpwhore` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#cumshotcleanup` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#cumslutt` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#cumtributes` | 6 | adult | kept | (orphaned: post absent from appview_posts) |
| `#cumtributeswelcome` | 1 | adult | kept | I felt like a prostitute...he kept on slapping my ass and fucked me hard when i told him i have a rape kink...it did feel like i was raped and i enjoyed it🫣💦💦 #nsfw #gonewild #gonewild #deflowered #tightpussy #smalltits … |
| `#deepthroatcock` | 1 | adult | kept | #exposed #exposedfag #exposedgay #fag #faggot #horny #daddyswhore #daddysslut #sub #gaysub #gaysubmissive #submissive #exhib #exhibitionist #exhibitionism #gayexhibitionist #blowjob #gayblowjob #suckdick #suckcock #oral … |
| `#deepthroatslut` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dickclit` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dicknipples` | 4 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dildoass` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dildoboy` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dildocollection` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dildocontrol` | 96 | adult | kept | Hot stuff inside AnnabelMassina is online! More about AnnabelMassina here: https://cam.turbolove.de/en/cam/AnnabelMassina #AnnabelMassina #SexChat #SexCam #nsfw #sex #chat #nudity #BiGirl #girl #dildocontrol #sound #milf |
| `#dildodirty` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dildoezelk` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dildofag` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dildofuck` | 4 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dildofucking` | 33 | adult | kept | 🚀 New video just dropped: 049 Shower Dildo BJ and Fuck #BBW #Dildo #DildoFucking #DildoSuckingDildoBlowjob #MILF https://yourvids.com/vids/049-shower-dildo-bj-and-fuck#QYh5Lh #YourVids @yourvids.bsky.social |
| `#dildogagging` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dildoinass` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dildolecken` | 1 | adult | kept | NSFW 18+ Lesben beim Fetischsex zu dritt - lesbian.adultvideo.info #dildolecken #dildospiel #lesbian #nsfw #adult https://lesbian.adultvideo.info/lesben-beim-fetischsex-zu-dritt/?utm_source=mastodon&utm_medium=social&utm… |
| `#dildomachine` | 5 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dildoofconsequences` | 1 | non_adult | removed | So how is putting a "businessman" like Trump in the White House for a second time working out? if your answer is something like "just like his businesses worked out," go to the head of the class. "Trump Media owes $883.5… |
| `#dildoorvibrator` | 17 | adult | kept | 「phoenixriley」is LIVE! Click HERE to watch NEED MONEY? Sign up to CamSoda with this link NOW ! #american #hazeleyes #toys #tease #spank #shorthair #pawg #nosmoking #ass #lovense #footfetish #fingering #drinking #dirtytal… |
| `#dildoplay` | 91 | adult | kept | #pegging #bdsm #dildoplay #fisting #prolapse #gayfisting #fist #puppy #puppyplay #anal #rosebud #analgape #ffuck #fuckmachine #asshole #ass #gay #gayporn #bigass #bigprolapse |
| `#dildoride` | 3 | adult | kept | Big Stretch - Pushing my pussy to the limit with 4 dildos going up in size until I quit... edging throughout and begging you to let me cum! 😜 Coming soon to all sites #onlyfans #fansly #nsfw #nsfwbsky #dildo #dildoriding… |
| `#dildoriding` | 11 | adult | kept | Big Stretch - Pushing my pussy to the limit with 4 dildos going up in size until I quit... edging throughout and begging you to let me cum! 😜 Coming soon to all sites #onlyfans #fansly #nsfw #nsfwbsky #dildo #dildoriding… |
| `#dildosex` | 1 | adult | kept | NSFW 18+ Gelenkige Lesbe mit dem Dildo gefickt - lesbian.adultvideo.info #dildosex #dreckigelesben #lesbian #nsfw #adult https://lesbian.adultvideo.info/gelenkige-lesbe-mit-dem-dildo-gefickt/?utm_source=mastodon&utm_medi… |
| `#dildoslut` | 2 | adult | kept | #cdslut #dildoslut #slut #whore #slag magic trick I'm working on... |
| `#dildospiel` | 1 | adult | kept | NSFW 18+ Lesben beim Fetischsex zu dritt - lesbian.adultvideo.info #dildolecken #dildospiel #lesbian #nsfw #adult https://lesbian.adultvideo.info/lesben-beim-fetischsex-zu-dritt/?utm_source=mastodon&utm_medium=social&utm… |
| `#dildosucking` | 5 | adult | kept | 音轨和字幕分开选，不必是同一种语言。🔞 🎄 年终节日特卖：至12月31日全场七折，会员再享额外25%折扣。 #中文 #Tabooddhist #taboo #dildosucking #dildos #Taboodhist #taboofantasy #BitchSlapStudios #色情 #巨乳 #裸體 #成人 https://bitchslap.studio/zh/watch/tab-15670350-my-daughter-s… |
| `#dildosuckingdildoblowjob` | 4 | adult | kept | 🚀 New video just dropped: 049 Shower Dildo BJ and Fuck #BBW #Dildo #DildoFucking #DildoSuckingDildoBlowjob #MILF https://yourvids.com/vids/049-shower-dildo-bj-and-fuck#QYh5Lh #YourVids @yourvids.bsky.social |
| `#dildotour` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#dildovibrator` | 0 | adult | kept | (no stored samples) |
| `#dildovideo` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#eroticliterature` | 9 | adult | kept | For a Night of Fun Reading, Check Out All of My Books! #smut #erotica #eroticliterature #literotica #sexstory #EroticStory #AmWritingErotica www.amazon.com/dp/B0DR8Y1HVK |
| `#fanslynsfw` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#fanslyporn` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#fanslyslut` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#findomme` | 230 | adult | kept | Go into debt for me. It'll feel good I promise. #findom #findomme #finsub #paypig #humanatm #goth #gothdomme #humiliation #cuck #denial #edging #beta #kink #relapse |
| `#fuckmilf` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#fuckslut` | 9 | adult | kept | Don't let the wings fool you, I'm no angel 😈 Link in bio #tgirl #TS #transgirl #transwoman #transfem #fairy #fairyprincess #fae #fairycore #fairywings #lingerie #nightie #slut #dirtyslut #fuckslut #girlcock #OnlyFans #ma… |
| `#fucktographer` | 10 | adult | kept | That booty nice and round! 🖤 #fucktographer #hotel #butt #bigpoppamexmodels #culo #hotelfun #savannah #booty #thong #tattoos #topless |
| `#gay_yiff` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gayasfuck` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#gayblowjob` | 86 | adult | kept | POV: Tyler Rex worshipping this fat cock. He gags, breathes heavy, strokes the shaft and says “nice fat dick… I love it.” I fist his hair and push him into deepthroat — more gagging, throat full. Purple light, chain on, … |
| `#gayblowjobs` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaybukkake` | 2 | adult | kept | NSFW 18+ Cum Sperm Facial Drink Sexy Compilation #17 By Ve1988 - gay.adultvideo.info #GayBigCock #GayBukkake #gay #nsfw #adult https://gay.adultvideo.info/cum-sperm-facial-drink-sexy-compilation-17-by-ve1988/?utm_source=… |
| `#gaycreampie` | 9 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaycumshot` | 9 | adult | kept | NSFW 18+ Fresh Off Debut Eddie Dean Jerks His Impressive Cock Solo! - gay.adultvideo.info #GayCumshot #GayDaddy #gay #nsfw #adult https://gay.adultvideo.info/fresh-off-debut-eddie-dean-jerks-his-impressive-cock-solo/?utm… |
| `#gaycumslut` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaycumtribute` | 1 | adult | kept | NSFW 18+ UndieTwinks: Jock Levi jacks off his massive uncut cock in and out his cotton undies - gay.adultvideo.info #GayAmateur #GayCumTribute #gay #nsfw #adult https://gay.adultvideo.info/undietwinks-jock-levi-jacks-off… |
| `#gaydeepthroat` | 4 | adult | kept | NSFW 18+ Kevin Greys Deep Anal Plowing By Latino Hunk Cody Ethan - gay.adultvideo.info #GayDeepthroat #GayHD #gay #nsfw #adult https://gay.adultvideo.info/kevin-greys-deep-anal-plowing-by-latino-hunk-cody-ethan/?utm_sour… |
| `#gaydildo` | 17 | adult | kept | #gaydildo #gayselffuck #gayslut #gayNSFW #gaysex |
| `#gayfacialejaculation` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gayfansly` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaygangbang` | 35 | adult | kept | NSFW 18+ Sweet Danny Boy – Fratx - gay.adultvideo.info #GayAmateur #GayGangbang #gay #nsfw #adult https://gay.adultvideo.info/sweet-danny-boy-fratx/?utm_source=mastodon&utm_medium=social&utm_campaign=gay |
| `#gaygettingdildoed` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gayhairyfucks` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gayhandjob` | 10 | adult | kept | NEXT DOOR STUDIOS - Hot Exes Johnny Donovan & Ryder Owens Raw Fuck Each Other One Last Time #gaykissing #gayhandjob #gay69 |
| `#gayiff` | 1 | adult | kept | MS Paint thing I did for a friend with mouse, Sorta ASCI inspired. #furry #furryart #furryartnsfw #drawing #characterdesign #illustration #NSFW #GayNSFW #yiff #Gayiff #art #gayart #NSFWART #gayporn |
| `#gaymasturbate` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaymasturbating` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaymasturbation` | 2 | adult | kept | NSFW 18+ Self Care – SayUncle - gay.adultvideo.info #GayMasturbation #GaySoloMale #gay #nsfw #adult https://gay.adultvideo.info/out/?l=125841&amp;n=4ad2f2cd5b&utm_source=mastodon&utm_medium=social&utm_campaign=gay |
| `#gaymenfuck` | 5 | adult | kept | #gaymenfuck #hotgaysex #assfuck #assfucking #aggressiveassfuck #asspounding #moaning #gayvocal #musclebottom #muscletop #vocalgaysex #topass #gaybreeding |
| `#gaynipple` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaynippleplay` | 2 | adult | kept | NSFW - Nudity Rest your head in Daddy's sweaty armpit and play with my nipples while I stroke my cock. #gaynippleplay #gaydaddy #gaydom |
| `#gaynipplepumping` | 4 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaynipples` | 9 | adult | kept | Spun. Underside view of me fucking myself with my big dildo. #gayporn #gaynsfw #gaysex #gayexposed #gaynipples #blowingclouds #fumes #methclouds #partypnp #partynplay #gayzoom #zoomgay #pnpgay #gaypnp #methpig #gayporn #… |
| `#gayonlyfans` | 51 | adult | kept | When you take half your underwear drawer on a 🔥 photo/video shoot for OF/J4F, you gotta wash the sweat, baby oil, lube, precum... and other creamy fluids off of everything.... everything. #gay #MensUnderwear #just4fans #… |
| `#gayorgasm` | 53 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaypenis` | 9 | adult | kept | Pink looks good on me!!!! #gay #gaybear #gaymen #gaycock #gayhole #gaybutt #gaypenis #gayhairy #gayass #gayfurry |
| `#gaypornstar` | 26 | adult | kept | This week scheduled shows on https://pirrerlive.com/calendar/guys/ Become any of http://SuperTwinks.com sites member and claim your free 120 credits for chats and VOD Member of http://SuperTwinks.com network 5 sites for … |
| `#gaypornstarhopeful` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaypornstars` | 24 | adult | kept | Black and white... #gay #gayporn #gaypornstars #hotstud #straightguy Click link for hot videos: joshkosh.com |
| `#gayrimjob` | 2 | adult | kept | Sometimes you just need a good snack! #gaysex #gayporn #rimming #gayass #eatingass #gayrimjob |
| `#gayrule34` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaysextoy` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaysextoys` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaysmallpenishumiliation` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaysquirt` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gaythroatfucking` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#gayyiff` | 64 | adult | kept | #furryart #furry #furrysfw #furrynsfw #furrygay #gay #gayfurry #bara #wholesome #furrycute #furrybara #illustration #art #digitalart #furryartist #suggestive #furrysuggestive #yiff #gayyiff #yiffgay #Yaoi #furryyaoi #bl … |
| `#goonermasturbator` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#hentaicumtribute` | 8 | adult | kept | UTAU SOP - Kasane Teto #sop #animecumtribute #cumtribute #hentaicumtribute #2次元ぶっかけ #二次元ぶっかけ #二次絵ぶっかけ |
| `#hornyasfuck` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#hotwifebrasil` | 165 | adult | kept | #hotwife #cuckold #corno #cornomanso #cornootario #cuckoldbrasil #hotwifebrasil #hotwife #cuckoldhusband #meekcuckold #fuckmywife #porn #cuckoldporn #hotwifeporn #cuckoldloser #bareback |
| `#hugefuckingcock` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#invertednipplefetish` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#iwanttofuckherhentai` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#kinkymasturbate` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#matureshemalemasturbation` | 1 | adult | kept | NSFW 18+ Outdoor Shaving And Fucking - shemale.adultvideo.info #matureshemalemasturbation #outdoorsex #shemale #nsfw #adult https://shemale.adultvideo.info/outdoor-shaving-and-fucking/?utm_source=mastodon&utm_medium=soci… |
| `#milfcreampie` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#nipplefetish` | 7 | adult | kept | Wenn die Schleifen schon nicht richtig sitzen, stehen zumindest die #nipples- oder so. #Fishnetfriday #mood #naughtylist #naughtyornice #nipslip #fishnet #fishnets #sexy #eyescandy #vendrediseins #hardnips #boudoir #curv… |
| `#nipplesat1020` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#nipplesthesizeofbollocks` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#nipplestickers` | 1 | adult | kept | adult content Zinshidar Stickers Request for a Tentacle Monster patron Hi-res Download https://www.patreon.com/danmappart/posts/hi-res-downloads-177536948 #vampire #vampiregirl #tits #boobs #nipplestickers #sexy #art #ar… |
| `#nipplestimulation` | 1 | adult | kept | 🟢 Esposa Futanari al Desnudo 💦 Mangas H gratis en "Totohentai.com" #Totohentai #webtoon #Fetish #waifu #waifus #anime #animeart #animelover #animeartist #manga #animegirls #apron #bigballs #bigbreasts #bigpenis #darknipp… |
| `#nipplestorture` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#nipplestretching` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#nipplesuckers` | 2 | adult | kept | #mtf #nipples #chest #bdsm #sucktion #nipplesuckers Nipple suckers uwu Dms open. ooh amd my kofo if wana tip but dont have to ko-fi.com/imyoursuccubus |
| `#nipplesucking` | 1 | adult | kept | [NSFW] fox, dinosaur, gay, big pecs I actually drew this months ago. It makes sense to post it now since I finally got the rare Scavand in the game Another Eidos. He's a big-tit dino—I love him so much! ♡♡♡ #furry #furry… |
| `#nipplesuction` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#nsfwdoujin` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#nsfwonlyfans` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#nsfwrule34` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfans18` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansaccount` | 2 | non_adult | removed | Onlyfans-asiakkaita kohtasi massiivinen tietovuoto – yli 400 000 faniprofiilia viety Onlyfansin viestittelyssä käytetty alusta on joutunut tietomurron kohteeksi. Asiakkaiden arkaluonteisia tietoja on vuotanut vääriin käs… |
| `#onlyfansacid` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfansadvice` | 7 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfansalternative` | 5 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansamateur` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansapi` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfansasian` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfansautomation` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfansbabe` | 15 | adult | kept | Sexy in the city 🥵 More from this shoot on OF 🔗👇🏻 onlyfans.com/acydlynn67 #onlyfansbabe #onlyfana #onlyfansgirl #onlyfansmodel #OF #spicysky #spicymodel #spicywork #nsfwsky #nsfw #18+ #adultcontent #alt #altmodel #altbab… |
| `#onlyfansbabes` | 6 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansbbwbabe` | 6 | adult | kept | 🎯 🍆 🤤 💜 Check out some LIVE BBW Action: 👉👉👉 Live BBW Models 🎯 💋 👀 🖤 #bbwsky #onlyfansbbwbabe #kinksky #bbwaddict #kinky #slut #bbwporn #nsfwbsky #titties #milf #thickthighs #ssbbwmodel |
| `#onlyfansbeach` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansbedroom` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfansbikinis` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfansblonde` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansblondes` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansbr` | 4 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansbrasil` | 7 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfanscommunity` | 1 | adult | kept | When I talk dirty on my onlyfans I get reallly wet, I guess I just genuinely love doing the chats OnlyFans.com/kikiloverkink #onlyfansmodel #onlyfans #onlyfanscreator #onlyfanscommunity #ONLYFANS |
| `#onlyfanscontent` | 3 | non_adult | removed | New photos up where I'm lookin! 😜💋❤️ Check my OF for new content! TOUR ANNOUNCEMENT!!! 😁 Lethbridge December 21st to 27th 🎉😜 Book directly with me! Check my link tree! #touringcompanion #yegtoyql #onlyfanscontent #mature… |
| `#onlyfanscontentcreator` | 1 | mixed | removed | (orphaned: post absent from appview_posts) |
| `#onlyfanscrators` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfanscreator` | 68 | adult | kept | Don’t look at me like that, babe… unless you’re planning to do something about it. 😏💋 #internetgirlfriend #girlfriendvibes #flirtyvibes #spicycreator #onlyfanscreator #fanslycreator #afterdark #adultcreator #stephafterda… |
| `#onlyfanscreators` | 3 | adult | kept | Spanish 🐽 Daddy eager to suck My Dick and serve his Ass justfor.fans/homoamorart #bottom #pounding #breeding #gayporn #onlyfanscreators #gayboys #justforfans |
| `#onlyfansdeal` | 16 | adult | kept | Me and sis dancing so close… 🔥 Ready to watch? #cleavage #locktober #amateur #onlyfansdeal #nfsw #gooner #hips #emo #models #nudepics |
| `#onlyfansespa` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansexclusive` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansgay` | 20 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansgirls` | 38 | adult | kept | Let me abuse your wallet :3 #findom #nsfw #petite #paypigs #sellingcontent #onlyfansgirls #fanslymodels #ddlg #petplay #bdsm #kinkyseller |
| `#onlyfansgoth` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansgwiazdy` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfanshoe` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfansireland` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansking` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfanslink` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansmale` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansman` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfansmilf` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansmodel` | 63 | adult | kept | #tittytuesday #juggs #unlockt #streamate #tuesday #titties #fansly #tits #mycollection #boobs #fyp #sexygirl #hugetits #naughty #brunette #piercings #tattoos #pawg #bigboobies #spicycontent #onlyfansmodel #sellingcontent |
| `#onlyfansmom` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansmoms` | 9 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansnatural` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansnew` | 2 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfanso` | 5 | adult | kept | Get creative 🍏 #milf #boobs #bigtits #onlyfanso |
| `#onlyfansoutdoors` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfanspics` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfanspromo` | 24 | adult | kept | new angle unlocked 🐶🔓 #nsfw #blueskynsfw #goonsky #18+ #mdni #trans #nonbinary #queer #alt #tattoos #piercings #makeup #thicc #hairy #bush #thong #ThighHighs #socks #lingerie #ears #pet #pornpet #pup #puppy #goodboy #goo… |
| `#onlyfanspromote` | 20 | adult | kept | #cum watch me get #cumcovered and so much more on my #onlyfans ➡️ onlyfans.com/jenn_l #onlyfanspromotion #onlyfanspromote #sellingcontent #buyingcontent #contentcreator #nsfw #cumslut #cumshot #goodgirl #facialqueen #pet… |
| `#onlyfanspromotion` | 21 | adult | kept | #cum watch me get #cumcovered and so much more on my #onlyfans ➡️ onlyfans.com/jenn_l #onlyfanspromotion #onlyfanspromote #sellingcontent #buyingcontent #contentcreator #nsfw #cumslut #cumshot #goodgirl #facialqueen #pet… |
| `#onlyfansraw` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansreal` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansreviews` | 9 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfanssale` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansstars` | 8 | adult | kept | 🔥 Ny profil: Sophie Rain 🇺🇸 Sophie Rain, kjent som @sophieraiin, inviterer med en selvsikker setning: kom og finn ut hvorfor hun er den ledende jenta på OnlyFans. #onlyfans #onlyfansstars |
| `#onlyfanst` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfanstiktok` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfanstips` | 4 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfanstrans` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfansusa` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansverified` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#onlyfansvideo` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfanswhite` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#onlyfansx` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#orgasmatron` | 0 | adult | kept | (no stored samples) |
| `#orgasmcompilation` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#orgasmconfession` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#orgasmcontractions` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#orgasmcontrol` | 51 | adult | kept | So wet from edging/ruining for hours 🤤 😩 . Goon fuel? 😘 (food) (🔗 in bio) #nsfw #18+ #trans #nonbinary #transmasc #transmascnsfw #kink #orgasmcontrol #edging #ruined #gooner #gooning #bdsm #submissive #stoned #stoner #ed… |
| `#orgasmdenial` | 36 | adult | kept | Showing up pays. Every day you check in, your odds creep up a little. Miss one and it's back to square one 😏 Some of you are a week in now. Don't blow it. #orgasmdenial #chastity mayicum.today/?utm_source=bsky |
| `#orgasmdenied` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#orgasme` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#orgasmfree` | 1 | adult | kept | Lewd request, cuck, denial Can people just message me directly or respond to this when they cum? Or if you want to describe/ brag about a fun encounter? I haven't cum in 6 years. I want to hear about people enjoying and … |
| `#orgasmic` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#orgasming` | 2 | adult | kept | NSFW / adult I post for Cambunny members who like regular club notes, dirtier updates, and access that feels more personal than a public feed. #orgasming #alt https://cambunny.co.uk/NaughtyNatali |
| `#orgasmo` | 1 | adult | kept | todo es posible si lo deseas 🧿 #cachorra #pillada #messenger #touching #orgasmo #felicidad #eporner #lips |
| `#orgasmotron` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#orgasmsforothers` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisaboutit` | 1 | adult | kept | #fcf #precum #penisaboutit |
| `#penisarrhythmia` | 7 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisart` | 33 | adult | kept | Abstract - Digital art Inspired by a pic of @phrozen.bsky.social 🙏 #penisart #cockart #nsfwart #digitalart #pornart #bodypositive #eroticart #originalart #DigitalArtist |
| `#penisbate` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisbonding` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#peniscage` | 9 | adult | kept | on the terrasse of the #gayhotel get ready for #nakedbiking #gaybiking in #slaveoutfit now #fullynaked #totallynaked #nakedgay #gayslave wear #peniscage #gaychastitiy #malechastity #teamlocked #bdsmcollar #skinnygay #gay… |
| `#penischeck` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#peniseducation` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisejaculation` | 0 | adult | kept | (no stored samples) |
| `#penisenlargement` | 4 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisfacetrump` | 1 | non_adult | removed | Donald Trump has a face like a penis & his mouth is a pisshole. #Trump #PenisFaceTrump #Trump'sPissholeMouth |
| `#penisfunfacts` | 30 | adult | kept | PENIS FUN FACTS ______________________________________________________________ #PENISFUNFACTS #Gay #Penis #gayfunfacts #Gayinterest #gayfacts |
| `#penisgate` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisglans` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisgrande` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisgrowth` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penishead` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penishealth` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisjob` | 3 | adult | kept | Adult content CoO # 136.1c the even spicier dad version <3 #nsfw #furryart #pankallisti #curseofobscurity #malepov #slitpenetration #penisjob #frotting #prehensilepenis #cum #cuminside #footfocus #cumonfeet #incest furaf… |
| `#penisk` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisky` | 2 | non_adult | removed | #fitness #healing #wellness #penisky |
| `#penislove` | 2 | adult | kept | Queer 4 Jack Off. #FatCock #Circumcised #ThickCock #QueerForJackoff #TeamCut #Girth #MasturbationIsSex #PenisLove |
| `#penislover` | 3 | adult | kept | Samstags Latte 🐻 #bigcock #bigpenis #penis #penislover #gaycock #cocklover #uncutcock #fcf #scs #lowhangers #bigballs #foreskin #fatcock #schwul |
| `#penismall` | 1 | non_adult | removed | #TheMetalDogArticleList #Chaoszine Chat Pile release new in-studio session for KEXP https://chaoszine.net/chat-pile-kexp-in-studio-session/ #ChatPile #KEXP #WhoLovesTheSun #noiserock #sludge #PENISMALL #sessions #metal #… |
| `#penismarriage` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penismasturbation` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penismasturbator` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penison` | 0 | non_adult | removed | (no stored samples) |
| `#penisona` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#penispenispenis` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisphotography` | 1 | adult | kept | #penisphotography #cockphotography #8centimeter #penis #schlafferpenis #schwanz #dick #cock #scs #softcocksaturday #softiesaturday #sds #softdicksunday #softcocksunday #cockring #softPenis #softDick #softCock #limpPenis … |
| `#penispic` | 11 | adult | kept | #bigcock #boner #bigdick #DickPic #DickPics #CockPic #CockPics #Dick #Cock #Penis #PenisPic #Nude #Nudes #FullNude #NSFW #XXX #Explicit #AdultContent #Naked #BodyPics #Bulge #HardCock #ThickCock #BigDick #Uncut #Circumci… |
| `#penispills` | 4 | non_adult | removed | Hahahahaha losing his mind like trump? They all take cialis? Ketamine? #PenisPills rot your brains. |
| `#penisplay` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penispleasure` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisplug` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penispottery` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penispower` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penispride` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penispump` | 7 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penispumper` | 51 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penispumping` | 4 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisqc` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisquebec` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisquebecois` | 10 | adult | kept | Bon samedi tout en douceur ! Happy softie Saturday ! #scs #softcocksaturday #softie #balls #gay #gaycanadian #penisquebecois #gaymtl #gayqc |
| `#penisrock` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisscent` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penissex` | 1 | adult | kept | brb writing a love letter to my #penis #fcf #fatcockfriday #bator #gaybator #bateproud #gooner #gaygooner #edging #masturbator #masturbation #greasypenis #erection #cock #cockring #foreskin #uncut #balls #bush #hairyches… |
| `#penisshape` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penissize` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penissleeve` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penissnatcher` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penistaboo` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penistattoo` | 2 | adult | kept | Something new. 🖤 Love it. Thanks to the wonderful @mdinkberlin.bsky.social 💖 #scs #softcocksaturday #newtattoo #tattooeddick #DickTatoo #PenisTattoo #intimateTattoo #tattooedcock #intimtattoo #pierceddick #teamPA #pa #pr… |
| `#penistovagina` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penistower` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penistscoretest` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisvergleich` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisvsbrain` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#penisworship` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornoamatoriale` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornoban` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornobr` | 26 | adult | kept | chudai 🖼️: Unknown #gayporn #gaysex #gaynsfw #gayfucking #homonsfw #sex #porn #bbc #bwc #latinogaysex #pornogay #pornobr #gaybr #gaybrasil #gaysexbr #sexogay #brasilgay #brasilnsfw #latinogay #gaylatino #chudai #wataa ht… |
| `#pornocasero` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornoenzo` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornoestrella` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornoforpyros` | 1 | non_adult | removed | AUDIO: TEN BANDS- KROQ Acoustic Xmas, Universal Amp L.A. 12/12/93 DAT Master. On this date in history Dec 12 See comments #BlindMelon #Cracker #Cranberries #Primus #Belly #RageAgainsttheMachine #Violentfemmes #SmashingPu… |
| `#pornogay` | 46 | adult | kept | tinyurl.com/yeynxnzu My ass looks great from this angle. #gay #gaymuscle #gaysex #gayboy #gaydaddy #cocksucker #pornogay #sexogay #nsfw #gayporn #gaypornstar #stud #bareback #gayxxx #gayvid #culo #polla |
| `#pornogirl` | 1 | adult | kept | 🎄 #Monday #porn #porno #pornos #pornovideos #pornhub #xvideos #xhamster #sex #sexvideo #sexy #nudes #nude #pussy #anal #breast #nipple #vagina #ass #anus #bitch #nsfw #pornogirl #hot #MILF #bigass #bigcock #babesky #girl… |
| `#pornogra` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornograf` | 2 | adult | kept | 12 ticos fueron detenidos en operación internacional por difusión de pornografía infantil El OIJ detuvo a 12 costarricenses por su presunta participación en una red internacional de difusión de material de abuso sexual i… |
| `#pornografiaesesso` | 1 | adult | kept | Perché i giovani fanno sempre meno sesso. In Europa e negli Stati Uniti calano i rapporti sessuali tra le nuove generazioni. Dietro i numeri non c’è tanto una crisi di libido, quanto una carenza di occasioni concrete per… |
| `#pornografiainfantil` | 2 | adult | kept | 📰 Detienen a alumno de 18 años de colegio en Laja por almacenamiento de pornografía infantil La investigación se inició tras una denuncia de docentes de un liceo de la comuna, quienes advirtieron que el imputado habría v… |
| `#pornografic` | 1 | adult | kept | #FILM #PORNOGRAFIC allgraph.ro/advanced-sea... #JAROSŁAW #SKULSKI allgraph.ro/related-sear... #FRANCISCO #REIGUERA aepiot.ro/related-sear... #aePiot - headlines-world.com |
| `#pornografie` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornograhised` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornographic` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornographicart` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornographicfiction` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornographie` | 2 | adult | kept | Prendre la mesure de l'ampleur incroyable de la #pornographie médiatique pour prendre la mesure de l'ampleur désastreuse de la #frustration humaine en matière de #sexualité #manque : l'amour #crave : attention Complexe B… |
| `#pornographylaw` | 0 | adult | removed | (no stored samples) |
| `#pornographypresident` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornographyresearch` | 1 | non_adult | removed | DATE: December 8, 2026 at 08:00AM SOURCE: PSYPOST.ORG ** Research quality varies widely from fantastic to small exploratory studies. Please check research methods when conclusions are very important to you. ** ----------… |
| `#pornogrophy` | 1 | adult | kept | A vintage photo of Emily Valerie and Scarlett all together for their female only orgy #chudai #wataa #nude #naked #nudity #porn #porno #pornogrophy #gooner #gooning #goon #goonette #viral #sexy #fyp #hot #trending #titti… |
| `#pornogrpahy` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornonatvaberta` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornonbeta` | 2 | non_adult | removed | #pornonbeta brand new road to nowhere #creativecommons |
| `#pornopalace` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornopavl` | 0 | adult | removed | (no stored samples) |
| `#pornoronny` | 1 | non_adult | removed | Da er den Spitznamen nicht mag, finde ich, alle sollten #PornoRonny kennen. |
| `#pornos` | 3 | adult | kept | 🎄 #Monday #porn #porno #pornos #pornovideos #pornhub #xvideos #xhamster #sex #sexvideo #sexy #nudes #nude #pussy #anal #breast #nipple #vagina #ass #anus #bitch #nsfw #pornogirl #hot #MILF #bigass #bigcock #babesky #girl… |
| `#pornosexual` | 16 | adult | kept | Sex is simple now #pornosexual #gooning #porncaptions |
| `#pornounpalace` | 4 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornovideo` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornovideos` | 3 | adult | kept | 🎄 #Monday #porn #porno #pornos #pornovideos #pornhub #xvideos #xhamster #sex #sexvideo #sexy #nudes #nude #pussy #anal #breast #nipple #vagina #ass #anus #bitch #nsfw #pornogirl #hot #MILF #bigass #bigcock #babesky #girl… |
| `#pornstarbambilaflore` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornstarcock` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornstardeepfake` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornstarexperience` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornstarfeet` | 16 | adult | kept | #AnastasiaKnight #Footjob #FootFetish #TeamFootFetish #Feet #Toes #Soles #PornstarFeet |
| `#pornstarfilipino` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornstarmartini` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pornstars` | 94 | adult | kept | She's more than the aesthetic → flirtydeals.com/brazzers 🖤 #erotic #gothgirls #alternative #babe #alternativegirl #naughty #pussy #uncensored #gothicmodel #goth #peach #vag #thick #pornstars #brazzers Alt Porn Emo Porn G… |
| `#pornstarwife` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pussycreampie` | 6 | adult | kept | 🌟 💦 👁️ ❤️ Check out some LIVE CREAMPIE Action: 👉👉👉 Live Creampie Models ⚡ 🍆 👁️ 🧡 #impregnation #rawsex #analcreampie #pornsky #pussycreampie #squirting #nsfw #moaning #cum #bareback #goonsky #filledup |
| `#pussyfuck` | 13 | adult | kept | 🎯 🍑 👀 💖 Check out some LIVE Fuck Machine Action: 👉👉👉 Live Fuck Machines 🎯 👄 🤤 🧡 #pussyfuck #onlyfans #xxx #goonfuel #machinefucking #virgin #bondagegear #gearplay #robotfuck #buttplug #goonsky #hugedildo |
| `#pussyfucking` | 8 | adult | kept | #nsfw #nsfwbsky #nsfwsky #horny #18+ #amateur #threesome #3sum #ffm #homemade #girlfriend #spicysky #boobs #tits #pussy #cock #sex #fucking #pussyfucking #wetpussy #missionary |
| `#pussymasturbation` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pussyorgasm` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pussysquirt` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#pussysquirting` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#rule34art` | 1 | adult | kept | v2 with cum #malfoy #malfoid #harrypotter #DraconiaMalfoy #genderbend #nsfw #nsfwart #rule34 #rule34art #nsfwartist #fanart #wip #bigass #blowjob #blonde #pov #bigcock #commsopen #nsfwcomm #lewd #wip #comic |
| `#rule34artist` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#rule34at34` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#rule34disney` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#rule34fanart` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#rule34fortnite` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#rule34furry` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#rule34gay` | 0 | adult | kept | (no stored samples) |
| `#rule34overwatch` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#rule34xxx` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#sexiestpornstars` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#sextoycare` | 2 | non_adult | removed | A little curiosity can change the mood. 🔥 But before choosing a toy, look past the photos: check the material, cleaning instructions, weight and storage needs. Those details matter whether you're exploring solo pleasure,… |
| `#sextoydeals` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#sextoyfactory` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#sextoyman` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#sextoymart` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#sextoypig` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#sextoyreviews` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#sextoysaturday` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#sextoystore` | 1 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#sextoytour` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#sexyasfuck` | 2 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#sexysquirt` | 2 | adult | kept | (orphaned: post absent from appview_posts) |
| `#sissycumslut` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#slutsofonlyfans` | 3 | adult | kept | (orphaned: post absent from appview_posts) |
| `#sluttypornstar` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#squirtmilf` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#squirtporn` | 13 | adult | kept | (orphaned: post absent from appview_posts) |
| `#teasingcumslut` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#thong` | 556 | adult | kept | boyshorts ❤️ #gothgirls #altgirl #alt #alternative #girlswithtattoos #tattoos #tattooed #tatted #traditionaltattoos #androgynous #inkedmag #calvinklein #milf #redhead #ginger #milfs #thong #ass #booty #redheads #tattooed… |
| `#titfuck` | 26 | adult | kept | "We shouldn't have showered first, now I'll be late to work!" #AIgirl #AIart #titfuck #paizuri #busty #TitFuckTuesdAI - @belicious.bsky.social |
| `#titfuckdream` | 6 | adult | kept | (orphaned: post absent from appview_posts) |
| `#titfucktuesdai` | 4 | adult | kept | "We shouldn't have showered first, now I'll be late to work!" #AIgirl #AIart #titfuck #paizuri #busty #TitFuckTuesdAI - @belicious.bsky.social |
| `#titsuckingnipplefetish` | 9 | adult | kept | (orphaned: post absent from appview_posts) |
| `#tittyfucking` | 6 | adult | kept | (orphaned: post absent from appview_posts) |
| `#tittyfucktuesday` | 4 | adult | kept | (orphaned: post absent from appview_posts) |
| `#topless` | 811 | adult | kept | Naughty little kitty needs a pair of hands... #brunette #bigtits #petite #tattoo #cosplay #cute #lingerie #topless #sexy #naked |
| `#tscumslut` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#vaginacloseup` | 0 | adult | kept | (no stored samples) |
| `#vaginadentata` | 0 | adult | kept | (no stored samples) |
| `#vaginal` | 70 | adult | kept | #vaginal #nsfw #lewd 1e8191a119830edd8200eb5b2ee6c29… |
| `#vaginalcanal` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#vaginaldryness` | 1 | non_adult | removed | Sécheresse vaginale : les oestrogènes locaux restent sous-prescrits malgré leur efficacité ❓ Qu'est-ce que le syndrome génito-urinaire de la ménopause ? ❓ Les oestrogènes locaux sont-ils efficaces contre la sécheresse va… |
| `#vaginalfingering` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#vaginalfisting` | 1 | adult | kept | "My New Girlfriend Is Highly Unusual" is a free and complete short story about anal fisting among other activities at prowank.com/my-new-girlf... an uncensored website. You don't even have to sign up to enjoy! ( #anal, #… |
| `#vaginalfootjob` | 1 | adult | kept | Adult content hot mom feet ❤️ #pankallisti #footjob #vaginalfootjob #footinsertion #temperatureplay #incest #vaginalfootplay #nsfw #lesbian #furryart furaffinity.net/view/67278853/ |
| `#vaginalfootplay` | 1 | adult | kept | Adult content hot mom feet ❤️ #pankallisti #footjob #vaginalfootjob #footinsertion #temperatureplay #incest #vaginalfootplay #nsfw #lesbian #furryart furaffinity.net/view/67278853/ |
| `#vaginalintercourse` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#vaginalpenetration` | 1 | adult | kept | Limonya 🍰 https://cake.ski/video/5478/limonya?ref=mastodon #NSFW #Porn #Masturbating #Solo #VaginalPenetration |
| `#vaginalpentration` | 1 | adult | kept | Furry: Nudity/Genitals, Sex Despite their sizes they seem to get along quite well~ Art by @NitroDS #sergal #female #sex #sizedifference #male #demon #dog #vaginalpentration #anthro |
| `#vaginalplay` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#vaginals` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#vaginalsex` | 84 | adult | kept | Download #NSFW 🎮 Fantasy Date - Version 0.64 Tags: #Visualnovel #3DCG #Analsex #Bigass #Bigtits #Gay #Handjob #Harem #Interracial #Oralsex #Titjob #Vaginalsex #Milf About: Fantasy Date is an adult anime character dating … |
| `#vaginanoise` | 0 | adult | kept | (no stored samples) |
| `#vibratorclitorgasm` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#vibratortease` | 1 | adult | kept | (orphaned: post absent from appview_posts) |
| `#vibratory` | 7 | non_adult | removed | (orphaned: post absent from appview_posts) |
| `#yiffnsfw` | 0 | adult | kept | (no stored samples) |
| `#yiffporn` | 1 | adult | kept | 🖋️: Butterchalk 💕Stretched to the Limit😫 #furry #furryporn #knot #yiff #nsfw #filled #porn #yiffporn #doggy #creampie #sizedifference |

## One sample line per removal (full text)

One full (un-truncated) sample post text per removed tag — 39 sections in table order, re-queried from `appview_posts.text`; `(no stored post text)` where the sample post is absent from `appview_posts` or its text is empty. The clean-context names pruned in `0fa6cc42` are included. The 10 names restored by the same-day review findings are kept and have no section here.

Owner-asserted six (kept regardless of samples, per the owner's 2026-12-14 leaked-post judgement call): `#topless` `#thong` `#booty` `#butt` `#culo` `#fucktographer` — all six also judge-classified `adult` with samples present.

Spot-check overrides (judge said `adult`, removed anyway): `#pornographylaw` (0 rows), `#pornopavl` (0 rows) — names read as context/ambiguous rather than an unambiguous sexual act/sex-organ/porn term, and the zero-row/missing-sample rule keeps only unambiguous names. `#hornyasfuck` (2 rows, both orphaned), `#penisfunfacts` (30 rows), `#peniseducation` (1 row) and `#penishealth` (1 row) were first removed on the same spot-check/clean-context grounds (the latter two among the 9 clean-context names pruned in `0fa6cc42`), but the same-day review findings restored them — their names are unambiguous porn/sex-organ terms, and under the name-fallback rule that governs when samples are ambiguous, read educational or are missing.

### `#assholesdontgiveafuckaboutanyoneelse` (1 rows, class `non_adult`)

(no stored post text)

### `#dildoofconsequences` (1 rows, class `non_adult`)

So how is putting a "businessman" like Trump in the White House for a second time working out?
if your answer is something like "just like his businesses worked out," go to the head of the class.
"Trump Media owes $883.5 million against $3 million a quarter in sales. The family has been paid, and the faithful are holding the bag, which is how every Trump business story has ended for 40 years, from the casinos to the university to the steaks. This time he did it from the Oval Office, with a country’s worth of regulators working for him - who won’t be for much longer."
The technical term for this is "collapse," and Trump is doing it to the US government at the same time he's sticking it to his investors.
#Crypto #Grifting #Trump #DildoOfConsequences https://deanblundell.substack.com/p/the-grift-is-out-of-gas-inside-the

### `#gayasfuck` (1 rows, class `non_adult`)

(no stored post text)

### `#onlyfansaccount` (2 rows, class `non_adult`)

Onlyfans-asiakkaita kohtasi massiivinen tietovuoto – yli 400 000 faniprofiilia viety
Onlyfansin viestittelyssä käytetty alusta on joutunut tietomurron kohteeksi. Asiakkaiden arkaluonteisia tietoja on vuotanut vääriin käsiin vuosina 2024–2025.
https://yle.fi/a/74-20261072
#Sosiaalinenmedia #Onlyfans #Onlyfansaccount #Tietovuoto #Tietoturva #Asiakastiedot #Internet #Tietosuoja #Henkilötiedot #Bigdata #Tietojaviestintärikokset #Mot #Ulkomaat

### `#onlyfansacid` (1 rows, class `non_adult`)

(no stored post text)

### `#onlyfansadvice` (7 rows, class `non_adult`)

(no stored post text)

### `#onlyfansapi` (1 rows, class `non_adult`)

(no stored post text)

### `#onlyfansasian` (1 rows, class `non_adult`)

(no stored post text)

### `#onlyfansautomation` (1 rows, class `non_adult`)

(no stored post text)

### `#onlyfansbedroom` (1 rows, class `non_adult`)

(no stored post text)

### `#onlyfansbikinis` (1 rows, class `non_adult`)

(no stored post text)

### `#onlyfanscontent` (3 rows, class `non_adult`)

New photos up where I'm lookin! 😜💋❤️
Check my OF for new content!

TOUR ANNOUNCEMENT!!! 😁 
Lethbridge
December 21st to 27th 🎉😜

Book directly with me!

Check my link tree! 

#touringcompanion #yegtoyql #onlyfanscontent #maturecontent

### `#onlyfanscontentcreator` (1 rows, class `mixed`)

(no stored post text)

### `#onlyfanscrators` (1 rows, class `non_adult`)

(no stored post text)

### `#onlyfanshoe` (1 rows, class `non_adult`)

(no stored post text)

### `#onlyfansking` (1 rows, class `non_adult`)

(no stored post text)

### `#onlyfansman` (1 rows, class `non_adult`)

(no stored post text)

### `#onlyfansnew` (2 rows, class `non_adult`)

(no stored post text)

### `#onlyfansreviews` (9 rows, class `non_adult`)

(no stored post text)

### `#onlyfanstrans` (1 rows, class `non_adult`)

(no stored post text)

### `#onlyfansverified` (1 rows, class `non_adult`)

(no stored post text)

### `#penisfacetrump` (1 rows, class `non_adult`)

Donald Trump has a face like a penis & his mouth is a pisshole. #Trump #PenisFaceTrump #Trump'sPissholeMouth

### `#penisky` (2 rows, class `non_adult`)

#fitness
#healing
#wellness
#penisky

### `#penismall` (1 rows, class `non_adult`)

#TheMetalDogArticleList
#Chaoszine
Chat Pile release new in-studio session for KEXP
https://chaoszine.net/chat-pile-kexp-in-studio-session/
#ChatPile #KEXP #WhoLovesTheSun #noiserock #sludge #PENISMALL #sessions #metal #music #Chaoszine

### `#penison` (0 rows, class `non_adult`)

(no stored post text)

### `#penisona` (1 rows, class `non_adult`)

(no stored post text)

### `#penispills` (4 rows, class `non_adult`)

Hahahahaha losing his mind like trump?
They all take cialis? Ketamine?

#PenisPills rot your brains.

### `#pornoforpyros` (1 rows, class `non_adult`)

AUDIO: TEN BANDS- KROQ Acoustic Xmas, Universal Amp L.A. 12/12/93 DAT Master. 

On this date in history Dec 12 See comments
#BlindMelon #Cracker #Cranberries #Primus #Belly #RageAgainsttheMachine #Violentfemmes #SmashingPumpkins #PornoforPyros #HenryRollins
sacramentomusicarchive.com/1993/12/12/r...

### `#pornographylaw` (0 rows, class `adult`)

(no stored post text)

### `#pornographyresearch` (1 rows, class `non_adult`)

DATE: December 8, 2026 at 08:00AM
SOURCE: PSYPOST.ORG
** Research quality varies widely from fantastic to small exploratory studies. Please check research methods when conclusions are very important to you. **
-------------------------------------------------
TITLE: Why you watch porn might matter more than how often, according to a year-long study of 309 couples
URL: https://www.psypost.org/why-you-watch-porn-might-matter-more-than-how-often-according-to-a-year-long-study-of-309-couples/
New research published in Archives of Sexual Behavior suggests that how pornography relates to a couple’s sex life depends less on how often partners watch it than on why they watch and whether their use feels out of control. Tracking more than 300 couples over a year, the study found that men’s use of pornography for sexual pleasure was linked to better sexual function for both partners, and their use for self-exploration to better sexual function for their partners. Meanwhile, problematic pornography use among women and gender-diverse participants was linked to lower sexual function in their partners.
Pornography use is defined in this study as intentionally viewing or listening to sexually explicit photos, videos, audio, or text. It is widespread among partnered adults, with prior surveys estimating that 71% to 92% of men and 34% to 83% of women in mixed-sex couples use it. Led by Beáta Bőthe of the University of Montreal, the research team examined how multiple dimensions of pornography use relate to both partners’ sexual well-being over 12 months.
Looking beyond how often partners watch
A central distinction in this field separates viewing frequency from problematic pornography use, which refers to repetitive, hard-to-control viewing that brings distress or negative life consequences. Watching pornography often does not automatically mean a person’s use is problematic. In earlier research on frequent pornography viewers by the lead author and colleagues, non-problematic frequent viewers outnumbered problematic ones by three to six times, with problematic users reporting higher depressive symptoms, greater boredom susceptibility, and lower self-esteem.
Personal beliefs can also separate how often people watch from whether they feel their use is out of control. A 2026 two-year study of American adults found that individuals who morally disapproved of pornography tended to watch it less frequently, yet reported stronger feelings that their use was problematic. Beyond frequency and control, people turn to pornography for varied reasons, from arousal and curiosity to coping with stress or boredom, and the authors drew on a theoretical model proposing that these contexts help shape whether outcomes are positive, neutral, or negative.
Sexual well-being reflects how a person evaluates their sex life across multiple areas: sexual satisfaction, physical sexual function, sexual distress, and how often partners are sexually active together. Previous findings on pornography and sexual well-being have been mixed, partly because most studies surveyed individuals at a single point in time rather than tracking both partners. Even couple-based research points to complex patterns.
A daily diary study of romantic couples by two of the same authors found daily pornography use unrelated to relationship satisfaction overall, while same-day links to desire and partnered sex varied by gender and relationship type.
“In the scientific literature, the findings are quite mixed regarding how porn use relates to sexual well-being. These inconsistencies stem from several limitations of previous studies,” Bőthe, the study’s lead author, an assistant professor in the Department of Psychology at the University of Montreal and director of the Sexuality, Technology, and Addictions Research Lab, told PsyPost.
“For example, most studies focus on individuals and don’t examine how one’s porn use may affect their partner. Other studies simply ask about the frequency of porn use without considering why someone watches porn. Therefore, we wanted to conduct a comprehensive study among couples to examine how different aspects of porn use (including frequency of use, motivations, and dysregulated use) are associated with one’s own and their partner’s sexual well-being over time.”
Tracking 309 couples over a year
To follow couples over a longer stretch, the researchers recruited partners in Canada and the United States through online ads on Facebook and Reddit, email lists, and word of mouth. Eligible couples had to be at least 18 years old, understand English or French, have lived together for at least a year, and have been sexually active together at least once in the prior three months. After removing incomplete surveys, failed attention checks, and 20 couples who separated during the year, the final sample included 309 intact couples, or 618 adults.
Participants averaged about 33 years old and had been together for roughly seven years on average. The sample included 317 women (51%), 288 men (47%), and 13 gender-diverse individuals (2%). Nearly 70% were living together without being married, about 68% had no children, roughly two-thirds identified as French Canadian, and nearly three-quarters identified as heterosexual.
Each partner independently completed online questionnaires at baseline and again 12 months later. They reported how often they had used pornography over the past three months and completed a 24-item scale covering eight motivations: sexual pleasure, sexual curiosity, fantasy, boredom avoidance, lack of sexual satisfaction, emotional distraction or suppression, stress reduction, and self-exploration.
To assess problematic use over the previous six months, participants answered 18 questions measuring symptoms such as feeling that pornography is central to daily life, needing more for the same satisfaction, personal or relationship conflict, distress when unable to watch, and failed attempts to cut back.
Sexual well-being was measured through four separate assessments: a sexual satisfaction scale, a sexual distress scale, average monthly partnered sexual frequency across both partners, and physical sexual function over the past four weeks. For sexual function, participants chose either a male-bodied questionnaire assessing erections and orgasm or a female-bodied version assessing arousal, lubrication, and orgasm, with the female-bodied scores rescaled to match.
Using dyadic longitudinal statistical models, the researchers examined how each person’s baseline habits related to their own and their partner’s well-being a year later, adjusting for initial well-being and both partners’ masturbation frequency. They also tested whether the associations differed by gender, and applied a correction to limit false positives from the large number of comparisons, a step the authors noted was added during peer review rather than preregistered.
Different patterns across genders and partners
Across the sample as a whole, none of the links between baseline pornography habits and sexual well-being one year later remained statistically significant after adjusting for multiple comparisons. A few weak overall associations appeared before that correction, such as between self-exploration motivation and higher partner satisfaction, but they did not hold up under stricter testing. Regardless of gender, no statistically significant link emerged between watching pornography more frequently and worse sexual well-being a year later.
Associations between viewing frequency, viewing motivations, or problematic use and how often couples had sex a year later were not statistically significant. Contrary to what the researchers expected for men, associations between using pornography for stress relief or emotional distraction and later sexual function or sexual distress were also not statistically significant for any gender. Controlling for both partners’ masturbation frequency did not change the pattern of results.
Distinct patterns emerged once the authors examined men, women, and gender-diverse participants separately. Among men, more frequent pornography use at baseline was associated with better sexual function and lower sexual distress for themselves one year later. Men who watched pornography for sexual pleasure tended to report better sexual function a year later, and their partners reported better sexual function as well. Men who watched for self-exploration also had partners with better sexual function one year later.
In the authors’ reading, pornography used for arousal and masturbation may act as a supplemental sexual outlet that helps balance differences in sexual desire between partners, potentially easing pressure to engage in partnered sex. They also propose that men who explore their desires through pornography may build sexual creativity or learn techniques that make partnered sex more physically rewarding for their partners.
Among women, associations between pornography frequency, motivations, or problematic use and their own sexual well-being a year later were not statistically significant. However, women who scored higher on problematic pornography use had partners with lower sexual function one year later. Women who watched pornography out of sexual curiosity also had partners who reported lower sexual function a year later.
The authors suggest that partners of someone struggling with hard-to-control pornography use may worry about those habits or find them difficult to navigate, which could dampen their own desire or arousal. For sexual curiosity, the researchers speculate that when women enthusiastically introduce unfamiliar sexual ideas inspired by pornography, some partners might feel intimidated or experience performance concerns, though the authors note these proposed explanations have not yet been directly tested.
Among the 13 gender-diverse participants, higher problematic pornography use was similarly associated with lower partner sexual function one year later, while watching for sexual pleasure was linked to higher partner sexual satisfaction. The authors suggest that because sex education rarely covers transgender or non-normative sexuality, pornography may provide a low-risk space for pleasure and comfort with one’s sexuality that carries into partnered intimacy. Because this subgroup was so small, however, the researchers caution that these patterns are exploratory.
A few links also ran in the reverse direction, from baseline well-being to later motivations. For example, higher initial sexual distress was associated with lower sexual curiosity motivation a year later among men and gender-diverse participants, lower boredom-avoidance motivation among men, and lower self-exploration motivation among women, while better baseline sexual function in men predicted stronger pleasure motivation.
Putting the findings in context
“I believe the most important finding of our study is that the associations between porn use and sexual well-being are quite complex, that gender differences are important, and that partners may also be affected by one’s own porn use,” Bőthe said. “For example, some motivations for porn use may be associated with better sexual well-being for men, while using porn in a problematic, dysregulated manner may be associated with worse sexual well-being for one’s partner over time.”
These results align with another study examining pornography viewing habits and motivations. In that research, watching for pleasure or curiosity was linked to higher viewing frequency and less sexual withdrawal, whereas coping with stress was tied to problematic use and emotional withdrawal from intimacy.
The findings also fit alongside a day-to-day study of couple behavior by several of the same authors, which tracked positive and negative interactions between partners over 35 days rather than sexual well-being over a one-year follow-up. That study similarly linked pleasure-oriented use to more positive partner interactions and coping-oriented use to more hostile daily behavior, which the authors of the new paper suggest may help explain why coping motives relate more to everyday relationship friction than to year-later sexual well-being.
Caveats and next steps
There are a few things to keep in mind when interpreting these findings. Although the study followed couples across a full year, its observational design cannot establish cause and effect. The authors also note that the two-wave statistical model they used has drawn methodological criticism because it cannot fully separate stable traits between people from changes within the same person over time, meaning future studies with three or more time points are needed.
The sample also limits how broadly the results apply. Only 13 gender-diverse individuals participated, and the couples overall were mostly well-educated, childless, French Canadian, and sexually satisfied, with only 2.9% scoring above the cutoff for problematic pornography use at baseline. Excluding the 20 couples who separated during the year also means the findings may not represent couples under heavier strain.
Finally, the survey did not measure whether partners watched pornography together or in secret, what types of content they viewed, whether viewing occurred during masturbation, or whether either partner morally disapproved of pornography, all of which could shape how pornography fits into a couple’s sex life.
“Even though we tried our best to recruit as many gender-diverse individuals as possible, their subsample was quite small, so the results should be interpreted with caution,” Bőthe explained. “Another thing I have to note is that we had a longitudinal design and asked our participants the same questions twice over one year. However, this doesn’t mean that, for example, some porn use motivations lead to better or worse sexual well-being over time. These are just associations observed over a one-year period, and other factors may play a role in them.”
“As I mentioned above, other factors may play a role in how porn use relates to better or worse sexual well-being,” Bőthe added. “So, we’re currently conducting another longitudinal study among couples to better understand how emotions and different experiences may relate to couples’ sexuality and porn use. We’re still recruiting couples, both those who use porn and those who don’t. If anyone is interested, they can contact us at starlab.emotions.couples@gmail.com.”
The study, “Associations Between Frequency, Motivations, and Problematic Pornography Use and Sexual Well-Being: A Dyadic Prospective Study Among Couples,” was authored by Beáta Bőthe, Marie-Pier Vaillancourt-Morel, Anaïka François, Aurélie Michaud, Émilie Gaudet, Alice Girouard, and Sophie Bergeron.
URL: https://www.psypost.org/why-you-watch-porn-might-matter-more-than-how-often-according-to-a-year-long-study-of-309-couples/
-------------------------------------------------
Private, vetted email list for mental health professionals: https://www.clinicians-exchange.org
Unofficial Psychology Today Xitter to toot feed at Psych Today Unofficial Bot @PTUnofficialBot
-------------------------------------------------
#psychology #counseling #socialwork #psychotherapy @psychotherapist @psychotherapists @psychology @socialpsych @socialwork @psychiatry #mentalhealth #psychiatry #healthcare #depression #psychotherapist #SexualHealth #RelationshipResearch #CouplesStudy #PornographyResearch #SexualWellbeing #PsychologyResearch #Intimacy #HealthyRelationships #ResearchNews #ScienceNews

### `#pornonbeta` (2 rows, class `non_adult`)

#pornonbeta brand new road to nowhere #creativecommons

### `#pornopavl` (0 rows, class `adult`)

(no stored post text)

### `#pornoronny` (1 rows, class `non_adult`)

Da er den Spitznamen nicht mag, finde ich, alle sollten #PornoRonny kennen.

### `#sextoycare` (2 rows, class `non_adult`)

A little curiosity can change the mood. 🔥 But before choosing a toy, look past the photos: check the material, cleaning instructions, weight and storage needs. Those details matter whether you're exploring solo pleasure, couples' toys or realistic dolls. We're sharing practical adult-product notes here, without pretending to be customers. This page is maintained by the SoldDolls team. solddolls.com/en/ #AdultWellness #SexToyCare #Intimacy

### `#sextoymart` (1 rows, class `non_adult`)

(no stored post text)

### `#sextoystore` (1 rows, class `non_adult`)

(no stored post text)

### `#sexyasfuck` (2 rows, class `non_adult`)

(no stored post text)

### `#vaginaldryness` (1 rows, class `non_adult`)

Sécheresse vaginale : les oestrogènes locaux restent sous-prescrits malgré leur efficacité

❓ Qu'est-ce que le syndrome génito-urinaire de la ménopause ?
❓ Les oestrogènes locaux sont-ils efficaces contre la sécheresse vaginale ?

#menopause #womenshealth #vaginaldryness

### `#vibratory` (7 rows, class `non_adult`)

(no stored post text)
