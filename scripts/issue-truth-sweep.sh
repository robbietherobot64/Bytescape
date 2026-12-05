#!/usr/bin/env bash
# issue-truth-sweep.sh — hourly GitHub issue-state truth enforcer.
#
# Rule 1: any open issue labeled status/agent-working with NO comment matching
#         "dispatch started" newer than 2h -> remove the label + queue a
#         replacement dispatch: post a fresh dispatch marker unless a pending
#         (unconsumed) marker already exists — the 2-min issue-dispatch loop
#         consumes markers as the pending-dispatch signal, so the issue is
#         never left zombie (label cleared, nothing queued). The marker is
#         posted after the truth comment, keeping rule 2's comment<marker
#         guard satisfied for that marker's whole 4h life.
# Rule 2: any open issue with a dispatch marker (<!-- bytescape-pipeline-dispatch -->)
#         older than 4h, no "dispatch started" comment newer than that marker, and
#         no truth-sweeper comment newer than the newest such marker
#         -> post one closing comment + a fresh backup dispatch marker (unless
#         the loop's 3-marker park cap is reached) + remove status/agent-working
#         if present.
#
# Token: GITHUB_TOKEN env, else GITHUB_TOKEN= line in /opt/bytescape-test/.env.
# Never echoes the token. One-line summary per action to stdout. Exit 0 always
# unless the API/token is unusable (exit 1 with a non-secret error line).
set -euo pipefail

DRY=0
for a in "$@"; do case "$a" in --dry-run) DRY=1 ;; esac; done

REPO="robbietherobot64/Bytescape"
ENV_FILE="/opt/bytescape-test/.env"
DISPATCH_MARKER='<!-- bytescape-pipeline-dispatch -->'
SWEEP_MARKER='<!-- bytescape-pipeline-truth-sweep -->'
WINDOW_LABEL_S=$((2 * 3600))   # rule 1: dispatch-started recency window
WINDOW_MARKER_S=$((4 * 3600))  # rule 2: unconsumed-marker age threshold

api() { # api METHOD PATH [curl -f data args...]
  local method="$1" path="$2"; shift 2
  curl -fsS -X "$method" -H "Authorization: Bearer $GITHUB_TOKEN" \
    -H "Accept: application/vnd.github+json" \
    "$@" \
    "https://api.github.com${path}"
}

if [ -z "${GITHUB_TOKEN:-}" ]; then
  GITHUB_TOKEN=$(grep -m1 '^GITHUB_TOKEN=' "$ENV_FILE" 2>/dev/null | cut -d= -f2- || true)
fi
if [ -z "${GITHUB_TOKEN:-}" ]; then
  echo "issue-truth-sweep: no token (env GITHUB_TOKEN or $ENV_FILE)" >&2
  exit 1
fi

now=$(date +%s)
age_s() { local c; c=$(date -d "$1" +%s); echo $((now - c)); }

# All open issues (PRs filtered out), paginated.
mapfile -t issues < <(
  for page in 1 2 3 4; do
    api GET "/repos/${REPO}/issues?state=open&per_page=100&page=${page}" \
      | jq -r '.[] | select(has("pull_request") | not) | .number'
  done | sort -un
)

actions=0
for n in "${issues[@]}"; do
  issue=$(api GET "/repos/${REPO}/issues/${n}")
  labels=$(jq -r '[.labels[].name] | join(",")' <<<"$issue")
  comments=$(api GET "/repos/${REPO}/issues/${n}/comments?per_page=100")

  # Newest "dispatch started" comment age (-1 = none; sweeper comments excluded).
  newest_started=$(jq -r --arg s "$SWEEP_MARKER" '[.[] | select((.body | test("dispatch started")) and ((.body | contains($s)) | not)) | .created_at] | max // empty' <<<"$comments")
  started_age=-1
  [ -n "$newest_started" ] && started_age=$(age_s "$newest_started")

  # --- Rule 1: stale status/agent-working without a fresh dispatch-started reply.
  if [[ ",$labels," == *",status/agent-working,"* ]] && [ "$started_age" -lt 0 -o "$started_age" -gt "$WINDOW_LABEL_S" ]; then
    # Is a replacement dispatch already pending? (newest dispatch marker newer
    # than the newest "dispatch started" reply — the loop consumes that as the
    # queued-dispatch signal, so a pending marker means no new one is needed.)
    pending=$(jq -r --arg m "$DISPATCH_MARKER" '
      ([.[] | select(.body | contains($m)) | .created_at] | max) as $mk
      | ([.[] | select((.body | test("dispatch started")) and ((.body | contains($m)) | not)) | .created_at] | max) as $st
      | if $mk == null then "none" elif ($st == null) or ($mk > $st) then "yes" else "none" end' <<<"$comments")
    if [ "$DRY" = 1 ]; then
      echo "[dry-run] rule1: #$n would clear status/agent-working (no dispatch-started within 2h)$([ "$pending" = "none" ] && echo ' + queue backup dispatch marker')"
      actions=$((actions + 1))
      continue
    fi
    kept=$(jq -c '[.labels[].name | select(. != "status/agent-working")]' <<<"$issue")
    api PATCH "/repos/${REPO}/issues/${n}" -H "Content-Type: application/json" \
      -d "$(jq -n --argjson l "$kept" '{labels:$l}')" >/dev/null
    api POST "/repos/${REPO}/issues/${n}/comments" -H "Content-Type: application/json" \
      -d "$(jq -n --arg b "${SWEEP_MARKER}"$'\n'"Sweep: removed \`status/agent-working\` — no fresh dispatch-start marker newer than ${WINDOW_LABEL_S}s." '{body:$b}')" >/dev/null
    # Backup plan (owner directive 2026-12-05): a cleared label must leave a
    # queued replacement dispatch, not a dead issue. The truth comment above is
    # posted BEFORE the marker so the marker id is newer than the comment —
    # rule 2's id guard then still admits a later cycle. A pending marker also
    # keeps the >4h rule-2 guard (comment < marker) satisfied, so our own truth
    # comment can never satisfy rule 2 on this issue.
    if [ "$pending" = "none" ]; then
      api POST "/repos/${REPO}/issues/${n}/comments" -H "Content-Type: application/json" \
        -d "$(jq -n --arg b "${DISPATCH_MARKER}"$'\n'"Backup re-dispatch queued — no live dispatch detected (stale \`status/agent-working\` cleared); the issue-dispatch loop will spawn an agent." '{body:$b}')" >/dev/null
      echo "rule1: #$n backup dispatch marker queued (no pending marker)"
    else
      echo "rule1: #$n dispatch already pending — no marker queued"
    fi
    echo "rule1: #$n label cleared (no dispatch-started within 2h)"
    actions=$((actions + 1))
    labels="${labels/status\/agent-working/}"
  fi

  # --- Rule 2: unconsumed dispatch markers (>4h) -> closing comment + label cleanup.
  # Find newest unconsumed marker: marker, age > 4h, no newer "dispatch started".
  unconsumed=$(jq -r --arg m "$DISPATCH_MARKER" --arg s "$SWEEP_MARKER" '
    [.[] | select(.body | contains($m)) | {t: .created_at}] as $mk
    | ([.[] | select((.body | test("dispatch started")) and ((.body | contains($s)) | not)) | .created_at] | max) as $st
    | [$mk[] | select(($st == null) or (.t > $st))] | max_by(.t) | .t // empty' <<<"$comments")
  if [ -n "$unconsumed" ] && [ "$(age_s "$unconsumed")" -gt "$WINDOW_MARKER_S" ]; then
    # Idempotency: skip if a truth-sweeper comment is newer than that marker.
    # Compare comment IDs, not created_at: the sweep posts its comment and any
    # backup marker back-to-back, and created_at is second-precision — equal
    # timestamps would permanently disarm rule 2 for that marker.
    newest_sweep=$(jq -r --arg m "$SWEEP_MARKER" '[.[] | select(.body | contains($m)) | .id] | max // empty' <<<"$comments")
    marker_id=$(jq -r --arg m "$DISPATCH_MARKER" --arg t "$unconsumed" '[.[] | select((.body | contains($m)) and (.created_at == $t)) | .id] | max // empty' <<<"$comments")
    if [ -z "$newest_sweep" ] || { [ -n "$marker_id" ] && [ "$newest_sweep" -lt "$marker_id" ]; }; then
      if [ "$DRY" = 1 ]; then
        echo "[dry-run] rule2: #$n would post closing comment (marker unconsumed >4h)"
        actions=$((actions + 1))
        continue
      fi
      api POST "/repos/${REPO}/issues/${n}/comments" -H "Content-Type: application/json" \
        -d "$(jq -n --arg b "${SWEEP_MARKER}"$'\n'"**Dispatch auto-closed — sweep.** No dispatch-start reply within 4h of the dispatch marker; the dispatch is treated as unconsumed. Re-dispatch to continue." '{body:$b}')" >/dev/null
      echo "rule2: #$n closing comment posted (marker unconsumed >4h)"
      actions=$((actions + 1))
      # Backup plan (owner directive 2026-12-05): dead dispatch detected ->
      # queue a replacement, capped at the loop's anti-flap park limit
      # (MAX_ATTEMPTS=3 in issue-dispatch-loop.sh): once 3 dispatch markers are
      # newer than the newest "dispatch started", the loop parks the issue for
      # owner attention and a further marker would only add comment noise.
      mk_count=$(jq -r --arg m "$DISPATCH_MARKER" '
        ([.[] | select(.body | test("dispatch started")) | .created_at] | max) as $st
        | ([.[] | select((.body | contains($m)) and (($st == null) or (.created_at > $st)))] | length)' <<<"$comments")
      if [ "$mk_count" -lt 3 ]; then
        api POST "/repos/${REPO}/issues/${n}/comments" -H "Content-Type: application/json" \
          -d "$(jq -n --arg b "${DISPATCH_MARKER}"$'\n'"Backup re-dispatch queued — dispatch auto-closed (marker unconsumed >4h, no live agent); the issue-dispatch loop will spawn an agent." '{body:$b}')" >/dev/null
        echo "rule2: #$n backup dispatch marker queued (markers_newer=$mk_count < 3)"
      else
        echo "rule2: #$n park cap reached (markers_newer=$mk_count >= 3) — no marker queued, owner attention"
      fi
      actions=$((actions + 1))
      if [[ ",$labels," == *",status/agent-working,"* ]]; then
        kept=$(jq -c '[.labels[].name | select(. != "status/agent-working")]' <<<"$issue")
        api PATCH "/repos/${REPO}/issues/${n}" -H "Content-Type: application/json" \
          -d "$(jq -n --argjson l "$kept" '{labels:$l}')" >/dev/null
        echo "rule2: #$n status/agent-working removed with closing comment"
        actions=$((actions + 1))
      fi
    fi
  fi
done

echo "issue-truth-sweep: ${#issues[@]} open issues scanned, ${actions} actions$([ "$DRY" = 1 ] && echo ' (dry-run)')"
exit 0
