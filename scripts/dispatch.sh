#!/usr/bin/env bash
# dispatch.sh — lean label-state issue dispatcher (replaces issue-dispatch-loop.sh).
# State lives ONLY in GitHub labels; evidence in comments; log = append-only.
# Policy ifs, in order: (a) round cap, (b) agent-working skip/crash,
# (c) dispatch (deny-re-dispatch posts the verbatim owner-notes citation).
set -euo pipefail
DRY=0; for a in "$@"; do case "$a" in --dry-run) DRY=1 ;; esac; done
REPO="robbietherobot64/Bytescape"
LOG_DIR=/home/korendian/Bytescape-dispatch/logs; LOG="$LOG_DIR/loop.log"
export GH_CONFIG_DIR="${GH_CONFIG_DIR:-$HOME/snap/gh/640/.config/gh}"
export PATH="$HOME/.local/bin:$PATH"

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
mkdir -p "$LOG_DIR"; exec 9>"$LOG_DIR/loop.lock"; flock -n 9 || { log "lock held — exit"; exit 0; }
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
3. WORK (only if a code fix is required): git -C /home/korendian/Bytescape worktree add $HOME/Bytescape-dispatch/wt/gh-" + $n + " rewrite/v2; branch fix/gh-" + $n + "-<slug>; fix; commit LOCALLY — NEVER push (owner-gated); remove the worktree, keep the branch.
4. END (REQUIRED): post an evidence comment (files, commands, commit hashes, capability IDs per docs/CAPABILITIES.md or \"undetermined\") or an explicit no-fix-found comment; then gh issue edit '"'"'" + $n + "'"'"' --add-label status/fix-proposed --remove-label status/agent-working. NEVER touch owner-only gate labels: status/approved, status/fixed, status/declined.
Constraints: no remote pushes; no raw rsync; prod DB SELECT-only; never print credentials. End with: dispatch done #" + $n + " <outcome>"'
}

spawn() { # $1=n $2=reason — marker first (claim guard anchor), then agent-working, then omp
  local n="$1" reason="$2" title body started prompt logf rc
  title=$(api "repos/$REPO/issues/$n" --jq '.title'); body=$(api "repos/$REPO/issues/$n" --jq '.body // ""')
  started=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -rs 'add | map(select(.body|contains("dispatch started"))) | map(.created_at) | max // ""')
  if [ -n "$started" ] && [ "$started" \> "$(date -u -d '-6 seconds' +%FT%TZ)" ]; then log "spawn skip #$n: dispatch started appeared ($started)"; return 0; fi
  prompt=$(prompt_for "$n" "$title" "$body" "$reason")
  if [ "$DRY" = 1 ]; then log "dry dispatch #$n: reason=$reason — no spawn"; return 0; fi
  api -X POST "repos/$REPO/issues/$n/comments" -f body="$DISPATCH_MARKER

Dispatch marker — reason: $reason (lean dispatch.sh)." --jq '.created_at' >/dev/null
  args=(); while IFS= read -r l; do [ -n "$l" ] && [ "$l" != "status/agent-working" ] && args+=(--remove-label "$l"); done \
    < <(api "repos/$REPO/issues/$n" --jq '[.labels[].name | select(startswith("status/"))] | .[]')
  gh issue edit "$n" --repo "$REPO" "${args[@]}" --add-label status/agent-working >/dev/null
  logf=/home/korendian/Bytescape-dispatch/logs/dispatch-$n.log
  ( exec omp -p "$prompt" --model=ollama-cloud/mimo-v2.6-flash ) >>"$logf" 2>&1 & rc=$!
  log "dispatch #$n: spawned (reason: $reason, pid $rc) -> ${logf##*/}"
}

park() { # $1=n $2=truthful reason — I3/I1: triage + strip other status labels
  local n="$1" reason="$2" args=()
  while IFS= read -r l; do [ -n "$l" ] && [ "$l" != "status/triage" ] && args+=(--remove-label "$l"); done \
    < <(api "repos/$REPO/issues/$n" --jq '[.labels[].name | select(startswith("status/"))] | .[]')
  gh issue edit "$n" --repo "$REPO" "${args[@]}" --add-label status/triage >/dev/null
  log "parked: #$n — $reason"
}

mapfile -t ISSUES < <(api "repos/$REPO/issues?state=open&per_page=100" --paginate | jq -rs 'add |
  .[] | select(any(.labels[]?; (.name | startswith("status/")))) | "\(.number)\t\([.labels[].name]|join(","))"')
scanned=${#ISSUES[@]}; disp=0; deny=0; crash=0; parks=0
for row in "${ISSUES[@]}"; do
  n=${row%%$'\t'*}; L=${row#*$'\t'}
  if [[ ",$L," == *,status/fixed,* || ",$L," == *,status/declined,* ]]; then   # terminal gate: comment + close (was fix-loop.yml terminal job)
    term=status/fixed; tmsg="**Ticket fixed — gate 2 passed.** Closing."
    if [[ ",$L," == *,status/declined,* ]]; then term=status/declined; tmsg="**Declined — gate 1 denied.** Owner notes are in the comment(s) above. Closing as won't-do."; fi
    if [ "$DRY" = 1 ]; then log "dry terminal #$n: $term -> closed"; continue; fi
    args=(); while IFS= read -r l; do [ -n "$l" ] && [ "$l" != "$term" ] && args+=(--remove-label "$l"); done \
      < <(api "repos/$REPO/issues/$n" --jq '[.labels[].name | select(startswith("status/"))] | .[]')
    gh issue edit "$n" --repo "$REPO" "${args[@]}" --add-label "$term" >/dev/null
    gh issue close "$n" --repo "$REPO" --comment "$tmsg" >/dev/null
    log "terminal #$n: $term -> closed"
    continue
  fi
  if [[ ",$L," == *,status/fix-rejected,* ]]; then   # (c) REAL owner denial — BEFORE fix-proposed skip (owner left both labels on #13; skip swallowed the deny)
    canon=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -rs --arg R "$ROUND_MARKER" 'add |
      [.[] | select((.body | sub("^\\s+"; "")) | startswith($R))] | length')
    round=$((canon + 1))
    cite=$(notes_citation "$n")
    if [ "$DRY" = 1 ]; then log "dry denial #$n: would post round $round/$MAX_ROUNDS + $([ $round -ge $MAX_ROUNDS ] && echo park || echo re-dispatch)"; continue; fi
    api -X POST "repos/$REPO/issues/$n/comments" -f body="$ROUND_MARKER

**Fix rejected — round $round/$MAX_ROUNDS.** Owner gate-2 denial (\`status/fix-rejected\` label event).

$cite" --jq '.id' >/dev/null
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
    if [ -n "$started" ] && [ $(( $(date -u +%s) - $(date -u -d "$started" +%s) )) -gt $SPAWN_TIMEOUT_S ]; then
      # Terminal-evidence check BEFORE claiming "died without evidence" (I5):
      # if the agent posted its evidence/no-fix comment AFTER dispatch started
      # but died before the fix-proposed label flip, finish the flip instead of
      # posting an untruthful crash comment.
      ev=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -rs --arg s "$started" 'add |
        [.[] | select(.created_at > $s) |
         select(.body | test("(?i)dispatch done #|\\*\\*(dispatch evidence|dispatch end|no-fix|fix report)|#+ (fix evidence|dispatch evidence)"))] | length')
      if [ "$ev" -gt 0 ]; then
        if [ "$DRY" = 1 ]; then log "dry reconcile #$n: terminal evidence after $started -> status/fix-proposed"; else
          api -X POST "repos/$REPO/issues/$n/comments" -f body="Reconcile: terminal evidence landed after \`$started\` but the \`status/fix-proposed\` flip did not complete; restoring \`status/fix-proposed\` (no crash, no review round burned)." --jq '.id' >/dev/null
          gh issue edit "$n" --repo "$REPO" --remove-label status/agent-working --add-label status/fix-proposed >/dev/null
          log "reconcile #$n: terminal evidence after $started -> status/fix-proposed"
        fi
        continue
      fi
      crash_n=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -rs --arg R "$CRASH_MARKER" 'add |
        [.[] | select((.body | sub("^\\s+"; "")) | startswith($R))] | length')
      if [ "$crash_n" -ge $MAX_CRASH ]; then
        if [ "$DRY" = 1 ]; then log "dry crash-park #$n: crashed $((crash_n))x without terminal evidence"; else
          api -X POST "repos/$REPO/issues/$n/comments" -f body="$CRASH_MARKER

**Dispatch crashed — parked, needs human.** The dispatch starting at \`$started\` died without a terminal evidence/no-fix comment; $((crash_n)) crash re-dispatches were spent (bound $MAX_CRASH). No review round was burned." --jq '.id' >/dev/null
          park "$n" "dispatch crashed $((crash_n))x without terminal evidence — needs human"
        fi; crash=$((crash+1)); parks=$((parks+1))
      else
        if [ "$DRY" = 1 ]; then log "dry crash-retry #$n: clearing stale agent-working ($started)"; else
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
    *,status/fix-proposed,*) log "skip #$n: awaiting gate 2 (fix-proposed)"; continue ;;  # awaiting gate 2
  esac

  # (a) dispatch: gate-1 approved, status/needs-fix (crash retry — re-added by
  # the branch-(b) crash cycle so the scan still sees the issue), or an
  # unconsumed dispatch marker (crash/sweep retry anchor)
  if [[ ",$L," == *,status/approved,* || ",$L," == *,status/needs-fix,* ]] || { [ -n "$mark" ] && { [ -z "$started" ] || [ "$mark" \> "$started" ]; }; }; then
    canon=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -rs --arg R "$ROUND_MARKER" 'add |
      [.[] | select((.body | sub("^\\s+"; "")) | startswith($R))] | length')
    if [ "$canon" -ge $MAX_ROUNDS ]; then park "$n" "three review rounds spent ($canon/$MAX_ROUNDS real owner denials)"; parks=$((parks+1)); continue; fi
    if [[ ",$L," == *,status/needs-fix,* ]]; then reason="crash retry (status/needs-fix)"; else reason="gate-1 approved pickup"; fi
    spawn "$n" "$reason"; disp=$((disp+1))
  else log "skip #$n: no dispatchable state ($L)"; fi
done
log "loop: $scanned scanned, deny=$deny crash=$crash dispatch=$disp park=$parks"
