#!/usr/bin/env bash
# Re-derive the classifieds read model from the local PDS record store.
# Usage: BYTESCAPE_URL=https://test.bytescape.social ADMIN_TOKEN=... ./ops/rebuild-classifieds.sh
set -euo pipefail
: "${ADMIN_TOKEN:?ADMIN_TOKEN is required}"
: "${BYTESCAPE_URL:=https://test.bytescape.social}"
curl -fsS -X POST "$BYTESCAPE_URL/api/classifieds/admin/rebuild" \
  -H "Authorization: Bearer $ADMIN_TOKEN" \
  -H 'content-type: application/json'
echo
