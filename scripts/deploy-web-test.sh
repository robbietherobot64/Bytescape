#!/usr/bin/env bash
# Test frontend deploy (the `npm run deploy:test:web` entry point).
set -euo pipefail

# ORDER MATTERS — assets/ BEFORE index.html. Do not "simplify" this back to
# one rsync of the whole dist/: Caddy serves hashed /assets/* with
# `Cache-Control: public, max-age=31536000, immutable` (see the
# @spa_assets block in deploy/Caddyfile). With a single non-atomic copy
# there is a window where the served index.html already references the NEW
# asset hashes but the files have not landed — a browser that fetches one in
# that window gets the SPA fallback (index.html served as text/html) and
# caches it AS IMMUTABLE for a year: a permanently black app for that user
# until a cache-bypassing hard reload (hit in the wild on 2026-11-18).
# Copying the hashed assets first (additively — never --delete before the
# flip, so old-index clients keep resolving their old hashes) makes it
# impossible for the new entry document to reference a missing asset.
#
# Deeper fixes (NOT done here — owner/follow-up): versioned deploy dirs +
# a symlink flip, and/or dropping `immutable` for SPA-fallback responses.
# Prod deploys share this exact race — deploy-web-prod.sh carries the same
# ordering. See docs/deploy.md.
cd "$(dirname "$0")/.."

npm run build:web

REMOTE=root@test.bytescape.social:/srv/bytescape-test/frontend/

# 1. Hashed assets first, additive: new hashes exist before anything can
#    reference them; old hashes stay for clients holding the old index.
rsync -az --chmod=D755,F644 apps/web/dist/assets/ "${REMOTE}assets/"

# 1b. Public extras (brand kit, favicons) — additive, before the entry
#     document so its favicon/brand links can never 404.
rsync -az --chmod=D755,F644 apps/web/dist/brand/ "${REMOTE}brand/"

# 1c. OAuth client metadata for the Caddy static root (see the @oauth_meta
#     block in the Caddyfile: /oauth/client-metadata.json is served STATICALLY
#     from /srv/.../static/, shadowing the dynamic handler). Keep it in lockstep
#     with deploy/client-metadata.json or the served scopes silently drift from
#     BSKY_OAUTH_SCOPES (stale file = tokens minted without write grants).
META_JSON="$(mktemp)"
trap 'rm -f "$META_JSON"' EXIT
sed 's|__BASE_URL__|https://test.bytescape.social|g' deploy/client-metadata.json > "$META_JSON"
rsync -az --chmod=D755,F644 "$META_JSON" root@test.bytescape.social:/srv/bytescape-test/static/client-metadata.json

# 1d. Root statics — report.html, home.html, REVISION, SHA256SUMS.txt sit at
#     the site root and are produced by OTHER writers than the app build
#     (report intake page, maze homepage, deploy marker, homepage checksums).
#     Re-sync them from their tracked sources on every deploy so a stale
#     frontend redeploy can never silently revert them (multi-writer hazard).
#     REVISION is regenerated from THIS checkout/build (no repo copy exists).
REVISION_FILE="$(mktemp)"
trap 'rm -f "$META_JSON" "$REVISION_FILE"' EXIT
printf 'git=%s\nbundle=%s\n' "$(git rev-parse HEAD)" \
  "$(grep -o 'index-[A-Za-z0-9_-]*\.js' apps/web/dist/index.html | head -1)" > "$REVISION_FILE"
scripts/check-report-html.sh
rsync -az --chmod=D755,F644 deploy/report.html "${REMOTE}report.html"
rsync -az --chmod=D755,F644 homepage/site/index.html "${REMOTE}home.html"
rsync -az --chmod=D755,F644 "$REVISION_FILE" "${REMOTE}REVISION"
rsync -az --chmod=D755,F644 homepage/SHA256SUMS.txt "${REMOTE}SHA256SUMS.txt"

# 2. THEN the entry document — from this moment the new hashes are reachable.
rsync -az --chmod=D755,F644 apps/web/dist/index.html "${REMOTE}"

# 3. Verify what is actually SERVED, not just what was copied. A mid-copy
#    check cannot false-pass: a missing asset answers with the SPA's
#    text/html, so the check asserts the content type, not just a 200.
#    Fetch the APP ENTRY (/login, pre-auth and stable), not bare / — the
#    Caddy @home matcher serves static home.html (the mirrored maze bundle)
#    on / by design, so root would compare the maze hash against the app
#    build and false-fail (same fix as deploy-web-prod.sh @ 10b1f00).
LOCAL_INDEX=$(grep -o 'index-[A-Za-z0-9_-]*\.js' apps/web/dist/index.html | head -1)
SERVED_HTML=$(curl -fsS https://test.bytescape.social/login)
SERVED_INDEX=$(printf '%s' "$SERVED_HTML" | grep -o 'index-[A-Za-z0-9_-]*\.js' | head -1)
if [ "$LOCAL_INDEX" != "$SERVED_INDEX" ]; then
  echo "FAIL: served index.html references ${SERVED_INDEX:-none} but the local build is ${LOCAL_INDEX:-none}" >&2
  exit 1
fi
for asset in "$SERVED_INDEX" "$(printf '%s' "$SERVED_HTML" | grep -o 'index-[A-Za-z0-9_-]*\.css' | head -1)"; do
  [ -n "$asset" ] || continue
  CT=$(curl -fsS -o /dev/null -w '%{content_type}' "https://test.bytescape.social/assets/${asset}")
  case "$CT" in
    *javascript*|*css*) : ;;
    *)
      echo "FAIL: /assets/${asset} served as '${CT}' (SPA fallback — the asset is missing)" >&2
      exit 1
      ;;
  esac
done

# 3b. The deploy is NOT green until the SERVED OAuth client metadata declares
#     this origin — Bluesky's PAR 502s on any origin mismatch, and that failure
#     only shows up live at login time otherwise. Probe the document as a
#     client would and fail the deploy on a foreign client_id.
SERVED_META=$(curl -fsS https://test.bytescape.social/oauth/client-metadata.json)
printf '%s' "$SERVED_META" | grep -q '"client_id": "https://test.bytescape.social/oauth/client-metadata.json"' || {
  echo "FAIL: served /oauth/client-metadata.json does not declare the test origin (Bluesky PAR will 502):" >&2
  printf '%s\n' "$SERVED_META" >&2
  exit 1
}
echo "OK: test web deployed — served ${SERVED_INDEX} with real JS content type; OAuth metadata origin OK"
