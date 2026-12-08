#!/usr/bin/env bash
# issue-dispatch-loop.sh — unattended GitHub issue -> omp agent dispatch chain.
#
# Runs from cron every 2 minutes; flock prevents overlap. Evaluates open
# issues plus recently-closed status/fixed ones (class D only) and takes AT
# MOST ONE action per issue per cycle (priority D > A > B > C):
#
#   D: status/fixed present -> gate-2-passed: invoke scripts/issue-deploy.sh
#      for EXACTLY ONE prod deploy per fix commit. All skip gates (frozen
#      file, no fix branch, sha already consumed in ledger or on-issue proof
#      comment) live in the helper; --dry-run passes through. Closed-but-
#      status/fixed issues are scanned (newest 30) because gate 2 closes the
#      issue seconds after labeling — an open-only scan would never see it.
#
#   A: status/approved present -> owner intent: normalize labels to
#      status/agent-working (fires agent-dispatch.yml, which posts the dispatch
#      marker), then spawn. Cap does NOT gate class A.
#   B: dispatch marker newer than the newest "dispatch started" comment +
#      marker age >= PICKUP_DELAY_S -> spawn (marker = pending dispatch
#      instruction; covers GHA-posted markers on approved/fix-rejected, our
#      class-C markers, and cases where the sweep cleared status/agent-working).
#      markers_newer_than_started >= MAX_ATTEMPTS -> log "parked".
#   C: no status/* labels + newest comment is a truth-sweep comment aged
#      >= SWEEP_BACKOFF_S + markers_newer_than_started < MAX_ATTEMPTS
#      -> post a fresh dispatch marker, then spawn (backlog re-dispatch).
#
# Spawn = blocking `timeout 2400 omp -p <prompt>`; the agent posts the
# "dispatch started" marker comment first, runs the dedup gate, works locally
# (NEVER pushes), and ends with an evidence/no-fix comment + status/fix-proposed.
# Claims file per issue prevents double-spawn while an attempt is in flight.
#
# Auth: GH_CONFIG_DIR snap path + `gh auth token` captured into a variable —
# the token is NEVER echoed. --dry-run evaluates and logs only.
set -euo pipefail

REPO="robbietherobot64/Bytescape"
DISPATCH_MARKER='<!-- bytescape-pipeline-dispatch -->'
SWEEP_MARKER='<!-- bytescape-pipeline-truth-sweep -->'
export GH_CONFIG_DIR="${GH_CONFIG_DIR:-$HOME/snap/gh/640/.config/gh}"
export PATH="$HOME/.local/bin:$PATH"

# Model auth (owner 2026-12-05): spawns run ollama-cloud/mimo-v2.6-flash and
# MUST NOT fall through to kimi's stored OAuth (its 5-hour quota 429'd #12
# three times). ~/.bashrc's non-interactive guard (line 6) sits above the
# export (line 149), so cron never inherits the key — extract it from there.
# Value is NEVER echoed. Guard (fail-closed) after log() is defined below.
[ -n "${OLLAMA_CLOUD_API_KEY:-}" ] || OLLAMA_CLOUD_API_KEY="$(
  sed -n 's/^export OLLAMA_CLOUD_API_KEY=//p' "$HOME/.bashrc" | tail -1 |
    sed -e "s/^['\"]//" -e "s/['\"]\$//")"
export OLLAMA_CLOUD_API_KEY

HOME_DIR="$HOME/Bytescape-dispatch"
LOG_DIR="$HOME_DIR/logs"
CLAIMS="$HOME_DIR/claims"
LOCK="$HOME_DIR/loop.lock"
LOOP_SCRIPT="$(readlink -f "$0")"
DEPLOY_HELPER="$(dirname "$LOOP_SCRIPT")/issue-deploy.sh" # class D prod deploy
mkdir -p "$LOG_DIR" "$CLAIMS"

PICKUP_DELAY_S=60        # class B: min marker age before spawn (let interactive claim first;
                         # GHA posts the marker ~9s after the label event)
SWEEP_BACKOFF_S=1800     # class C: min age of newest sweep comment before re-dispatch
MAX_ATTEMPTS=3           # markers newer than newest started >= this -> park
SPAWN_TIMEOUT_S=2400     # 40min cap per spawned agent

DRY=0
for a in "$@"; do case "$a" in --dry-run) DRY=1 ;; esac; done

log() { printf '%s %s\n' "$(date -u +%FT%TZ)" "$*"; }

# One overlapping cycle -> exit quietly (cron will retry next tick).
exec 9>"$LOCK"
flock -n 9 || { log "lock held: another cycle running"; exit 0; }

TOKEN="$(gh auth token)"
[ -n "$TOKEN" ] || { log "ERROR: gh auth token empty"; exit 1; }

[ -n "$OLLAMA_CLOUD_API_KEY" ] || { log "ERROR: OLLAMA_CLOUD_API_KEY unset — spawn would fall through to kimi quota; refusing"; exit 1; }
export GH_TOKEN="$TOKEN"
api() { gh api "$@"; }

age_s() { echo $(( $(date +%s) - $(date -d "$1" +%s) )); }

# ---------------------------------------------------------------------------
# Per-issue state via jq: sets approved, working, statuscount, started_ts,
# markers_newer, newest_marker_ts, sweep_ts ("" when newest != sweep).
read_state() { # $1 = {labels,comments,events} JSON
  eval "$(jq -r --arg M "$DISPATCH_MARKER" --arg S "$SWEEP_MARKER" '
    (.labels | map(.name)) as $L
    | (.comments | sort_by(.created_at)) as $C
    | ([$C[] | select(.body | contains("dispatch started")) | .created_at] | max // "") as $st
    # Echo-marker guard (re-entrancy, 2026-12-05 #12): the spawned agent sets
    # status/agent-working per contract step 1 -> that label event fires
    # agent-dispatch.yml -> GHA posts a FRESH dispatch marker ~9s after
    # "dispatch started". Counting it made markers_newer>=1 every round ->
    # infinite re-dispatch at every claim expiry. An agent-working marker
    # posted within 300s AFTER the newest dispatch started is the echo of that
    # round, not a dispatch request. Manual path (c) (owner flips
    # agent-working long after any dispatch start) posts far outside the
    # window and stays counted; 300s tolerates GHA queue latency spikes.
    | ([$C[] | select((.body | contains($M))
        and (((.body | contains("reason: status/agent-working"))
              and ($st != "")
              and (((.created_at | fromdate) - ($st | fromdate)) < 300)) | not))
      | .created_at]) as $mk
    | ([.events[] | select(.event == "labeled"
        and (.label.name == "status/approved" or .label.name == "status/fix-rejected"))
        | .created_at] | max // "") as $ot
    # Cap baseline = max(newest started, newest owner gate action): every owner
    # approved / fix-rejected action re-arms MAX_ATTEMPTS fresh — the round cap
    # must never trap an issue the owner has acted on again (owner intent
    # overrides the cap; GHA consumes the gate label within ~9s, so the action
    # is tracked from the event, not the label).
    | ([$st, $ot] | map(select(. != "")) | max // "") as $base
    | ([$mk[] | select($base == "" or . > $base)] | length) as $mkn
    | ($mk | max // "") as $nmk
    | ($C | last // {}) as $nw
    | (if (($nw.body // "") | contains($S)) then ($nw.created_at // "") else "" end) as $sw
    | "approved=\($L | index("status/approved") != null)"
    + "\nworking=\($L | index("status/agent-working") != null)"
    + "\nstatuscount=\([$L[] | select(startswith("status/"))] | length)"
    + "\nstarted_ts=\($st)"
    + "\nowner_ts=\($ot)"
    + "\nmarkers_newer=\($mkn)"
    + "\nnewest_marker_ts=\($nmk)"
    + "\nsweep_ts=\($sw)"
  ' <<<"$1")"
}

claim_fresh() { # $1=issue n -> 0 while a previous spawn of this issue may still be running
  local f="$CLAIMS/$1" m sp age
  [ -f "$f" ] || return 1
  read -r m sp <"$f" || return 1
  age=$(( $(date +%s) - sp ))
  [ "$age" -lt $((SPAWN_TIMEOUT_S + 60)) ] || return 1
  log "claim-fresh #$1 spawn_age_s=$age marker_ts=$m (spawn may still be in flight)"
  return 0
}

reconcile_issue() { # $1=issue n  $2=state JSON -> 0 = label cleared + comment posted.
  # Label-truth reconciliation: working label on, claim stale (spawn window
  # over), NO live process AND no pending dispatch marker -> the dispatch died
  # without its terminal evidence/no-fix comment. Clear status/agent-working,
  # restore the lifecycle label (fix-proposed on post-start gate evidence,
  # else fix-rejected), + comment — mirroring the truth-sweeper's rule 1 but
  # at spawn-window granularity instead of 2h.
  local n="$1" st="$2"
  # Live-dispatch guard: spawn argv carries "issue #<n> " (prompt text);
  # daemons/interactive sessions never do. Catches manual dispatches too.
  if pgrep -f "issue #$n " >/dev/null 2>&1; then
    log "reconcile defer #$n: live process matches 'issue #$n ' — dispatch still running"
    return 1
  fi
  # Pending-dispatch defer: a dispatch marker NEWER than the newest
  # "dispatch started" comment, inside the spawn window, means the round was
  # just re-armed (owner gate -> fix-loop/GHA marker -> imminent spawn), NOT
  # dead. Without this guard the 2026-12-05 13:40Z regression recurs: #12's
  # status/agent-working was stripped 3 minutes after the owner's
  # fix-rejected round re-armed it (marker 13:37:12Z), dropping the issue to
  # a bare "bug" label while its dispatch was pending.
  if [ -n "$newest_marker_ts" ] && [ "$newest_marker_ts" \> "$started_ts" ] \
     && [ "$(age_s "$newest_marker_ts")" -lt $((SPAWN_TIMEOUT_S + 60)) ]; then
    log "reconcile defer #$n: pending dispatch marker $newest_marker_ts newer than started (${started_ts:-none}) — round in flight, not dead"
    return 1
  fi
  # Post the explanation FIRST and require success. api() is gh api, which
  # takes -f/--input for bodies — curl's -d is rejected outright. On failure
  # nothing has flipped, so the next cycle retries the whole reconcile.
  # Lifecycle restoration (owner 2026-12-05): clearing the working label must
  # NEVER drop the issue to a bare type label. Data-driven pick:
  #   - a status/fix-proposed gate event newer than the last dispatch start =
  #     the dispatch actually finished and its terminal flip partially failed
  #     -> restore status/fix-proposed (truthful; awaits owner gate 2).
  #   - otherwise the contract defines no post-reconcile state for a died
  #     dispatch (OWNER-REVIEWABLE: pre-authorized default) ->
  #     status/fix-rejected, which re-enters the fix-loop re-dispatch path
  #     instead of leaving the issue bare.
  local fp_ts="" restore
  fp_ts=$(jq -r '([.events[] | select(.event == "labeled"
            and .label.name == "status/fix-proposed") | .created_at] | max // "")' <<<"$st")
  if [ -n "$fp_ts" ] && { [ -z "$started_ts" ] || [ "$fp_ts" \> "$started_ts" ]; }; then
    restore="status/fix-proposed"
  else
    restore="status/fix-rejected"
  fi
  # Post the explanation FIRST and require success. api() is gh api, which
  # takes -f/--input for bodies — curl's -d is rejected outright. On failure
  # nothing has flipped, so the next cycle retries the whole reconcile.
  if ! api -X POST "repos/$REPO/issues/$n/comments" \
      -f body="${SWEEP_MARKER}"$'\n'"Reconcile: clearing \`status/agent-working\` — claim stale beyond the ${SPAWN_TIMEOUT_S}s spawn window, no matching process, and no pending dispatch marker; the dispatch died without a terminal evidence/no-fix comment. Lifecycle restored to \`$restore\` so the issue is never left on a bare type label." >/dev/null; then
    log "reconcile defer #$n: comment POST failed — nothing changed, retry next cycle"
    return 1
  fi
  # Single PATCH swaps working -> $restore: no bare-label window ever exists.
  local labels args=()
  labels=$(api "repos/$REPO/issues/$n" \
    --jq '(.labels | map(.name | select(startswith("status/") | not)) + ["'"$restore"'"]) | .[]')
  while IFS= read -r l; do [ -n "$l" ] && args+=(-f "labels[]=$l"); done <<<"$labels"
  if ! api -X PATCH "repos/$REPO/issues/$n" "${args[@]}" >/dev/null; then
    log "reconcile defer #$n: comment posted but label update failed — retry next cycle"
    return 1
  fi
  log "reconcile: #$n status/agent-working cleared -> $restore (dead dispatch, no terminal comment)"
  return 0
}

normalize_labels() { # $1=n -> strip every status/* label, set exactly status/agent-working (fires GHA marker)
  local n="$1" l args=()
  while IFS= read -r l; do
    [ -n "$l" ] && [ "$l" != "status/agent-working" ] && args+=(--remove-label "$l")
  done < <(api "repos/$REPO/issues/$n" --jq '[.labels[].name | select(startswith("status/"))] | .[]')
  args+=(--add-label "status/agent-working")
  gh issue edit "$n" --repo "$REPO" "${args[@]}" >/dev/null
}

post_marker() { # $1=n  $2=reason -> prints the marker comment created_at
  api -X POST "repos/$REPO/issues/$1/comments" -f body="$(printf '%s\n\nDispatch marker — reason: %s (issue-dispatch loop re-dispatch).\n' "$DISPATCH_MARKER" "$2")" --jq '.created_at'
}

build_prompt() { # $1=n  $2=title  $3=body  $4=reason  $5=owner_guidance (verbatim, may be empty)
  jq -rn --arg n "$1" --arg title "$2" --arg body "$3" --arg reason "$4" --arg g "$5" '
"You are a dispatched fix agent for GitHub issue #" + $n + " (repo robbietherobot64/Bytescape) — unattended dispatch from the Bytescape issue-dispatch loop (reason: " + $reason + ").

Issue title: " + $title + "

Issue body (truncated):
" + ($body[:4000]) + "
" + (if $g != "" then "
Owner guidance (verbatim from the issue owner\u2019s latest comment on this issue — a re-dispatch MUST follow it):
" + $g + "
" else "" end) + "
Follow AGENTS.md \"Issue-state truth (enforced)\" EXACTLY:

0. CLAIM GUARD: first re-fetch the issue comments (gh issue view '"'"'" + $n + "'"'"' --json comments). If a \"dispatch started\" comment exists that is NEWER than the newest <!-- bytescape-pipeline-dispatch --> marker, another agent already claimed this dispatch — reply with only the final line \"dispatch claimed #" + $n + "\" and exit immediately without any issue work.

1. FIRST: post a comment with body EXACTLY of the form: dispatch started <your-omp-session-id> <ISO-8601 timestamp>. Do this before any other issue work. gh CLI setup: export GH_CONFIG_DIR=/home/korendian/snap/gh/640/.config/gh; get the token via `gh auth token` — NEVER echo or print the token. Then ensure the issue carries status/agent-working: gh issue edit '"'"'" + $n + "'"'"' --add-label status/agent-working (idempotent).

2. DEDUP GATE: before any fix work, check for existing fix evidence (commits on rewrite/v2 fixing this issue + test-deploy proof). If evidence exists: post a comment annotating the existing fix instead of redoing it, then go to step 4.

3. WORK: only if a code fix is required: git -C /home/korendian/Bytescape worktree add $HOME/Bytescape-dispatch/wt/gh-" + $n + " rewrite/v2, branch fix/gh-" + $n + "-<slug> there, fix, commit LOCALLY. NEVER push to any remote — pushing/MR creation is owner-gated. Afterwards git worktree remove that path (keep the branch). Test issues with no code change: no worktree.

4. DISPATCH END (REQUIRED): post an evidence comment — files changed, commands exercised, commit hashes, capability IDs + identity contexts per docs/CAPABILITIES.md (or \"undetermined\" if none apply) — OR an explicit no-fix-found comment with reasoning. Then: gh issue edit '"'"'" + $n + "'"'"' --add-label status/fix-proposed --remove-label status/agent-working. Never touch owner-only gate labels: status/approved, status/fixed, status/declined.

Constraints: no remote pushes; no raw rsync; prod DB SELECT-only; never print credentials. If this issue is an e2e test of the dispatch chain itself, say so plainly.

End your reply with a final line: dispatch done #" + $n + " <outcome>"
  '
}

spawn() { # $1=n  $2=reason  $3=captured_started_ts
  local n="$1" reason="$2" started_captured="$3" title body cmts started_now guidance prompt logf rc
  # Spawn-time claim re-check: a "dispatch started" newer than what we saw at
  # evaluation time means someone else claimed it — abort.
  title=$(api "repos/$REPO/issues/$n" --jq '.title')
  body=$(api "repos/$REPO/issues/$n" --jq '.body // ""')
  cmts=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -s 'add | sort_by(.created_at)')
  started_now=$(jq -r '[.[] | select(.body | contains("dispatch started")) | .created_at] | max // ""' <<<"$cmts")
  # Owner guidance (owner 2026-12-05): re-dispatches MUST carry the owner's
  # guidance verbatim. Pick the newest comment authored by the repo OWNER
  # (user.type == "User", author_association == "OWNER") that is newer than
  # the last dispatch start — captures both the fix-rejected deny notes that
  # authorize a re-dispatch round and any mid-work steering. With no prior
  # dispatch (first pickup), any owner comment qualifies. Every comment is
  # POSTed through the owner PAT (agent/gh/GHA text shows the same user and
  # association), so machine-authored traffic is excluded by shape: pipeline
  # markers, dispatch protocol lines, terminal evidence/fix reports, and
  # loop/sweeper label-correction notes. Empty = embed nothing.
  guidance=$(jq -r --arg st "$started_captured" '
    def machine:
      (contains("bytescape-pipeline"))
      or (startswith("dispatch started "))
      or (test("^(\\*\\*Dispatch evidence|\\*\\*Fix report|\\*\\*Ticket fixed|\\*\\*Declined)"))
      or (test("^(label corrected:|label restored:|Reconcile:|Evidence \\()"))
      or (contains("dispatch done #"))
      or (startswith("dispatch claimed"))
      or (startswith("You are a dispatched fix agent"));
    [.[] | select((.user.type // "") == "User"
        and (.author_association // "") == "OWNER"
        and (.created_at > (if $st == "" then "1970-01-01T00:00:00Z" else $st end))
        and (((.body // "") | machine) | not))]
    | ((last | .body?) // "")' <<<"$cmts")
  # Skip ONLY when a dispatch started NEWER than what evaluation saw exists.
  # A bare != false-positives on empty output (spawn skip #56/#57 appeared ("")
  # at 2026-12-05T02:30) and silently no-ops the spawn — owner-reported bug.
  if [ -n "$started_now" ] && { [ -z "$started_captured" ] || [ "$started_now" \> "$started_captured" ]; }; then
    log "spawn skip #$n: dispatch started appeared ($started_now) — claimed elsewhere"
    return 0
  fi
  echo "$newest_marker_ts $(date +%s)" >"$CLAIMS/$n"
  prompt=$(build_prompt "$n" "$title" "$body" "$reason" "$guidance")
  log "spawn: #$n reason=$reason timeout=${SPAWN_TIMEOUT_S}s"
  logf="$LOG_DIR/dispatch-$n-$(date +%s).log"
  # Capture the prompt verbatim at log head: E2E evidence quotes the exact
  # "Owner guidance" line the spawned agent received.
  printf '=== dispatch prompt (issue #%s) ===\n%s\n=== end dispatch prompt ===\n' "$n" "$prompt" >"$logf"
  set +e
  # Model pinned (owner 2026-12-05): dispatch agents run mimo-v2.6-flash on
  # ollama-cloud — NOT kimi, whose stored OAuth is what an unkeyed spawn fell
  # through to (5-hour quota 429'd #12 at 13:42/14:24/14:36). Id matches
  # modelRoles.default so fallbackChains aliasing applies.
  timeout "$SPAWN_TIMEOUT_S" omp -p "$prompt" --model=ollama-cloud/mimo-v2.6-flash >>"$logf" 2>&1
  rc=$?
  set -e
  log "spawn done: #$n exit=$rc log=$logf"
}

# ---------------------------------------------------------------------------
mapfile -t issues < <(
  { api "repos/$REPO/issues?state=open&per_page=100" --paginate
    # Recently-closed (newest 30): gate 2 closes the issue seconds after
    # status/fixed — class D must still see it to deploy. Helper gates make
    # scanning closed issues safe (frozen/consumed/no-branch all skip).
    api "repos/$REPO/issues?state=closed&labels=status%2Ffixed&sort=updated&direction=desc&per_page=30" --paginate
  } | jq -r '.[] | select(has("pull_request") | not) | .number' | sort -un
)

scanned=0; cD=0; cA=0; cB=0; cC=0; parked=0; spawned=0; reconciled=0
for n in "${issues[@]}"; do
  scanned=$((scanned + 1))
  approved=false working=false statuscount=0
  started_ts="" markers_newer=0 newest_marker_ts="" sweep_ts="" owner_ts=""
  state=$(jq -n --argjson iss "$(api "repos/$REPO/issues/$n")" \
                      --argjson cms "$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate | jq -s add)" \
                      --argjson evs "$(api "repos/$REPO/issues/$n/events?per_page=100" --paginate | jq -s add)" \
                      '{labels: $iss.labels, comments: $cms, events: $evs}')
  read_state "$state"
  action=""

  # Instrumentation: every classification below logs its outcome + key values
  # (started_ts, owner_ts, markers_newer, marker/claim ages) so no skip is ever
  # silent. "skip" lines are informational; only spawn lines start dispatches.
  marker_age="-"
  [ -n "$newest_marker_ts" ] && marker_age="$(age_s "$newest_marker_ts")"
  claim_ok=false claim_note=""
  if claim_fresh "$n"; then claim_ok=true; claim_note="claim=fresh"; else claim_note="claim=stale-or-none"; fi
  diag="started=${started_ts:-none} owner=${owner_ts:-none} markers_newer=$markers_newer marker_age_s=$marker_age working=$working statuscount=$statuscount $claim_note"

  # Label-truth gap fix (owner 2026-12-05): status/agent-working with NO live
  # dispatch (claim stale + no matching process) must never persist past the
  # spawn window. Reconcile at most one issue per cycle; approved issues skip
  # this (class A re-normalizes them into a fresh dispatch anyway).
  if [ "$working" = true ] && [ "$approved" = false ] \
     && [ "$claim_ok" = false ] && [ "$reconciled" -lt 1 ]; then
    if [ "$DRY" = 1 ]; then
      log "dry reconcile #$n: would clear status/agent-working + restore lifecycle label (claim stale, no live dispatch, no pending marker)"
    elif reconcile_issue "$n" "$state"; then
      reconciled=$((reconciled + 1))
      log "eval #$n -> skip | reconciled dead dispatch before classification | $diag"
      continue
    fi
  fi

  # Class D (gate 2 passed): status/fixed -> EXACTLY ONE prod deploy per fix
  # commit, delegated entirely to the helper's skip gates (frozen, no fix
  # branch, sha consumed in ledger OR on-issue proof comment). Priority over
  # A/B/C: a just-closed status/fixed issue must deploy, not re-dispatch.
  # Closed issues carry no open-work labels, so this only ever fires on D.
  case ",$(jq -r '[.labels[].name] | join(",")' <<<"$state")," in
    *,status/fixed,*)
      cD=$((cD + 1))
      if [ "$DRY" = 1 ]; then
        log "dry D #$n: would invoke issue-deploy.sh $n --dry-run"
      elif "$DEPLOY_HELPER" "$n"; then
        log "class D #$n: issue-deploy.sh completed (deployed or gated skip — see helper log)"
      else
        log "class D #$n: issue-deploy.sh FAILED (rc=$?) — retrying next cycle"
      fi
      continue
      ;;
  esac

  if [ "$approved" = true ]; then
    # A: owner intent overrides cap. GHA (fires off our label PATCH) posts the
    # marker; after a short wait we post our own only if GHA's is absent.
    if claim_fresh "$n"; then
      action="A-skip-claim-fresh"
    else
      action="A"
    fi
    log "eval #$n -> $action | approved=true | $diag"
  elif { [ -n "$newest_marker_ts" ] && [ "$newest_marker_ts" \> "$started_ts" ]; } \
    || { [ -n "$owner_ts" ] && [ "$owner_ts" \> "$started_ts" ] && [ "$working" = true ]; }; then
    # Pending dispatch = marker newer than last started, OR a fresh owner gate
    # action (approved/fix-rejected) with GHA already normalized the labels
    # (GHA consumes the gate label in ~9s, so label-state alone can't see it).
    # Guarantees: any owner action -> spawn attempt within one cycle.
    if [ "$marker_age" != "-" ] && [ "$marker_age" -lt "$PICKUP_DELAY_S" ]; then
      action="B-too-new"
    elif [ "$markers_newer" -ge "$MAX_ATTEMPTS" ]; then
      action="park"
    elif claim_fresh "$n"; then
      action="B-skip-claim-fresh"
    else
      action="B"
    fi
    log "eval #$n -> $action | classB pending-dispatch | $diag"
  elif [ "$statuscount" -eq 0 ] && [ -n "$sweep_ts" ] && [ "$(age_s "$sweep_ts")" -ge "$SWEEP_BACKOFF_S" ]; then
    if [ "$markers_newer" -ge "$MAX_ATTEMPTS" ]; then
      action="park"
    elif claim_fresh "$n"; then
      action="C-skip-claim-fresh"
    else
      action="C"
    fi
    log "eval #$n -> $action | classC sweep-backlog sweep_ts=$sweep_ts | $diag"
  else
    action="skip"
    log "eval #$n -> skip | no owner action, no unconsumed marker, no sweep backlog | $diag"
  fi

  case "$action" in
    A)
      cA=$((cA + 1))
      if [ "$DRY" = 1 ]; then log "dry A #$n: normalize + spawn"; continue; fi
      started_captured="$started_ts"
      normalize_labels "$n"
      log "class A #$n: normalized to status/agent-working (owner approved)"
      # GHA agent-dispatch.yml normally posts the marker off our label event;
      # give it a moment, then post our own if it did not (GHA down/slow).
      sleep 20
      newest_marker_ts=$(api "repos/$REPO/issues/$n/comments?per_page=100" --paginate \
        | jq -rs --arg M "$DISPATCH_MARKER" 'add | [.[] | select(.body | contains($M)) | .created_at] | max // ""')
      if [ -z "$newest_marker_ts" ] || { [ -n "$started_captured" ] && [[ ! "$newest_marker_ts" > "$started_captured" ]]; }; then
        newest_marker_ts=$(post_marker "$n" "approved-label pickup (GHA dispatch marker absent)")
        log "class A #$n: posted fallback dispatch marker (GHA marker absent)"
      fi
      spawn "$n" "approved-label pickup" "$started_captured" && spawned=$((spawned + 1))
      ;;
    B)
      cB=$((cB + 1))
      if [ "$DRY" = 1 ]; then log "dry B #$n: marker=$newest_marker_ts markers_newer=$markers_newer -> spawn"; continue; fi
      spawn "$n" "unconsumed dispatch marker" "$started_ts" && spawned=$((spawned + 1))
      ;;
    C)
      cC=$((cC + 1))
      if [ "$DRY" = 1 ]; then log "dry C #$n: sweep=$sweep_ts markers_newer=$markers_newer -> post marker + spawn"; continue; fi
      newest_marker_ts=$(post_marker "$n" "backlog re-dispatch after truth sweep")
      log "class C #$n: posted fresh dispatch marker (backlog re-dispatch)"
      spawn "$n" "backlog re-dispatch after truth sweep" "$started_ts"
      spawned=$((spawned + 1))
      ;;
    park)
      parked=$((parked + 1))
      log "parked: #$n needs owner attention (markers_newer_than_started=$markers_newer >= $MAX_ATTEMPTS)"
      ;;
    *-skip-*|*-too-new)
      : # already logged via the eval line above (reason + key values)
      ;;
  esac
done

log "loop: $scanned scanned, D=$cD A=$cA B=$cB C=$cC parked=$parked spawned=$spawned reconciled=$reconciled"
exit 0
