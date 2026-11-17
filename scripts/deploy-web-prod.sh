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

# Build from a CLEAN checkout of HEAD, never the shared working tree: other
# agents constantly carry uncommitted FE work, and shipping it to prod by
# accident is exactly the class of incident this script exists to prevent.
REPO="$(git rev-parse --show-toplevel)"
SHA="$(git -C "$REPO" rev-parse HEAD)"
WT="$(mktemp -d /tmp/bytescape-deploy.XXXXXX)"
cleanup() { git -C "$REPO" worktree remove --force "$WT" >/dev/null 2>&1 || rm -rf "$WT"; }
trap cleanup EXIT

echo "  commit   : ${SHA} (clean worktree build)"
git -C "$REPO" worktree add --detach "$WT" "$SHA" >/dev/null
ln -sfn "${REPO}/node_modules" "${WT}/node_modules"
ln -sfn "${REPO}/apps/web/node_modules" "${WT}/apps/web/node_modules"

(cd "${WT}/apps/web" && npx tsc --noEmit && npm run build)
echo "  bundle   : $(grep -o 'index-[A-Za-z0-9_-]*\.js' "${WT}/apps/web/dist/index.html")"
rsync -az --delete "${WT}/apps/web/dist/" "${HOST}:${ROOT}/"
echo "deployed ${SHA} to ${HOST}:${ROOT}"
