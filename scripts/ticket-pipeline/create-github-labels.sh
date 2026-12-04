#!/usr/bin/env bash
# One-time (re-runnable) creation of the status/* label set for the Bytescape
# GitHub intake repo. Requires GH_TOKEN (repo-scope fine-grained PAT) and gh.
set -euo pipefail

REPO="${REPO:-robbietherobot64/Bytescape}"

declare -a LABELS=(
  "status/triage:#d1d4f8:Awaiting owner review (gate 1)"
  "status/approved:#0e8a16:Gate 1 approved - eligible for agent dispatch"
  "status/agent-working:#fbca04:Agent is working the ticket"
  "status/fix-proposed:#1d76db:Fix proposed (PR/MR open) - awaiting gate 2"
  "status/fix-rejected:#d93f0b:Gate 2 denied - loops back to agent (cap 3)"
  "status/fixed:#0e8a16:Fixed and approved (terminal)"
  "status/declined:#ffffff:Declined by owner (terminal)"
)

for spec in "${LABELS[@]}"; do
  IFS=':' read -r name color desc <<<"$spec"
  gh label create "$name" \
    --repo "$REPO" \
    --color "${color#\#}" \
    --description "$desc" \
    --force 2>/dev/null && echo "ok: $name" || echo "exists/failed: $name"
done
