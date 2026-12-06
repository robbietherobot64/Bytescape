#!/usr/bin/env bash
# issue-deploy.sh — production deploy for a gate-2-passed (status/fixed)
# issue. Owner/agent-invoked manually (docs/deploy.md flow); the 2026-12-06
# lean cutover removed the old class-D loop invocation — dispatch.sh never
# calls this. Ledger/frozen/proof-comment gates below still apply.
#
# Contract: EXACTLY ONE prod deploy per fix commit. Consumed shas live in
# $LEDGER (sha-first lines) AND/OR as an on-issue proof comment carrying
# $DEPLOY_MARKER + the sha — either counts as consumed (owner: implement
# BOTH). The freeze file ($FROZEN) is a second, independent skip (owner
# do-not-deploy / grandfathered issues).
#
# Resolution: newest fix/gh-<n>-* branch head (committer date) if fix branches
# exist; else rewrite/v2 head ONLY when the issue carries a merged-PR proof
# comment ("PR merged:"); else nothing to deploy (local log, no comment, no
# ledger write — owner: safe no-op for the no-branch path).
#
# Deploy: web first, then backend, reusing the sanctioned deploy scripts and
# docs/deploy.md's backup→.new→mv→restart pattern. The web script's typed
# confirmation is fed on stdin (unattended, target still printed + verified
# by the script itself). Ledger + proof comment are written only after BOTH
# succeed; any failure exits nonzero and the loop retries next cycle
# (deploys are idempotent; assets-before-index ordering makes web re-runs
# safe).
#
# Usage: issue-deploy.sh <issue-number> [--dry-run]
set -euo pipefail

n="${1:?usage: issue-deploy.sh <issue-number> [--dry-run]}"
DRY=0
[ "${2:-}" = "--dry-run" ] && DRY=1

REPO="robbietherobot64/Bytescape"
DEPLOY_MARKER='<!-- bytescape-pipeline-deploy -->'
DEPLOY_DIR="$HOME/Bytescape-dispatch/deploys"
LEDGER="$DEPLOY_DIR/ledger"
FROZEN="$DEPLOY_DIR/frozen"
REPO_DIR="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)" # repo the scripts live in
PROD_HOST="root@test.bytescape.social"  # both sites share one box (docs/deploy.md)
PROD_ROOT="/srv/bytescape/frontend"     # web script's typed-confirmation target

# Cron-clean environment: nvm node + cargo are not on cron's PATH.
export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"
[ -s "$HOME/.nvm/nvm.sh" ] && . "$HOME/.nvm/nvm.sh"
export GH_CONFIG_DIR="${GH_CONFIG_DIR:-$HOME/snap/gh/640/.config/gh}"

mkdir -p "$DEPLOY_DIR"
touch "$LEDGER"

log() { printf '%s %s\n' "$(date -u +%FT%TZ)" "$*"; }

TOKEN="$(gh auth token)"
[ -n "$TOKEN" ] || { log "deploy fail #$n: gh auth token empty"; exit 1; }
export GH_TOKEN="$TOKEN"

# --- skip gates ------------------------------------------------------------
# Freeze file: one bare issue number per line, `#` comments (its own header).
if grep -qxF "$n" "$FROZEN" 2>/dev/null; then
  log "deploy skip #$n: frozen (freeze file: grandfathered / owner do-not-deploy)"
  exit 0
fi

labels=$(gh api "repos/$REPO/issues/$n" --jq '[.labels[].name] | join(",")')
case ",$labels," in
  *,status/fixed,*) : ;;
  *) log "deploy skip #$n: status/fixed not present (labels: ${labels:-none})"; exit 0 ;;
esac

# --- resolve fix sha -------------------------------------------------------
sha=""
while read -r cand; do
  [ -n "$cand" ] && { sha="$cand"; break; }
done < <(git -C "$REPO_DIR" for-each-ref --sort=-committerdate \
           --format='%(objectname)' "refs/heads/fix/gh-$n-*")

if [ -z "$sha" ]; then
  # No fix branch: only rewrite/v2 head counts as "fix already merged" when
  # the issue carries a fix-pr-verify merged-PR proof. Otherwise log-only.
  if gh api "repos/$REPO/issues/$n/comments?per_page=100" --paginate \
      | jq -rs '[.[] | select(.body | contains("PR merged:"))] | length' | grep -q '^[1-9]'; then
    sha="$(git -C "$REPO_DIR" rev-parse rewrite/v2)"
    log "deploy #$n: no fix branch — merged-PR proof present, resolving rewrite/v2 head $sha"
  else
    log "deploy skip #$n: no fix branch and no merged-PR proof — nothing to deploy (local log only)"
    exit 0
  fi
fi

# --- consumed checks (ledger OR on-issue proof marker, either counts) ------
if grep -q "^$sha" "$LEDGER"; then
  log "deploy skip #$n: sha $sha already in ledger — already deployed (exactly one prod deploy per fix commit)"
  exit 0
fi
if gh api "repos/$REPO/issues/$n/comments?per_page=100" --paginate \
    | jq -rs --arg M "$DEPLOY_MARKER" --arg s "$sha" \
      '[.[] | select(.body | contains($M)) | select(.body | contains($s))] | length' \
    | grep -q '^[1-9]'; then
  # Proof comment consumed it (e.g. catch-up session) — self-heal into ledger.
  printf '%s %s proof-comment issue #%s\n' "$sha" "$(date -u +%FT%TZ)" "$n" >>"$LEDGER"
  log "deploy skip #$n: sha $sha found in on-issue proof comment — already deployed (ledger updated)"
  exit 0
fi

if [ "$DRY" = 1 ]; then
  log "dry deploy #$n: would prod-deploy fix commit $sha (web via deploy:prod:web, then backend rebuild+swap)"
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

log "deploy #$n: web — deploy:prod:web at $sha (PROD_DEPLOY=1, confirmation fed on stdin)"
# The script's typed confirmation is the target root; parse it from the
# script itself so there is no second copy of the path to drift.
# Evaluate the script's own ROOT assignment (literal or ${VAR:-default}).
confirm="$(bash -c 'PROD_ROOT='"$PROD_ROOT"'; eval "$(grep -m1 "^ROOT=" "$1")"; printf %s "$ROOT"' _ "$WT/scripts/deploy-web-prod.sh")"
[ "$confirm" = "$PROD_ROOT" ] || { log "deploy fail #$n: unexpected ROOT '$confirm' in deploy script"; exit 1; }
( cd "$WT" && printf '%s\n' "$confirm" | PROD_DEPLOY=1 npm run deploy:prod:web )

log "deploy #$n: backend — cargo build at $sha (shared target dir)"
( cd "$WT/bytescape-server" && CARGO_TARGET_DIR="$REPO_DIR/bytescape-server/target" \
    cargo build --release )

log "deploy #$n: backend swap on $PROD_HOST (/opt/bytescape/bytescape-server, backup→.new→mv→restart)"
ssh -o BatchMode=yes -o ConnectTimeout=15 "$PROD_HOST" \
  "cp -a /opt/bytescape/bytescape-server /opt/bytescape/bytescape-server.bak.\$(date +%Y%m%d-%H%M%S)"
scp -o BatchMode=yes -o ConnectTimeout=15 \
  "$REPO_DIR/bytescape-server/target/release/bytescape-server" \
  "$PROD_HOST:/opt/bytescape/bytescape-server.new"
ssh -o BatchMode=yes -o ConnectTimeout=15 "$PROD_HOST" \
  'chmod +x /opt/bytescape/bytescape-server.new && \
   mv /opt/bytescape/bytescape-server.new /opt/bytescape/bytescape-server && \
   systemctl restart bytescape.service'

log "deploy #$n: verify — backend health (localhost:8080 on box) + served web bundle"
health=""
for _ in 1 2 3 4 5 6 7 8 9 10; do
  health="$(ssh -o BatchMode=yes -o ConnectTimeout=15 "$PROD_HOST" \
    'curl -fsS localhost:8080/api/health' 2>/dev/null)" && break
  sleep 2
done
[ -n "$health" ] || { log "deploy fail #$n: backend health check never passed after restart"; exit 1; }
served="$(curl -fsS https://bytescape.social/login | grep -o 'index-[A-Za-z0-9_-]*\.js' | head -1)"
[ -n "$served" ] || { log "deploy fail #$n: could not read served bundle hash"; exit 1; }
log "deploy #$n: health=$health served=$served"

# --- record: ledger FIRST, then proof comment (both = consumed) ------------
printf '%s %s deployed issue #%s\n' "$sha" "$(date -u +%FT%TZ)" "$n" >>"$LEDGER"
gh api -X POST "repos/$REPO/issues/$n/comments" -f body="${DEPLOY_MARKER}"$'\n\n'"Gate-2 prod deploy: fix commit \`$sha\` deployed (issue #$n) — web bundle \`$served\` served from bytescape.social, backend rebuilt at \`$sha\` and health-checked (\`$health\`). Exactly one prod deploy per fix commit; recorded in the deploy ledger." >/dev/null
log "deploy #$n: done — sha $sha ledgered + proof comment posted"
