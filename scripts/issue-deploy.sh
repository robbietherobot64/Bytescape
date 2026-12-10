#!/usr/bin/env bash
# issue-deploy.sh — production deploy for a gate-2-passed (status/fixed)
# issue. Invoked by dispatch.sh's terminal-close branch BEFORE closing the
# issue (owner directive 2026-12-07: "fixed" = pushed to prod) and manually
# (docs/deploy.md flow). Ledger/frozen/proof-comment gates below still apply.
#
# Exit codes (dispatch.sh terminal branch contract):
#   0 = deployed / already consumed / frozen / label-gate skip -> may close
#   1 = deploy attempt failed -> caller leaves the issue open, next 2-min
#       tick retries (deploys are idempotent)
#   7 = nothing deployable -> caller parks "fixed but nothing deployable
#       — needs human"
#
# Contract: EXACTLY ONE prod deploy per fix commit. Consumed shas live in
# $LEDGER (sha-first lines) AND/OR as an on-issue proof comment carrying
# $DEPLOY_MARKER + the sha — either counts as consumed (owner: implement
# BOTH), and both are PER ISSUE (a sha ledgered for another issue records a
# thin per-issue proof here instead of a second deploy). The freeze file
# ($FROZEN) is a second, independent skip (owner do-not-deploy / grandfathered
# issues).
#
# Resolution (merge-on-done convention — fixes merge into rewrite/v2 and fix
# branches may be deleted): (a) newest fix/gh-<n>-* branch head (committer
# date) if fix branches exist; (b) else rewrite/v2 head when a fix commit sha
# cited in the issue's comments is an ancestor of rewrite/v2 (the merge landed
# it — deploys everything merged so far incl. this fix); (c) else nothing
# deployable: ONE log line `deploy fail #<n>: nothing deployable`, exit 7
# (no comment, no ledger write).
#
# Deploy: web first, then backend, reusing the sanctioned deploy scripts and
# docs/deploy.md's backup→.new→mv→restart pattern. The web script's typed
# confirmation is fed on stdin (unattended, target still printed + verified
# by the script itself). Ledger + proof comment are written only after BOTH
# succeed; any failure exits nonzero and the loop retries next cycle
# (deploys are idempotent; assets-before-index ordering makes web re-runs
# safe).
#
# Usage: issue-deploy.sh <issue-number> [--dry-run] [test]
#   The optional `test` keyword (or TEST=1 in the environment) selects the
#   TEST lane: identical sha resolution, consumed checks, and rc contract
#   (0/1/7) — but the test build is CUMULATIVE (baseline + every open issue's
#   fix head + every previously deployed closed issue's fix head + this sha,
#   merged by scripts/test-deploy-union.sh), so one
#   issue's test deploy never knocks out another issue's already-deployed
#   fix — and it deploys via `npm run deploy:test:web` + the test backend
#   swap (/opt/bytescape-test, bytescape-test.service, :8081), records into
#   the test ledger, and posts the test proof marker. The freeze file is
#   PROD-only and is NOT consulted in test mode.
set -euo pipefail

n="${1:?usage: issue-deploy.sh <issue-number> [--dry-run] [test]}"
DRY=0
TEST_MODE=0
[ "${TEST:-0}" = "1" ] && TEST_MODE=1
for a in "${@:2}"; do
  case "$a" in
    --dry-run) DRY=1 ;;
    test) TEST_MODE=1 ;;
  esac
done

REPO="robbietherobot64/Bytescape"
DEPLOY_MARKER='<!-- bytescape-pipeline-deploy -->'
TEST_MARKER='<!-- bytescape-pipeline-deploy-test -->'
DEPLOY_DIR="$HOME/Bytescape-dispatch/deploys"
LEDGER="$DEPLOY_DIR/ledger"
TEST_LEDGER="$DEPLOY_DIR/test-ledger"
FROZEN="$DEPLOY_DIR/frozen"

# Lane parameterization (owner 2026-12-07): prod path stays byte-identical
# except for these variables; test lane swaps targets/marker/ledger only.
MARKER="$DEPLOY_MARKER"
if [ "$TEST_MODE" = 1 ]; then
  MARKER="$TEST_MARKER"
  LEDGER="$TEST_LEDGER"
  LANE="test"
  REMOTE_BIN="/opt/bytescape-test/bytescape-server"
  UNIT="bytescape-test.service"
  HEALTH_URL="localhost:8081/api/health"
  SERVED_URL="https://test.bytescape.social/login"
else
  LANE="prod"
  REMOTE_BIN="/opt/bytescape/bytescape-server"
  UNIT="bytescape.service"
  HEALTH_URL="localhost:8080/api/health"
  SERVED_URL="https://bytescape.social/login"
fi
REPO_DIR="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)" # repo the scripts live in
PROD_HOST="root@test.bytescape.social"  # both sites share one box (docs/deploy.md)
PROD_ROOT="/srv/bytescape/frontend"     # web script's typed-confirmation target

# Cron-clean environment: nvm node + cargo are not on cron's PATH.
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"
[ -s "$HOME/.nvm/nvm.sh" ] && . "$HOME/.nvm/nvm.sh"
export GH_CONFIG_DIR="${GH_CONFIG_DIR:-$HOME/snap/gh/640/.config/gh}"

mkdir -p "$DEPLOY_DIR"
# DRY must not create/mutate any ledger (test-ledger stays absent under --dry-run)
[ "$DRY" = 1 ] || touch "$LEDGER"

log() { printf '%s %s\n' "$(date -u +%FT%TZ)" "$*"; }

TOKEN="$(gh auth token)"
[ -n "$TOKEN" ] || { log "deploy fail #$n: gh auth token empty"; exit 1; }
export GH_TOKEN="$TOKEN"

# --- skip gates ------------------------------------------------------------
# Freeze file: one bare issue number per line, `#` comments (its own header).
# PROD-only (owner 2026-12-07): frozen issues still deploy to the TEST lane.
if [ "$TEST_MODE" = 0 ] && grep -qxF "$n" "$FROZEN" 2>/dev/null; then
  log "deploy skip #$n: frozen (freeze file: grandfathered / owner do-not-deploy)"
  exit 0
fi

labels=$(gh api "repos/$REPO/issues/$n" --jq '[.labels[].name] | join(",")')
case ",$labels," in
  *,status/fixed,*) : ;;
  *,status/fix-proposed,*) [ "$TEST_MODE" = 1 ] || { log "deploy skip #$n: status/fixed not present (labels: ${labels:-none})"; exit 0; } ;;
  *) log "deploy skip #$n: status/fixed not present (labels: ${labels:-none})"; exit 0 ;;
esac

# --- resolve fix sha -------------------------------------------------------
# resolved_canonical: deploy=push (owner grant 2026-12-09) marker — records
# WHICH ref resolution chose, so the push block at the end pushes the same
# thing the deploy served. Set only by resolution (b) below; (a) leaves it
# empty (fix branch, re-derived by sha-match in the push block).
resolved_canonical=""
# (a) newest fix branch head, if any fix/gh-<n>-* branch still exists
sha=""
while read -r cand; do
  [ -n "$cand" ] && { sha="$cand"; break; }
done < <(git -C "$REPO_DIR" for-each-ref --sort=-committerdate \
           --format='%(objectname)' "refs/heads/fix/gh-$n-*")

if [ -z "$sha" ]; then
  # (b) merge-on-done: branch deleted after merge, but the issue's comments
  # cite a fix commit that IS contained in rewrite/v2 -> deploy rewrite/v2
  # head (everything merged so far, incl. this fix).
  head_sha="$(git -C "$REPO_DIR" rev-parse rewrite/v2)"
  while read -r c; do
    [ -n "$c" ] || continue
    full="$(git -C "$REPO_DIR" rev-parse --verify --quiet "$c^{commit}" 2>/dev/null || true)"
    [ -n "$full" ] || continue
    if git -C "$REPO_DIR" merge-base --is-ancestor "$full" "$head_sha"; then
      sha="$head_sha"
      resolved_canonical="rewrite/v2"   # deploy=push: resolution (b) deployed rewrite/v2 head
      log "deploy #$n: no fix branch — comment sha $full is an ancestor of rewrite/v2, resolving rewrite/v2 head $sha"
      break
    fi
  done < <(gh api "repos/$REPO/issues/$n/comments?per_page=100" --paginate \
             | jq -rs 'add | map(.body // "") | join("\n")' \
             | grep -oE '\b[0-9a-f]{7,40}\b' | sort -u || true)
fi

if [ -z "$sha" ]; then
  # (c) nothing deployable — exit 7 (no comment, no ledger write)
  log "deploy fail #$n: nothing deployable"
  exit 7
fi

# --- consumed checks (ledger OR on-issue proof marker, either counts) ------
# Per-issue aware (owner 2026-12-07): sha ledgered for THIS issue -> skip;
# sha ledgered for a DIFFERENT issue already reached prod there — post a thin
# proof comment on THIS issue referencing that deploy, append a ledger line
# for THIS issue too (both = consumed for #<n>), exit 0 so the close proceeds
# with per-issue proof and NO second deploy.
prev_line="$(grep -m1 "^$sha " "$LEDGER" || true)"
if [ -n "$prev_line" ]; then
  prev_issue="$(sed -n 's/.*issue #\([0-9][0-9]*\).*/\1/p' <<<"$prev_line")"
  if [ -z "$prev_issue" ] || [ "$prev_issue" = "$n" ]; then
    log "deploy skip #$n: sha $sha already in ledger for issue ${prev_issue:-unknown} — already deployed (exactly one $LANE deploy per fix commit)"
    exit 0
  fi
  if [ "$DRY" = 1 ]; then
    log "dry deploy #$n: sha $sha already deployed for issue #$prev_issue — would post per-issue proof comment + ledger line for #$n, exit 0"
    exit 0
  fi
  gh api -X POST "repos/$REPO/issues/$n/comments" -f body="${MARKER}"$'\n\n'"Gate-2 $LANE deploy proof: fix commit \`$sha\` already reached $LANE via the deploy for issue #$prev_issue (ledger line: \`$prev_line\`) — recorded here for issue #$n under the exactly-one-$LANE-deploy-per-fix-commit contract; no second deploy." >/dev/null
  printf '%s %s deployed issue #%s (same sha as issue #%s deploy)\n' "$sha" "$(date -u +%FT%TZ)" "$n" "$prev_issue" >>"$LEDGER"
  log "deploy #$n: sha $sha already deployed for issue #$prev_issue — per-issue proof comment + ledger line recorded (no second deploy)"
  exit 0
fi
if gh api "repos/$REPO/issues/$n/comments?per_page=100" --paginate \
    | jq -rs --arg M "$MARKER" --arg s "$sha" \
      'add | [.[] | select(((.body // "") | sub("^\\s+"; "")) | startswith($M)) | select(.body | contains($s))] | length' \
    | grep -q '^[1-9]'; then
  # Proof comment consumed it (e.g. catch-up session) — self-heal into ledger.
  if [ "$DRY" = 1 ]; then
    log "dry deploy #$n: sha $sha found in on-issue proof comment — already deployed (dry: ledger self-heal skipped)"
    exit 0
  fi
  printf '%s %s proof-comment issue #%s\n' "$sha" "$(date -u +%FT%TZ)" "$n" >>"$LEDGER"
  log "deploy skip #$n: sha $sha found in on-issue proof comment — already deployed (ledger updated)"
  exit 0
fi

if [ "$DRY" = 1 ]; then
  if [ "$TEST_MODE" = 1 ]; then
    log "dry test-deploy #$n: would deploy fix commit $sha to the test lane as a cumulative build (baseline + open + previously-deployed closed fix heads + this sha; web via deploy:test:web, then test backend rebuild+swap to $REMOTE_BIN)"
  else
    log "dry deploy #$n: would prod-deploy fix commit $sha (web via deploy:prod:web, then backend rebuild+swap)"
  fi
  exit 0
fi

# --- deploy ----------------------------------------------------------------
WT="$(mktemp -d /tmp/bytescape-issue-deploy.XXXXXX)"
cleanup() { git -C "$REPO_DIR" worktree remove --force "$WT" >/dev/null 2>&1 || rm -rf "$WT"; }
trap cleanup EXIT
rmdir "$WT"
git -C "$REPO_DIR" worktree add --detach "$WT" "$sha" >/dev/null
# Pre-seed node_modules into the checkout; the web script's own ln -sfn then
# copies these operand paths into ITS build worktree (symlink chain resolves).
ln -s "$REPO_DIR/node_modules" "$WT/node_modules"
ln -s "$REPO_DIR/apps/web/node_modules" "$WT/apps/web/node_modules"

if [ "$TEST_MODE" = 1 ]; then
  # Cumulative test build (issue #93): the test lane always ships the UNION
  # of every open issue's fix head + this fix on top of the baseline, so a new
  # deploy can never knock out another issue's previously deployed fix. Merge
  # happens in the deploy worktree above (after the node_modules symlinks);
  # conflict -> park with an on-issue comment (rc 7), never a knockout.
  base="$("$REPO_DIR/scripts/test-deploy-union.sh" baseline "$REPO_DIR" || true)"
  [ -n "$base" ] || { log "deploy fail #$n: no rewrite/v2/main baseline for cumulative test deploy"; exit 7; }
  union="$("$REPO_DIR/scripts/test-deploy-union.sh" union "$REPO_DIR" "$REPO" "$n" "$sha" || true)"
  mrc=0
  cfiles="$("$REPO_DIR/scripts/test-deploy-union.sh" merge "$WT" "$base" "$union" "$sha")" || mrc=$?
  case "$mrc" in
    0)
      # rc 0 stdout = space-joined union members SKIPPED as merge-conflicting
      # (overlap-tolerant): they are NOT in the built tree — listed as
      # not-live below. live union = requested union minus skipped.
      skipped="$cfiles"
      live_union=""
      for u in $union; do
        skip=0
        for s in $skipped; do [ "$u" = "$s" ] && skip=1 && break; done
        [ "$skip" = 1 ] || live_union="${live_union:+$live_union }$u"
      done
      cfiles=""
      ;;
    1)
      log "deploy fail #$n: cumulative test merge conflict on: ${cfiles:-unknown files}"
      # Deliberately NO $MARKER here: consumed checks match marker+sha, and a
      # parked conflict comment must never count as a deploy proof.
      gh api -X POST "repos/$REPO/issues/$n/comments" -f body="Test-lane cumulative merge conflict (issue #$n): building the cumulative test set (fix \`$sha\` against baseline \`$base\`) conflicts on: \`${cfiles:-unknown}\`. No test deploy happened - parked for human resolution (rebase the overlapping fix branch onto rewrite/v2, or land one fix first)." >/dev/null || true
      exit 7 ;;
    *)
      log "deploy fail #$n: cumulative test merge failed (rc=$mrc): ${cfiles:-unknown}"
      exit 1 ;;
  esac
  built="$(git -C "$WT" rev-parse HEAD)"
  log "deploy #$n: cumulative test build $built - base $base${live_union:+ fix heads: $live_union} + issue sha $sha (mirror of scripts/test-deploy-union.sh)${skipped:+ (NOT live - conflicting fix heads skipped: $skipped)}"
  log "deploy #$n: web — deploy:test:web at $built (cumulative build; issue sha $sha, test lane, mirror of scripts/deploy-web-test.sh)"
  ( cd "$WT" && npm run deploy:test:web )
else
  log "deploy #$n: web — deploy:prod:web at $sha (PROD_DEPLOY=1, confirmation fed on stdin)"
  # The script's typed confirmation is the target root; parse it from the
  # script itself so there is no second copy of the path to drift.
  # Evaluate the script's own ROOT assignment (literal or ${VAR:-default}).
  confirm="$(bash -c 'PROD_ROOT='"$PROD_ROOT"'; eval "$(grep -m1 "^ROOT=" "$1")"; printf %s "$ROOT"' _ "$WT/scripts/deploy-web-prod.sh")"
  [ "$confirm" = "$PROD_ROOT" ] || { log "deploy fail #$n: unexpected ROOT '$confirm' in deploy script"; exit 1; }
  ( cd "$WT" && printf '%s\n' "$confirm" | PROD_DEPLOY=1 npm run deploy:prod:web )
fi

log "deploy #$n: backend — cargo build at ${built:-$sha} (shared target dir)"
( cd "$WT/bytescape-server" && CARGO_TARGET_DIR="$REPO_DIR/bytescape-server/target" \
    cargo build --release )

log "deploy #$n: backend swap on $PROD_HOST ($REMOTE_BIN, backup→.new→mv→restart $UNIT)"
# Backup name computed LOCALLY so the health gate below restores the exact
# backup this deploy just made (no remote clock/glob ambiguity).
bak_ts="$(date +%Y%m%d-%H%M%S)"
ssh -o BatchMode=yes -o ConnectTimeout=15 "$PROD_HOST" \
  "cp -a $REMOTE_BIN $REMOTE_BIN.bak.$bak_ts"
scp -o BatchMode=yes -o ConnectTimeout=15 \
  "$REPO_DIR/bytescape-server/target/release/bytescape-server" \
  "$PROD_HOST:$REMOTE_BIN.new.$$"
ssh -o BatchMode=yes -o ConnectTimeout=15 "$PROD_HOST" \
  "chmod +x $REMOTE_BIN.new.$$ && \
   mv $REMOTE_BIN.new.$$ $REMOTE_BIN && \
   systemctl restart $UNIT"

log "deploy #$n: verify — backend health gate ($HEALTH_URL on box) + served web bundle"
# Health gate (owner 2026-12-09, after the DEAD test-server incident: a
# startup migration ran for minutes without binding the port, the process
# died, and nothing noticed): poll until the port binds AND /api/health
# answers — one check covers both, since the health endpoint only responds
# once the port is listening. Budget is minutes-generous: first boot after a
# schema change runs migrations BEFORE listening (observed ~88s 2026-12-08;
# startup migrations can legitimately take minutes): 96 attempts x 5s = 480s
# of sleep plus ssh time.
wait_healthy() {
  local i out
  for i in $(seq 1 96); do
    if out="$(ssh -o BatchMode=yes -o ConnectTimeout=15 "$PROD_HOST" \
      "curl -fsS $HEALTH_URL" 2>/dev/null)" && [ -n "$out" ]; then
      printf '%s' "$out"
      return 0
    fi
    sleep 5
  done
  return 1
}
if ! health="$(wait_healthy)"; then
  # Gate failure: capture the unit's journal for the report, restore the
  # backup THIS deploy just made, restart, and re-gate (rollback must bring
  # the previous healthy state back before we report).
  journal="$(ssh -o BatchMode=yes -o ConnectTimeout=15 "$PROD_HOST" \
    "journalctl -u $UNIT -n 200 --no-pager" 2>&1 || true)"
  log "deploy fail #$n: backend health gate timed out ($HEALTH_URL never answered after ~8min) — $UNIT journal tail: $(printf '%s' "$journal" | tr '\n' ';')"
  log "deploy #$n: rollback — restoring $REMOTE_BIN.bak.$bak_ts, restarting $UNIT"
  if ! ssh -o BatchMode=yes -o ConnectTimeout=15 "$PROD_HOST" \
    "cp -a $REMOTE_BIN.bak.$bak_ts $REMOTE_BIN && systemctl restart $UNIT"; then
    log "deploy fail #$n: rollback restore FAILED (ssh/cp/restart) — $UNIT may be DOWN, needs human"
    exit 1
  fi
  if health="$(wait_healthy)"; then
    log "deploy fail #$n: rollback OK — previous binary restored, $UNIT healthy again; deploy NOT recorded (rc 1, retry next tick)"
  else
    log "deploy fail #$n: ROLLBACK ALSO FAILED — $UNIT still unhealthy after restoring $REMOTE_BIN.bak.$bak_ts; needs human"
  fi
  exit 1
fi
served="$(curl -fsS "$SERVED_URL" | grep -o 'index-[A-Za-z0-9_-]*\.js' | head -1)"
[ -n "$served" ] || { log "deploy fail #$n: could not read served bundle hash"; exit 1; }
log "deploy #$n: health=$health served=$served"

# Test-lane probe receipts (owner 2026-12-07): content-type on /login and
# /oauth/client-metadata.json, carried verbatim in the test proof comment.
if [ "$TEST_MODE" = 1 ]; then
  probe_login="$(curl -sI https://test.bytescape.social/login \
    | tr -d '\r' | grep -i '^content-type:' | head -1)"
  probe_meta="$(curl -sI https://test.bytescape.social/oauth/client-metadata.json \
    | tr -d '\r' | grep -i '^content-type:' | head -1)"
  [ -n "$probe_login" ] && [ -n "$probe_meta" ] \
    || { log "deploy fail #$n: test probe receipts empty (login='$probe_login' meta='$probe_meta')"; exit 1; }
fi

# --- record: ledger FIRST, then proof comment (both = consumed) ------------
printf '%s %s deployed issue #%s\n' "$sha" "$(date -u +%FT%TZ)" "$n" >>"$LEDGER"
if [ "$TEST_MODE" = 1 ]; then
  # Keep the cumulative build reachable after the worktree is removed (same
  # object store) and expose "what's live on the test lane" as a ref.
  git -C "$REPO_DIR" update-ref refs/bytescape/test-deploy "$built"
  gh api -X POST "repos/$REPO/issues/$n/comments" -f body="${MARKER}"$'\n\n'"Gate-2 test deploy proof: fix commit \`$sha\` deployed to the TEST lane (issue #$n) — cumulative test build \`$built\` = baseline \`$base\` + fix heads${live_union:+: $live_union} + this fix (open issues and previously deployed closed fixes coexist; no knockouts)${skipped:+; NOT live (merge-conflicting fix heads skipped): $skipped}; web bundle \`$served\` served from test.bytescape.social, backend rebuilt at \`$built\` and health-checked (\`$health\`, localhost:8081); probes: \`$probe_login\` / \`$probe_meta\`. Recorded in the test-ledger (test gate; prod remains gated)." >/dev/null
else
  gh api -X POST "repos/$REPO/issues/$n/comments" -f body="${DEPLOY_MARKER}"$'\n\n'"Gate-2 prod deploy: fix commit \`$sha\` deployed (issue #$n) — web bundle \`$served\` served from bytescape.social, backend rebuilt at \`$sha\` and health-checked (\`$health\`). Exactly one prod deploy per fix commit; recorded in the deploy ledger." >/dev/null
fi
log "deploy #$n: done — sha $sha ledgered ($LANE ledger) + $LANE proof comment posted"

# --- deploy=push (owner grant 2026-12-09: "Deploy = Push") ----------------
# Reached ONLY after rc 0 above: deploy succeeded AND the ledger line is
# written. rc 1 (retry) and rc 7 (park) exit before this point and push
# nothing. Push the EXACT ref just deployed to GitHub: TEST lane = the fix
# branch whose head was built/served (sha matches the local branch head);
# PROD lane = rewrite/v2 when resolution (b) deployed its head, else main.
# Plain pushes only (no force); GitLab origin is PARKED and never touched.
# Headless-safe: GH_CONFIG_DIR (snap gh config, cron has no TTY) + GH_TOKEN
# (exported above) feed git's gh credential helper — no prompt possible.
# Push failure NEVER fails the deploy: warn and exit 0.
push_branch=""
push_reason=""
if [ "$TEST_MODE" = 1 ]; then
  push_branch="$(git -C "$REPO_DIR" for-each-ref --sort=-committerdate \
    --format='%(refname:strip=2) %(objectname)' "refs/heads/fix/gh-$n-*" 2>/dev/null \
    | awk -v s="$sha" '$2 == s {print $1; exit}')"
  push_reason="fix branch of the $LANE deploy (deployed head $sha)"
else
  if [ -n "$resolved_canonical" ]; then
    push_branch="$resolved_canonical"
    push_reason="canonical branch deployed ($resolved_canonical head $sha)"
  elif git -C "$REPO_DIR" merge-base --is-ancestor "$sha" main 2>/dev/null; then
    push_branch="main"
    push_reason="main contains deployed sha $sha"
  else
    push_branch="$(git -C "$REPO_DIR" branch --contains "$sha" 2>/dev/null \
      | sed 's/^[* ]*//' | grep -Ex 'main|rewrite/v2' | head -n1)"
    [ -n "$push_branch" ] && push_reason="deployed sha $sha contained in $push_branch"
  fi
fi
if [ -z "$push_branch" ]; then
  log "deploy warning #$n: no local branch for deployed ref $sha — deploy=push skipped (deploy stays successful)"
else
  push_rc=0
  push_out="$(git -C "$REPO_DIR" push github "$push_branch" 2>&1)" || push_rc=$?
  if [ "$push_rc" -ne 0 ]; then
    log "deploy warning #$n: deploy=push FAILED for branch $push_branch (deployed sha $sha stays successful; push manually): $(printf '%s' "$push_out" | tr '\n' ' ')"
  else
    log "deploy #$n: deploy=push $push_branch ($push_reason): $(printf '%s' "$push_out" | tr '\n' ' ')"
  fi
fi
