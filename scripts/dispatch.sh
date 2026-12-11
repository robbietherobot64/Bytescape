#!/usr/bin/env bash
# dispatch.sh — lean label-state issue dispatcher (replaces issue-dispatch-loop.sh).
# State lives ONLY in GitHub labels; evidence in comments; log = append-only.
# Policy ifs, in order: (a) round cap, (b) agent-working skip/crash,
# (c) dispatch (deny-re-dispatch posts the verbatim owner-notes citation).
set -euo pipefail
DRY=0; for a in "$@"; do case "$a" in --dry-run) DRY=1 ;; esac; done
REPO="robbietherobot64/Bytescape"
DEPLOY_SH="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)/issue-deploy.sh"
LOG_DIR=/home/korendian/Bytescape-dispatch/logs; LOG="$LOG_DIR/loop.log"
TEST_MARKER='<!-- bytescape-pipeline-deploy-test -->'
TEST_LEDGER="$HOME/Bytescape-dispatch/deploys/test-ledger"
export GH_CONFIG_DIR="${GH_CONFIG_DIR:-$HOME/snap/gh/640/.config/gh}"
export PATH="$HOME/.local/bin:$PATH"

# Spawn source: cron vs manual. Manual runs self-label every spawn/round/terminal
# line so they can never masquerade as pipeline proof. Walk up to 3 parents —
# cron runs the line via /bin/sh -c: bash(script) -> sh -> cron.
SRC=manual
_p=$PPID
for _ in 1 2 3; do
  [ -n "$_p" ] || break
  _c=$(ps -o comm= -p "$_p" 2>/dev/null || true)
  case "$_c" in cron) SRC=cron; break ;; esac
  _p=$(ps -o ppid= -p "$_p" 2>/dev/null | tr -d ' ' || true)
done

# Model auth (owner 2026-12-05; restored verbatim from old-issue-dispatch-loop.sh):
# spawns run ollama-cloud/mimo-v2.6-flash and MUST NOT fall through to kimi's
# stored OAuth (its 5-hour quota 429'd #12 three times). ~/.bashrc's
# non-interactive guard sits above the export, so cron never inherits the key —
# extract it from there. Value is NEVER echoed. Fail-closed guard below, after
# log() is defined.
[ -n "${OLLAMA_CLOUD_API_KEY:-}" ] || OLLAMA_CLOUD_API_KEY="$(
  sed -n 's/^export OLLAMA_CLOUD_API_KEY=//p' "$HOME/.bashrc" | tail -1 |
    sed -e "s/^['\"]//" -e "s/['\"]\$//")"
export OLLAMA_CLOUD_API_KEY

TOKEN="${GH_TOKEN:-$(gh auth token)}"
api() { GH_TOKEN="$TOKEN" gh api "$@"; }
log() { printf '%s %s\n' "$(date -u +%FT%TZ)" "$*" >>"$LOG"; [ "$DRY" = 1 ] && printf 'dry: %s\n' "$*" || true; }

# Additive-label normalization (GitHub UI clicks only ADD labels, never remove):
# an issue can accumulate several status/* labels (owner adds status/approved while
# status/triage still present, etc.). Strip lesser status labels so every branch's
# ",$L," match sees a coherent set, logging 'normalize #N: kept <X>, stripped <Y,Z>'.
# Precedence: declined > deployed > fixed > fix-rejected > agent-working >
# fix-proposed > approved > needs-fix > triage. status/deployed (owner directive
# 2026-12-08: "fixed issues change to deployed once they have been deployed")
# is the highest-precedence terminal machine outcome: it outranks fixed, so
# normalize strips a leftover status/fixed off a deployed issue and never
# re-adds fixed to it. Owner-only verdicts (approved/fixed/declined) + the
# pipeline-set status/deployed are NEVER stripped unless a higher verdict
# coexists (approved survives alongside fix-proposed/agent-working etc.; fixed
# survives unless declined or deployed also present; deployed survives unless
# declined also present). Logs only when something is actually stripped.
# Updates caller's L.
label_normalize() { # $n  (reads/updates caller's L)
  local n="$1" x y k
  local ORD="status/declined status/deployed status/fixed status/fix-rejected status/agent-working status/fix-proposed status/approved status/needs-fix status/triage"
  local OWN="status/approved status/fixed status/declined status/deployed"
  local present=() ns=() _tok=()
  mapfile -t _tok < <(tr ',' '\n' <<<"$L")
  for x in "${_tok[@]}"; do
    [ -n "$x" ] || continue
    if [[ "$x" == status/* ]]; then present+=("$x"); else ns+=("$x"); fi
  done
  [ ${#present[@]} -le 1 ] && return 0   # nothing to normalize
  # keep = owner-only verdicts surviving owner-only supersession (owner actions
  # never silently unwound: approved survives alongside fix-proposed etc., a
  # lower owner verdict is stripped only when a higher one coexists)
  #         + the highest status label by ORD (single-winner normalization).
  local keep=() higher
  for x in "${present[@]}"; do
    case " $OWN " in *" $x "*) ;; *) continue ;; esac
    higher=0
    for y in "${present[@]}"; do
      [ "$y" = "$x" ] && continue
      case " $OWN " in *" $y "*) ;; *) continue ;; esac
      # y precedes x in ORD => y higher, x superseded
      if awk -v o="$ORD" -v a="$y" -v b="$x" 'BEGIN{exit !(index(o,a)>0 && index(o,a)<index(o,b))}'; then
        higher=1; break
      fi
    done
    [ "$higher" = 1 ] && continue
    keep+=("$x")
  done
  # single winner by ORD over ALL present labels (approved outranks triage, so
  # owner-gate-1 approve + leftover triage collapses to just approved)
  local best=""
  for x in "${present[@]}"; do
    if [ -z "$best" ]; then best=$x; continue; fi
    if awk -v o="$ORD" -v a="$x" -v b="$best" 'BEGIN{exit !(index(o,a)>0 && (index(o,b)==0 || index(o,a)<index(o,b)))}'; then
      best=$x
    fi
  done
  local inkeep=0
  for k in ${keep[@]+"${keep[@]}"}; do [ "$best" = "$k" ] && inkeep=1 && break; done
  [ "$inkeep" = 0 ] && keep+=("$best")
  # strip = present - keep
  local strip=()
  for x in "${present[@]}"; do
    local inkeep=0 k
    for k in ${keep[@]+"${keep[@]}"}; do [ "$x" = "$k" ] && inkeep=1 && break; done
    [ "$inkeep" = 0 ] && strip+=("$x")
  done
  [ ${#strip[@]} -eq 0 ] && return 0       # nothing strippable (owner-only preserved)
  local args=()
  for x in "${strip[@]}"; do args+=(--remove-label "$x"); done
  if [ "$DRY" != 1 ]; then
    gh issue edit "$n" --repo "$REPO" "${args[@]}" >/dev/null
  fi
  log "normalize #$n: kept ${keep[*]:-none}, stripped ${strip[*]}"
  # rebuild caller's L: non-status labels + kept status labels
  local all=("${ns[@]}")
  for x in ${keep[@]+"${keep[@]}"}; do all+=("$x"); done
  L=$(IFS=,; echo "${all[*]}")
}
mkdir -p "$LOG_DIR"; exec 9>"$LOG_DIR/loop.lock"; flock -n 9 || { log "lock held — exit source=$SRC"; exit 0; }
[ -n "$TOKEN" ] || { log "ERROR: gh auth token empty"; exit 1; }
[ -n "$OLLAMA_CLOUD_API_KEY" ] || { log "ERROR: OLLAMA_CLOUD_API_KEY unset — spawn would fall through to kimi quota; refusing"; exit 1; }

ROUND_MARKER='<!-- bytescape-pipeline-round -->'
CRASH_MARKER='<!-- bytescape-pipeline-crash -->'
DISPATCH_MARKER='<!-- bytescape-pipeline-dispatch -->'
MAX_ROUNDS=3            # (a) 3 REAL owner denials, then park — I3
MAX_CRASH=2             # (b) crash re-dispatches per gate action — I1
SPAWN_TIMEOUT_S=2400    # claim window; older agent-working = dead dispatch

# I2/I5: verbatim owner-notes citation for THIS denial (±24h of newest
# fix-rejected label event); label-only denial gets the explicit none-found line.
notes_citation() {
  local n="$1" ts body
  ts=$(api "repos/$REPO/issues/$1/events" --paginate | jq -rs 'add |
       [.[] | select(.event=="labeled" and .label.name=="status/fix-rejected") | .created_at] | max // ""')
  [ -z "$ts" ] && { echo "Owner notes: none found (label-only denial)."; return; }
  body=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -rs --arg ts "$ts" '
    def machine: (contains("bytescape-pipeline")) or (startswith("dispatch started "))
      or (startswith("dispatch claimed")) or (startswith("dispatch done #"))
      or (test("^(\\*\\*Dispatch evidence|\\*\\*Fix report|Reconcile:|label (corrected|restored):)"));
    add | ($ts|fromdateiso8601) as $e | [.[] | select((.user.type//"")=="User"
      and (.author_association//"")=="OWNER" and (((.body//"")|machine)|not)
      and (((.created_at|fromdateiso8601) - $e)|fabs) <= 86400)]
    | last // null | if . == null then "" else
      "Owner notes: \(.user.login) (\(.author_association), \(.created_at), \(.html_url)):\n> " +
      ((.body // "") | gsub("\n"; "\n> ")) end')
  if [ -n "$body" ]; then echo "$body"; else echo "Owner notes: none found within ±24h of the denial."; fi
}

prompt_for() { # $1=n $2=title $3=body $4=reason -> agent prompt (claim guard + terminal evidence, I2-S2-S4)
  jq -rn --arg n "$1" --arg title "$2" --arg body "$3" --arg reason "$4" --arg m "$DISPATCH_MARKER" --arg g "$(notes_citation "$1")" '
"You are a dispatched fix agent for GitHub issue #" + $n + " (robbietherobot64/Bytescape) — unattended dispatch (reason: " + $reason + ").

Issue title: " + $title + "

Issue body (truncated): " + ($body[:3000]) + "

Notes context (verbatim, informational): " + $g + "

Follow AGENTS.md \"Issue-state truth (enforced)\" EXACTLY:
0. CLAIM GUARD: gh issue view '"'"'" + $n + "'"'"' --json comments — if a \"dispatch started\" comment is NEWER than the newest '"'"'" + $m + "'"'"' comment, another agent claimed: reply only \"dispatch claimed #" + $n + "\" and exit.
1. FIRST: post comment body EXACTLY: dispatch started <omp-session-id> <ISO-8601 now>. Setup: export GH_CONFIG_DIR=/home/korendian/snap/gh/640/.config/gh; token via `gh auth token` — NEVER echo it. Then gh issue edit '"'"'" + $n + "'"'"' --add-label status/agent-working.
2. DEDUP: if fix evidence already landed, annotate it — no rework.
3. WORK (only if a code fix is required): git -C /home/korendian/Bytescape worktree add $HOME/Bytescape-dispatch/wt/gh-" + $n + " main; branch fix/gh-" + $n + "-<slug>; fix; commit LOCALLY — NEVER push (owner-gated); remove the worktree, keep the branch.
4. END (REQUIRED): post an evidence comment (files, commands, commit hashes, capability IDs per docs/CAPABILITIES.md or \"undetermined\") or an explicit no-fix-found comment; then gh issue edit '"'"'" + $n + "'"'"' --add-label status/fix-proposed --remove-label status/agent-working. NEVER touch owner-only gate labels: status/approved, status/fixed, status/declined.
Constraints: no remote pushes; no raw rsync; prod DB SELECT-only; never print credentials. End with: dispatch done #" + $n + " <outcome>"'
}

spawn() { # $1=n $2=reason — marker first (claim guard anchor), then agent-working, then omp
  local n="$1" reason="$2" title body started prompt logf rc
  title=$(api "repos/$REPO/issues/$n" --jq '.title'); body=$(api "repos/$REPO/issues/$n" --jq '.body // ""')
  started=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -rs 'add | map(select(.body|contains("dispatch started"))) | map(.created_at) | max // ""')
  if [ -n "$started" ] && [ "$started" \> "$(date -u -d '-6 seconds' +%FT%TZ)" ]; then log "spawn skip #$n: dispatch started appeared ($started)"; return 0; fi
  prompt=$(prompt_for "$n" "$title" "$body" "$reason")
  if [ "$DRY" = 1 ]; then log "dry dispatch #$n: reason=$reason source=$SRC — no spawn"; return 0; fi
  api -X POST "repos/$REPO/issues/$n/comments" -f body="$DISPATCH_MARKER

Dispatch marker — reason: $reason (lean dispatch.sh)." --jq '.created_at' >/dev/null
  args=(); while IFS= read -r l; do [ -n "$l" ] && [ "$l" != "status/agent-working" ] && args+=(--remove-label "$l"); done \
    < <(api "repos/$REPO/issues/$n" --jq '[.labels[].name | select(startswith("status/"))] | .[]')
  gh issue edit "$n" --repo "$REPO" "${args[@]}" --add-label status/agent-working >/dev/null
  logf=/home/korendian/Bytescape-dispatch/logs/dispatch-$n.log
  # fd 9 (loop.lock) MUST NOT leak into the spawned agent — a held lock makes
  # every later cron tick exit "lock held" until the agent dies (proven blocker).
  ( exec 9>&-; exec omp -p "$prompt" --model=ollama-cloud/mimo-v2.6-flash ) >>"$logf" 2>&1 & rc=$!
  echo "$rc" > "/home/korendian/Bytescape-dispatch/logs/dispatch-$n.pid"   # spawn-pid record for the timeout check
  log "dispatch #$n: spawned (reason: $reason, pid $rc, source=$SRC) -> ${logf##*/}"
}

park() { # $1=n $2=truthful reason — I3/I1: triage + strip other status labels
  local n="$1" reason="$2" args=()
  while IFS= read -r l; do [ -n "$l" ] && [ "$l" != "status/triage" ] && args+=(--remove-label "$l"); done \
    < <(api "repos/$REPO/issues/$n" --jq '[.labels[].name | select(startswith("status/"))] | .[]')
  gh issue edit "$n" --repo "$REPO" "${args[@]}" --add-label status/triage >/dev/null
  log "parked: #$n — $reason source=$SRC"
}

mapfile -t ISSUES < <(api "repos/$REPO/issues?state=open&per_page=100" --paginate | jq -rs 'add |
  .[] | select(any(.labels[]?; (.name | startswith("status/")))) | "\(.number)\t\([.labels[].name]|join(","))"')
scanned=${#ISSUES[@]}; disp=0; deny=0; crash=0; parks=0; dep=0
for row in "${ISSUES[@]}"; do
  n=${row%%$'\t'*}; L=${row#*$'\t'}
  label_normalize "$n"   # collapse accumulated status/* labels before branch matching
  # status/deployed = terminal machine outcome (owner directive 2026-12-08):
  # highest-precedence status label; an OPEN issue carrying it is
  # non-dispatchable (prod deploy proof already on record) — skip like the
  # other terminal states: never dispatch, never re-add status/fixed.
  if [[ ",$L," == *,status/deployed,* ]]; then
    log "skip #$n: status/deployed present (open but prod-verified — terminal, non-dispatchable) source=$SRC"
    continue
  fi
  if [[ ",$L," == *,status/fixed,* || ",$L," == *,status/declined,* ]]; then   # terminal gate: comment + close (was fix-loop.yml terminal job)
    term=status/fixed; tmsg="**Ticket fixed — gate 2 passed.** Closing."
    if [[ ",$L," == *,status/declined,* ]]; then term=status/declined; tmsg="**Declined — gate 1 denied.** Owner notes are in the comment(s) above. Closing as won't-do."; fi
    if [[ ",$L," == *,status/fixed,* ]]; then
      # fixed = pushed to prod (owner directive 2026-12-07): deploy BEFORE close.
      # issue-deploy.sh contract: 0 = deployed/consumed/skipped/frozen -> close;
      # 1 = deploy failed -> leave open, next 2-min tick retries (||-guard keeps
      # set -euo pipefail from aborting the loop); 7 = nothing deployable -> park.
      deploy_rc=0
      if [ "$DRY" = 1 ]; then
        "$DEPLOY_SH" "$n" --dry-run >>"$LOG" 2>&1 || deploy_rc=$?
        log "dry deploy #$n: rc=$deploy_rc before terminal close source=$SRC"
      else
        "$DEPLOY_SH" "$n" >>"$LOG" 2>&1 || deploy_rc=$?
      fi
      if [ "$deploy_rc" -eq 7 ]; then
        if [ "$DRY" = 1 ]; then log "dry park #$n: fixed but nothing deployable — needs human source=$SRC"; else
          park "$n" "fixed but nothing deployable — needs human"
        fi
        continue
      elif [ "$deploy_rc" -ne 0 ]; then
        log "deploy pending #$n (rc=$deploy_rc) — left open, retry next tick source=$SRC"
        continue
      fi
      dep=$((dep+1))
      # Owner directive 2026-12-08: "fixed issues change to deployed once they
      # have been deployed" — flip AFTER issue-deploy.sh rc 0 (real prod deploy
      # proof) and BEFORE close; the one authorized pipeline-applied exception
      # to the never-touch owner gate labels. Idempotent: an already
      # status/deployed issue proceeds to close untouched. A label failure only
      # logs a receipt — the deploy proof comment
      # (<!-- bytescape-pipeline-deploy -->) stays authoritative and the close
      # still happens. DRY: log the flip, no mutation.
      if [ "$DRY" = 1 ]; then
        log "dry flip #$n: status/fixed -> status/deployed after successful prod deploy source=$SRC"
      elif gh issue edit "$n" --repo "$REPO" --remove-label status/fixed --add-label status/deployed >/dev/null 2>&1; then
        log "flip #$n: status/fixed -> status/deployed (prod deploy proof) source=$SRC"
      else
        fl_rc=$?
        log "flip receipt #$n: status/fixed -> status/deployed FAILED rc=$fl_rc — deploy proof comment authoritative; still closing source=$SRC"
      fi
      term=status/deployed   # close-prep below must PRESERVE the flip (never re-add status/fixed)
    fi   # status/declined closes immediately, no deploy
    if [ "$DRY" = 1 ]; then log "dry terminal #$n: $term -> closed source=$SRC"; continue; fi
    args=(); while IFS= read -r l; do [ -n "$l" ] && [ "$l" != "$term" ] && args+=(--remove-label "$l"); done \
      < <(api "repos/$REPO/issues/$n" --jq '[.labels[].name | select(startswith("status/"))] | .[]')
    if [ "$term" = status/deployed ]; then
      # deployed flip already attempted (guarded, receipt logged) above; this
      # close-prep completes it if that failed and must NEVER block the close —
      # the deploy proof comment (<!-- bytescape-pipeline-deploy -->) is
      # authoritative if this label command errors too.
      gh issue edit "$n" --repo "$REPO" "${args[@]}" --add-label "$term" >/dev/null \
        || log "label receipt #$n: $term set FAILED — deploy proof comment authoritative; still closing source=$SRC"
    else
      gh issue edit "$n" --repo "$REPO" "${args[@]}" --add-label "$term" >/dev/null
    fi
    gh issue close "$n" --repo "$REPO" --comment "$tmsg" >/dev/null
    log "terminal #$n: $term -> closed source=$SRC"
    continue
  fi
  if [[ ",$L," == *,status/fix-rejected,* ]]; then   # (c) REAL owner denial — BEFORE fix-proposed skip (owner left both labels on #13; skip swallowed the deny)
    canon=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -rs --arg R "$ROUND_MARKER" 'add |
      [.[] | select((.body | sub("^\\s+"; "")) | startswith($R))] | length')
    round=$((canon + 1))
    cite=$(notes_citation "$n")
    if [ "$DRY" = 1 ]; then log "dry denial #$n: would post round $round/$MAX_ROUNDS + $([ $round -ge $MAX_ROUNDS ] && echo park || echo re-dispatch) source=$SRC"; continue; fi
    api -X POST "repos/$REPO/issues/$n/comments" -f body="$ROUND_MARKER

**Fix rejected — round $round/$MAX_ROUNDS.** Owner gate-2 denial (\`status/fix-rejected\` label event).

$cite" --jq '.id' >/dev/null
    log "round #$n: denial $round/$MAX_ROUNDS source=$SRC"
    deny=$((deny+1))
    if [ "$round" -ge $MAX_ROUNDS ]; then
      park "$n" "three review rounds spent ($round/$MAX_ROUNDS real owner denials)"; parks=$((parks+1))
    else
      spawn "$n" "owner denied round $round/$MAX_ROUNDS — re-dispatch"; disp=$((disp+1))
    fi
    continue
  fi

  st=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -rs '
    add | map(select(.body|test("^(dispatch started|<!-- bytescape-pipeline-(dispatch|crash) -->)"))) |
    {started: (map(select(.body|startswith("dispatch started"))) | map(.created_at) | max // ""),
     mark:   (map(select(.body|startswith("<!-- bytescape-pipeline-dispatch"))) | map(.created_at) | max // "")}')
  started=$(jq -r .started <<<"$st"); mark=$(jq -r .mark <<<"$st")

  if [[ ",$L," == *,status/agent-working,* ]]; then   # (b) in-flight / crash
    if [ -z "$started" ]; then
      # Stale-label guard (Issue-state truth: an idle label must never
      # masquerade as active work): agent-working with NO `dispatch started`
      # claim comment was stamped by something other than a spawned agent
      # (the deleted GHA workflows did exactly this). Normalize back to the
      # highest-precedence present status/* below agent-working (in practice
      # status/approved if present, else status/triage); the NEXT cycle
      # dispatches normally. A real claim comment keeps the normal skip.
      target=""
      for x in status/fix-proposed status/approved status/needs-fix status/triage; do
        [[ ",$L," == *",$x,"* ]] && { target=$x; break; }
      done
      [ -n "$target" ] || target=status/triage
      if [ "$DRY" = 1 ]; then
        log "dry stale #$n: agent-working with no claim — would normalize -> $target source=$SRC"
      else
        gh issue edit "$n" --repo "$REPO" --remove-label status/agent-working --add-label "$target" >/dev/null
        log "stale #$n: agent-working with no claim — normalizing -> $target source=$SRC"
      fi
      continue
    fi
    if [ -n "$started" ] && [ $(( $(date -u +%s) - $(date -u -d "$started" +%s) )) -gt $SPAWN_TIMEOUT_S ]; then
      # pid-alive guard: only crash/reconcile when the spawn's process is GONE —
      # a live agent that is merely slow must not get a second agent on the same
      # issue (spawn-pid record written by spawn(); reaped pid == dead).
      spid=$(cat "/home/korendian/Bytescape-dispatch/logs/dispatch-$n.pid" 2>/dev/null || true)
      if [ -n "$spid" ] && kill -0 "$spid" 2>/dev/null; then
        log "skip #$n: timeout but spawn pid $spid still alive — no crash reconcile source=$SRC"
        continue
      fi
      # Terminal-evidence check BEFORE claiming "died without evidence" (I5):
      # if the agent posted its evidence/no-fix comment AFTER dispatch started
      # but died before the fix-proposed label flip, finish the flip instead of
      # posting an untruthful crash comment.
      ev=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -rs --arg s "$started" 'add |
        [.[] | select(.created_at > $s) |
         select(.body | test("(?i)dispatch done #|\\*\\*(dispatch evidence|dispatch end|no-fix|fix report)|#+ (fix evidence|dispatch evidence)"))] | length')
      if [ "$ev" -gt 0 ]; then
        if [ "$DRY" = 1 ]; then log "dry reconcile #$n: terminal evidence after $started -> status/fix-proposed source=$SRC"; else
          api -X POST "repos/$REPO/issues/$n/comments" -f body="Reconcile: terminal evidence landed after \`$started\` but the \`status/fix-proposed\` flip did not complete; restoring \`status/fix-proposed\` (no crash, no review round burned)." --jq '.id' >/dev/null
          gh issue edit "$n" --repo "$REPO" --remove-label status/agent-working --add-label status/fix-proposed >/dev/null
          log "reconcile #$n: terminal evidence after $started -> status/fix-proposed source=$SRC"
        fi
        continue
      fi
      crash_n=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -rs --arg R "$CRASH_MARKER" 'add |
        [.[] | select((.body | sub("^\\s+"; "")) | startswith($R))] | length')
      if [ "$crash_n" -ge $MAX_CRASH ]; then
        if [ "$DRY" = 1 ]; then log "dry crash-park #$n: crashed $((crash_n))x without terminal evidence source=$SRC"; else
          api -X POST "repos/$REPO/issues/$n/comments" -f body="$CRASH_MARKER

**Dispatch crashed — parked, needs human.** The dispatch starting at \`$started\` died without a terminal evidence/no-fix comment; $((crash_n)) crash re-dispatches were spent (bound $MAX_CRASH). No review round was burned." --jq '.id' >/dev/null
          park "$n" "dispatch crashed $((crash_n))x without terminal evidence — needs human"
        fi; crash=$((crash+1)); parks=$((parks+1))
      else
        if [ "$DRY" = 1 ]; then log "dry crash-retry #$n: clearing stale agent-working ($started) source=$SRC"; else
          # Re-entry fix: after clearing status/agent-working the issue would
          # carry NO status/* label and the scan would drop it forever (dead
          # crash path). status/needs-fix keeps it visible; branch (a) picks it
          # up next cycle. Workflow-inert: no workflow triggers on this label.
          api -X POST "repos/$REPO/labels" -f name="status/needs-fix" -f color="D93F0B" \
            -f description="Dispatch died before terminal evidence; loop owes a crash re-dispatch (non-gate status)." >/dev/null 2>&1 || true
          api -X POST "repos/$REPO/issues/$n/comments" -f body="$CRASH_MARKER

**Dispatch crashed — crash re-dispatch $((crash_n+1))/$MAX_CRASH.** The claim starting at \`$started\` died without a terminal evidence/no-fix comment (no round burned, I1). Clearing \`status/agent-working\`, adding \`status/needs-fix\`; the next cycle re-dispatches." --jq '.id' >/dev/null
          gh issue edit "$n" --repo "$REPO" --remove-label status/agent-working --add-label status/needs-fix >/dev/null
        fi; crash=$((crash+1))
      fi
    else log "skip #$n: in flight (agent-working)"; fi
    continue
  fi

  case ",$L," in
    *,status/fix-proposed,*)
      # Gate-2 pre-deploy (owner 2026-12-07): a status/fix-proposed issue must
      # reach the TEST lane with a test-proof comment + test-ledger line before
      # gate 2; prod stays frozen-gated. Test-mode rc contract mirrors prod
      # (0 consumed/deployed, 1 retry next tick, 7 park).
      if [ "$DRY" = 1 ]; then
        log "dry test-deploy #$n: would run issue-deploy.sh $n test (unless fix commit already test-deployed)"
        continue
      fi
      # Owner 2026-12-09: "IN ORDER TO TEST A FIXED ISSUE IT NEEDS TO BE
      # PUSHED TO TEST. WHEN AN ISSUE IS MARKED 'FIX-PROPOSED' PUSH IT TO
      # TEST." Proof is FIX-COMMIT-scoped, not issue-number-scoped: an issue
      # number in the ledger/proofs covers only the fix sha ledgered with it,
      # so a NEW fix commit after a prior deploy must still reach the test
      # lane. issue-deploy.sh is idempotent + EXACTLY-ONE (ledger/proof sha
      # checks), so an already-consumed sha is a side-effect-free skip (rc 0).
      REPO_DIR="$(cd "$(dirname "$DEPLOY_SH")/.." && pwd)"
      fix_head="$(git -C "$REPO_DIR" for-each-ref --sort=-committerdate \
        --format='%(objectname)' "refs/heads/fix/gh-$n-*" 2>/dev/null | head -n1 || true)"
      test_done=0
      if [ -n "$fix_head" ]; then
        # Fix branch exists: a test-ledger line for THIS head sha (any issue —
        # a same-sha deploy already covers the content) = fix commit deployed.
        if grep -q "^$fix_head " "$TEST_LEDGER" 2>/dev/null; then
          test_done=1
        fi
      elif api "repos/$REPO/issues/$n/comments?per_page=100" --paginate \
        | jq -rs --arg M "$TEST_MARKER" \
          'add | [.[] | select(((.body // "") | sub("^\\s+"; "")) | startswith($M))] | length' \
          | grep -q '^[1-9]'; then
        # No fix branch (merge-on-done resolution): the proof comment is the
        # historical evidence; issue-deploy.sh re-resolves the sha below and
        # its own ledger/proof sha checks decide consumption authoritatively.
        # Header-form only (body begins with the marker): prose quoting the
        # marker never counts as proof. No issue-number-scoped ledger
        # fallback: proof is fix-commit-scoped — an issue-scoped line would
        # skip EVERY future fix head of this issue (follow-up, issue #93).
        test_done=1
      fi
      if [ "$test_done" = 1 ]; then
        log "skip #$n: test proof present (awaiting gate 2)"
        continue
      fi
      td_rc=0
      "$DEPLOY_SH" "$n" test || td_rc=$?
      case "$td_rc" in
        0) log "test deployed #$n" ;;
        7) park "$n" "fix-proposed but nothing deployable"; parks=$((parks+1)) ;;
        1) log "test deploy pending #$n" ;;
        *) log "test deploy pending #$n (rc=$td_rc)" ;;
      esac
      continue
      ;;
  esac

  # (a) dispatch: gate-1 approved, status/needs-fix (crash retry — re-added by
  # the branch-(b) crash cycle so the scan still sees the issue), or an
  # unconsumed dispatch marker (crash/sweep retry anchor)
  if [[ ",$L," == *,status/approved,* || ",$L," == *,status/needs-fix,* ]] || { [ -n "$mark" ] && { [ -z "$started" ] || [ "$mark" \> "$started" ]; }; }; then
    canon=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -rs --arg R "$ROUND_MARKER" 'add |
      [.[] | select((.body | sub("^\\s+"; "")) | startswith($R))] | length')
    # I3 cap parks ONLY without a current owner gate-1 approval: a fresh
    # status/approved on a round-spent issue is the owner explicitly ordering
    # another dispatch (they re-approved after the cap parked the issue —
    # #101: park() stripped that approval on the same tick, flip-flopping the
    # issue to status/triage so no branch ever dispatched it again).
    if [ "$canon" -ge $MAX_ROUNDS ] && [[ ",$L," != *,status/approved,* ]]; then park "$n" "three review rounds spent ($canon/$MAX_ROUNDS real owner denials)"; parks=$((parks+1)); continue; fi
    if [[ ",$L," == *,status/needs-fix,* ]]; then reason="crash retry (status/needs-fix)"; else reason="gate-1 approved pickup"; fi
    spawn "$n" "$reason"; disp=$((disp+1))
  else log "skip #$n: no dispatchable state ($L)"; fi
done
log "loop: $scanned scanned, deny=$deny crash=$crash dispatch=$disp deploy=$dep park=$parks"
