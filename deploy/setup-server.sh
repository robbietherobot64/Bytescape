#!/usr/bin/env bash
# Idempotent Bytescape server bootstrap for a fresh Debian/Ubuntu VPS.
#
# Installs: Caddy (TLS + durable static OAuth metadata + reverse proxy),
# PostgreSQL (local), the bytescape system user, and the app systemd unit.
#
# Run from the repo's deploy/ directory (or pass its path as $1):
#   sudo ./setup-server.sh
#
# What this script does NOT do: deploy the app binary. Drop the release
# binary at /opt/bytescape/bytescape-server (e.g. via /opt/deploy.sh from
# GitLab CI, or scp), then: sudo systemctl restart bytescape

set -euo pipefail

DEPLOY_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_DIR=/opt/bytescape
STATIC_DIR=/srv/bytescape/static
DOMAIN=bytescape.social

[ "$(id -u)" -eq 0 ] || { echo "run as root"; exit 1; }

echo "==> 0/6 Swap (small instances OOM without it)"
if ! swapon --show | grep -q .; then
  fallocate -l 2G /swapfile && chmod 600 /swapfile && mkswap /swapfile && swapon /swapfile
  grep -q '/swapfile' /etc/fstab || echo '/swapfile none swap sw 0 0' >> /etc/fstab
  echo "     2G swapfile active"
fi

echo "==> 1/6 PostgreSQL"
if ! command -v psql >/dev/null; then
  apt-get update -qq
  apt-get install -y -qq postgresql
fi
systemctl enable --now postgresql
# App role/db (idempotent). Password matches the .env you will place at
# $APP_DIR/.env — change both together if you change it.
sudo -u postgres psql -tc "SELECT 1 FROM pg_roles WHERE rolname='postgres'" >/dev/null
sudo -u postgres psql -tc "SELECT 1 FROM pg_database WHERE datname='bytescape'" | grep -q 1 \
  || sudo -u postgres createdb -O postgres bytescape

echo "==> 2/6 Caddy (TLS termination + reverse proxy)"
if ! command -v caddy >/dev/null; then
  apt-get update -qq
  # Distro package first (works on all Debian/Ubuntu releases); fall back to
  # Caddy's official repo only if the distro doesn't ship caddy.
  apt-get install -y -qq caddy || {
    apt-get install -y -qq debian-keyring debian-archive-keyring apt-transport-https curl
    curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/gpg.key' \
      | gpg --dearmor -o /usr/share/keyrings/caddy-stable-archive-keyring.gpg
    curl -1sLf 'https://dl.cloudsmith.io/public/caddy/stable/debian.deb.txt' \
      > /etc/apt/sources.list.d/caddy-stable.list
    apt-get update -qq
    apt-get install -y -qq caddy
  }
fi
systemctl enable --now caddy

echo "==> 3/6 Static OAuth client metadata (durable; independent of app)"
# Generated from $DOMAIN at provision time: every host's client_id and URIs
# must share its own origin or Bluesky's PAR rejects the client as
# origin-mismatched (a verbatim prod copy breaks login on any non-prod host,
# which is what happened on test.bytescape.social). The field set/shapes
# below are byte-identical to deploy/client-metadata.json for
# DOMAIN=bytescape.social; "scope" must stay byte-identical to
# oauth::bluesky::BSKY_OAUTH_SCOPES or authorization fails with
# "Scope ... is not declared in the client metadata".
mkdir -p "$STATIC_DIR"
cat > "$STATIC_DIR/client-metadata.json" <<EOF
{
 "client_id": "https://$DOMAIN/oauth/client-metadata.json",
 "client_name": "Bytescape",
 "client_uri": "https://$DOMAIN",
 "logo_uri": "https://$DOMAIN/logo.png",
 "tos_uri": "https://$DOMAIN/tos",
 "policy_uri": "https://$DOMAIN/privacy",
 "redirect_uris": [
  "http://127.0.0.1:8080/api/auth/bluesky/callback",
  "https://$DOMAIN/api/auth/bluesky/callback"
 ],
 "scope": "atproto transition:generic:basic rpc:app.bsky.actor.getProfile?aud=did:web:api.bsky.app%23bsky_appview rpc:app.bsky.actor.getPreferences?aud=did:web:api.bsky.app%23bsky_appview rpc:app.bsky.actor.putPreferences?aud=did:web:api.bsky.app%23bsky_appview rpc:app.bsky.actor.getProfiles?aud=did:web:api.bsky.app%23bsky_appview rpc:app.bsky.graph.getFollows?aud=did:web:api.bsky.app%23bsky_appview rpc:app.bsky.graph.getFollowers?aud=did:web:api.bsky.app%23bsky_appview rpc:app.bsky.feed.getTimeline?aud=did:web:api.bsky.app%23bsky_appview rpc:app.bsky.feed.getAuthorFeed?aud=did:web:api.bsky.app%23bsky_appview rpc:app.bsky.feed.getFeed?aud=did:web:api.bsky.app%23bsky_appview rpc:app.bsky.feed.getFeedGenerator?aud=did:web:api.bsky.app%23bsky_appview rpc:app.bsky.feed.searchActors?aud=did:web:api.bsky.app%23bsky_appview rpc:app.bsky.feed.searchPosts?aud=did:web:api.bsky.app%23bsky_appview rpc:app.bsky.feed.post?aud=did:web:api.bsky.app%23bsky_appview repo:app.bsky.feed.post repo:app.bsky.feed.like repo:app.bsky.feed.repost repo:app.bsky.graph.follow repo:app.bsky.feed.generator repo:com.bytescape.story repo:community.lexicon.calendar.event repo:community.lexicon.calendar.rsvp repo:com.bytescape.exchange.listing repo:app.bsky.actor.status blob:*/* rpc:com.atproto.identity.resolveHandle?aud=did:web:api.bsky.app%23bsky_appview rpc:chat.bsky.convo.getConvoForMembers?aud=did:web:api.bsky.chat%23bsky_chat rpc:chat.bsky.convo.getConvo?aud=did:web:api.bsky.chat%23bsky_chat rpc:chat.bsky.convo.listConvos?aud=did:web:api.bsky.chat%23bsky_chat rpc:chat.bsky.convo.getMessages?aud=did:web:api.bsky.chat%23bsky_chat rpc:chat.bsky.convo.sendMessage?aud=did:web:api.bsky.chat%23bsky_chat repo:app.bsky.feed.post?action=create",
 "grant_types": [
  "authorization_code",
  "refresh_token"
 ],
 "response_types": [
  "code"
 ],
 "token_endpoint_auth_method": "none",
 "application_type": "native",
 "dpop_bound_access_tokens": true
}
EOF
chmod 644 "$STATIC_DIR/client-metadata.json"

echo "==> 4/6 Caddyfile"
cp "$DEPLOY_DIR/Caddyfile" /etc/caddy/Caddyfile
caddy validate --config /etc/caddy/Caddyfile
systemctl reload caddy

echo "==> 5/6 App user + directory"
id -u bytescape >/dev/null 2>&1 || useradd --system --home "$APP_DIR" --shell /usr/sbin/nologin bytescape
mkdir -p "$APP_DIR/uploads"
chown -R bytescape:bytescape "$APP_DIR"

echo "==> 6/6 App systemd unit"
cp "$DEPLOY_DIR/bytescape.service" /etc/systemd/system/bytescape.service
systemctl daemon-reload
systemctl enable bytescape

cat <<EOF

Bootstrap complete.

Remaining manual steps:
  1. Place the app environment at $APP_DIR/.env  (DATABASE_URL, JWT_SECRET,
     BLUESKY_CLIENT_ID=https://$DOMAIN/oauth/client-metadata.json,
     BLUESKY_REDIRECT_URI, FRONTEND_URL, DOMAIN=$DOMAIN).
  2. Place the release binary at $APP_DIR/bytescape-server (chown bytescape).
  3. sudo systemctl start bytescape
  4. Verify the durable fix:
       curl -i https://$DOMAIN/oauth/client-metadata.json
     (must return 200 even with the app STOPPED — that is the point)
EOF
