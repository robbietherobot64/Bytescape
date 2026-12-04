#!/usr/bin/env bash
# issue-truth-sweep.sh — hourly GitHub issue-state truth enforcer.
#
# Rule 1: any open issue labeled status/agent-working with NO comment matching
#         "dispatch started" newer than 2h -> remove the label + comment.
# Rule 2: any open issue with a dispatch marker (<!-- bytescape-pipeline-dispatch -->)
#         older than 4h, no "dispatch started" comment newer than that marker, and
#         no truth-sweeper comment newer than the newest such marker
#         -> post one closing comment + remove status/agent-working if present.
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
    if [ "$DRY" = 1 ]; then
      echo "[dry-run] rule1: #$n would clear status/agent-working (no dispatch-started within 2h)"
      actions=$((actions + 1))
      continue
    fi
    kept=$(jq -c '[.labels[].name | select(. != "status/agent-working")]' <<<"$issue")
    api PATCH "/repos/${REPO}/issues/${n}" -H "Content-Type: application/json" \
      -d "$(jq -n --argjson l "$kept" '{labels:$l}')" >/dev/null
    api POST "/repos/${REPO}/issues/${n}/comments" -H "Content-Type: application/json" \
      -d "$(jq -n --arg b "${SWEEP_MARKER}"$'\n'"Sweep: removed \`status/agent-working\` — no fresh dispatch-start marker newer than ${WINDOW_LABEL_S}s." '{body:$b}')" >/dev/null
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
    newest_sweep=$(jq -r --arg m "$SWEEP_MARKER" '[.[] | select(.body | contains($m)) | .created_at] | max // empty' <<<"$comments")
    if [ -z "$newest_sweep" ] || [[ "$newest_sweep" < "$unconsumed" ]]; then
      if [ "$DRY" = 1 ]; then
        echo "[dry-run] rule2: #$n would post closing comment (marker unconsumed >4h)"
        actions=$((actions + 1))
        continue
      fi
      api POST "/repos/${REPO}/issues/${n}/comments" -H "Content-Type: application/json" \
        -d "$(jq -n --arg b "${SWEEP_MARKER}"$'\n'"**Dispatch auto-closed — sweep.** No dispatch-start reply within 4h of the dispatch marker; the dispatch is treated as unconsumed. Re-dispatch to continue." '{body:$b}')" >/dev/null
      echo "rule2: #$n closing comment posted (marker unconsumed >4h)"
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
