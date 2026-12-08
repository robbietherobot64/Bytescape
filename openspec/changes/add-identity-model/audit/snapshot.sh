#!/usr/bin/env bash
# Snapshot every row of the shadow-account cleanup set from the TEST DB (reversible).
# Run from anywhere; writes cleanup-snapshot-<ts>.sql next to this script.
set -euo pipefail
cd "$(dirname "$0")"

SHADOW='6b5fc31c-c823-4945-8ede-cdf390e255e8'
ACTOR='https://test.bytescape.social/@lovingisliving'
REMOTE='root@test.bytescape.social'
TS=$(date -u +%Y%m%dT%H%M%SZ)
OUT="cleanup-snapshot-${TS}.sql"

psqlq() { # server-side single query, trimmed
  ssh -o BatchMode=yes "$REMOTE" \
    "source /opt/bytescape-test/.env; psql \"\$DATABASE_URL\" -q -t -A -v ON_ERROR_STOP=1 -c \"$1\""
}

cols_for() { # quoted column list for a table
  psqlq "SELECT string_agg(format('%I', column_name), ', ' ORDER BY ordinal_position)
         FROM information_schema.columns
         WHERE table_schema='public' AND table_name='$1'"
}

dump() { # table-name, where-clause -> COPY ... FROM stdin block
  local t="$1" w="$2" cols data
  cols=$(cols_for "$t")
  [ -n "$cols" ] || { echo "-- SKIP $t (no columns)"; return 0; }
  data=$(psqlq "COPY (SELECT * FROM $t WHERE $w) TO STDOUT") \
    || { echo "-- ERROR dumping $t WHERE $w"; return 1; }
  echo "COPY $t ($cols) FROM stdin;"
  printf '%s\n' "$data"
  echo '\.'
}

count_of() {
  local n
  n=$(psqlq "SELECT count(*) FROM $1 WHERE $2")
  printf '%s\t%s rows\twhere: %s\n' "$1" "$n" "$2"
}

{
  echo "-- Shadow-account cleanup snapshot (TEST DB) — $TS UTC"
  echo "-- Target: user $SHADOW / actor $ACTOR"
  echo "-- Restore: psql \"\$DATABASE_URL\" -f <this file> (COPY blocks are stdin-form)"
  echo
  echo "== DELETE-set rows (captured pre-cleanup) =="
  dump users "id = '$SHADOW'"
  dump ap_activities "actor_id = '$ACTOR' OR object_id ILIKE '%lovingisliving%'"
  dump ap_delivery_queue "activity_id IN (SELECT id FROM ap_activities WHERE actor_id = '$ACTOR' OR object_id ILIKE '%lovingisliving%')"
  dump follows "follower_id = '$SHADOW' OR followed_actor ILIKE '%lovingisliving%'"
  echo
  echo "== PRESERVED-set rows (verify identical post-cleanup) =="
  dump linked_accounts "user_id = '$SHADOW'"
  dump posting_identities "user_id = '$SHADOW'"
  dump retired_ap_actors "user_id = '$SHADOW' OR actor_id ILIKE '%lovingisliving%' OR username = 'lovingisliving'"
  dump appview_did_handle "did IN ('did:plc:qqjfb22jzrhijwsuiqjqntdl', 'did:plc:qa4nnieqp6k5bf4j7s6mu2i3') OR handle ILIKE '%lovingisliving%'"
  dump pds_accounts "user_id = '$SHADOW' OR handle ILIKE '%lovingisliving%'"
  dump pds_did_reidentify "user_id = '$SHADOW' OR username ILIKE '%lovingisliving%'"
  echo
  echo "== PRESERVED-set counts (big tables) =="
  count_of reactions "user_id = '$SHADOW'"
  count_of refresh_tokens "user_id = '$SHADOW'"
  count_of follow_requests "user_id = '$SHADOW'"
  count_of subscriptions "user_id = '$SHADOW'"
  count_of ap_inbox_rejections "path LIKE '%lovingisliving%'"
} > "$OUT"

echo "wrote $PWD/$OUT ($(wc -l < "$OUT") lines)"
