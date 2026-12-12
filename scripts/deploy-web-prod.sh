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
cleanup() { git -C "$REPO" worktree remove --force "$WT" >/dev/null 2>&1 || rm -rf "$WT"; rm -f ${META_JSON:+"$META_JSON"} ${REVISION_FILE:+"$REVISION_FILE"}; }
trap cleanup EXIT

echo "  commit   : ${SHA} (clean worktree build)"
git -C "$REPO" worktree add --detach "$WT" "$SHA" >/dev/null
ln -sfn "${REPO}/node_modules" "${WT}/node_modules"
ln -sfn "${REPO}/apps/web/node_modules" "${WT}/apps/web/node_modules"

(cd "${WT}/apps/web" && npx tsc --noEmit && npm run build)
echo "  bundle   : $(grep -o 'index-[A-Za-z0-9_-]*\.js' "${WT}/apps/web/dist/index.html")"

# ORDER MATTERS — assets/ BEFORE index.html (same rule as
# scripts/deploy-web-test.sh): /assets/* is served immutable, so a single
# non-atomic copy of dist/ lets the served entry document reference asset
# hashes that have not landed — a browser fetching one caches the SPA
# fallback (text/html) as immutable for a year (a permanently black app).
# Assets copy ADDITIVELY (no --delete before the flip) so old-index clients
# keep resolving their old hashes; orphaned assets are a documented
# follow-up (versioned dir + symlink flip supersedes both).
rsync -az --chmod=D755,F644 "${WT}/apps/web/dist/assets/" "${HOST}:${ROOT}/assets/"
# Public extras (brand kit, favicons) — additive, before the entry document.
rsync -az --chmod=D755,F644 "${WT}/apps/web/dist/brand/" "${HOST}:${ROOT}/brand/"
# OAuth client metadata for the Caddy static root (the @oauth_meta block
# serves /oauth/client-metadata.json STATICALLY from /srv/bytescape/static/,
# shadowing the dynamic handler). Sync it with the build or the served scopes
# silently drift from BSKY_OAUTH_SCOPES (stale file = tokens minted without
# write grants). Source comes from the same clean checkout as the bundle.
META_JSON="$(mktemp)"
sed 's|__BASE_URL__|https://bytescape.social|g' "${WT}/deploy/client-metadata.json" > "$META_JSON"
rsync -az --chmod=D755,F644 "$META_JSON" "${HOST}:/srv/bytescape/static/client-metadata.json"
# Root statics — report.html, home.html, REVISION, SHA256SUMS.txt sit at the
# site root and are produced by OTHER writers than the app build (report
# intake page, maze homepage, deploy marker, homepage checksums). Re-sync
# them from the clean checkout every deploy so a stale frontend redeploy can
# never silently revert them (multi-writer hazard). REVISION is regenerated
# from THIS build (no repo copy exists). Individual files only — never a
# whole-tree raw rsync; assets-before-index ordering below is untouched.
REVISION_FILE="$(mktemp)"
printf 'git=%s\nbundle=%s\n' "$SHA" \
  "$(grep -o 'index-[A-Za-z0-9_-]*\.js' "${WT}/apps/web/dist/index.html" | head -1)" > "$REVISION_FILE"
"${WT}/scripts/check-report-html.sh"
rsync -az --chmod=D755,F644 "${WT}/deploy/report.html" "${HOST}:${ROOT}/report.html"
rsync -az --chmod=D755,F644 "${WT}/homepage/site/index.html" "${HOST}:${ROOT}/home.html"
rsync -az --chmod=D755,F644 "$REVISION_FILE" "${HOST}:${ROOT}/REVISION"
rsync -az --chmod=D755,F644 "${WT}/homepage/SHA256SUMS.txt" "${HOST}:${ROOT}/SHA256SUMS.txt"
rsync -az --chmod=D755,F644 "${WT}/apps/web/dist/index.html" "${HOST}:${ROOT}/"

# Verify what is actually SERVED (content type, not just a 200 — a missing
# asset answers with the SPA's text/html and would false-pass existence).
# Fetch the APP ENTRY (/login, pre-auth and stable), not bare / — since
# 10b1f00 the Caddy @home matcher serves static home.html (maze bundle) on
# / by design, so root would compare the maze hash against the app build.
PROD_URL="https://bytescape.social"
SERVED_HTML=$(curl -fsS "${PROD_URL}/login")
SERVED_INDEX=$(printf '%s' "$SERVED_HTML" | grep -o 'index-[A-Za-z0-9_-]*\.js' | head -1)
LOCAL_INDEX=$(grep -o 'index-[A-Za-z0-9_-]*\.js' "${WT}/apps/web/dist/index.html" | head -1)
if [ "$SERVED_INDEX" != "$LOCAL_INDEX" ]; then
  echo "FAIL: served index.html references ${SERVED_INDEX:-none} but the build is ${LOCAL_INDEX:-none}" >&2
  exit 1
fi
CT=$(curl -fsS -o /dev/null -w '%{content_type}' "${PROD_URL}/assets/${SERVED_INDEX}")
case "$CT" in
  *javascript*) : ;;
  *) echo "FAIL: /assets/${SERVED_INDEX} served as '${CT}' (SPA fallback — asset missing)" >&2; exit 1 ;;
esac
echo "deployed ${SHA} to ${HOST}:${ROOT} (served ${SERVED_INDEX} verified)"
