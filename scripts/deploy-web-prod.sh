#!/usr/bin/env bash
set -euo pipefail

# Production frontend deploy. Guarded on purpose: the test and prod static
# roots are one path segment apart (see docs/deploy.md).
#
# Requires PROD_DEPLOY=1. Prints the exact target host + root and requires the
# operator to type the root path before building or copying anything.

HOST="${PROD_SSH_HOST:-root@test.bytescape.social}" # both sites share one box
ROOT="/srv/bytescape/frontend"

if [[ "${PROD_DEPLOY:-}" != "1" ]]; then
  echo "refusing: production deploy requires PROD_DEPLOY=1" >&2
  exit 1
fi

echo "PRODUCTION frontend deploy"
echo "  ssh host : ${HOST}"
echo "  root     : ${ROOT}"
echo "  site     : https://bytescape.social"
printf 'Type the target root (%s) to continue: ' "${ROOT}"
read -r answer
if [[ "${answer}" != "${ROOT}" ]]; then
  echo "aborted: confirmation did not match" >&2
  exit 1
fi

npm run build:web
rsync -az --delete apps/web/dist/ "${HOST}:${ROOT}/"
echo "deployed to ${HOST}:${ROOT}"
