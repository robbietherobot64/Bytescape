#!/usr/bin/env bash
# One-time backfill: stamp type labels (bug/enhancement/question) on intake-filed
# GitHub issues #8..#25 that already carry the "- Type: ..." context line but no
# type label. Idempotent: skips issues that already have a type label.
# Requires GH_TOKEN (repo-scope fine-grained PAT) and gh.
set -euo pipefail

REPO="${REPO:-robbietherobot64/Bytescape}"
FROM="${1:-8}"
TO="${2:-25}"

for n in $(seq "$FROM" "$TO"); do
  json=$(gh api "repos/$REPO/issues/$n" 2>/dev/null) || { echo "skip #$n (fetch failed)"; continue; }
  state=$(jq -r .state <<<"$json")
  [ "$state" = "open" ] || { echo "skip #$n (closed)"; continue; }

  has_type=$(jq '[.labels[].name | select(. == "bug" or . == "enhancement" or . == "question")] | length' <<<"$json")
  [ "$has_type" -eq 0 ] || { echo "skip #$n (type label present)"; continue; }

  body=$(jq -r '.body // ""' <<<"$json")
  type_label=""
  if grep -qiE '^[[:space:]]*-[[:space:]]*Type:[[:space:]]*(Bug|Defect)' <<<"$body"; then
    type_label="bug"
  elif grep -qiE '^[[:space:]]*-[[:space:]]*Type:[[:space:]]*(Idea|Feature|Enhancement)' <<<"$body"; then
    type_label="enhancement"
  elif grep -qiE '^[[:space:]]*-[[:space:]]*Type:[[:space:]]*Question' <<<"$body"; then
    type_label="question"
  fi

  if [ -n "$type_label" ]; then
    gh api -X POST "repos/$REPO/issues/$n/labels" -f "labels[]=$type_label" >/dev/null
    echo "stamped #$n -> $type_label"
  else
    echo "no Type line found in #$n (manual: bug|enhancement|question)"
  fi
done
