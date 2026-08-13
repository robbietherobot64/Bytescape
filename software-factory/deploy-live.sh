#!/usr/bin/env bash
# deploy-live.sh — rebuild + restart the live test server (test.bytescape.social
# backend on :8090) from the current repo HEAD. Called by the factory's 15s
# timer when HEAD moved past the last deployed commit (idle-window gated).
#
# Env spec lives in software-factory/logs/sf-live-env.json (written at deploy
# time; sourced from the canonical launch spec). Deployed commit is recorded in
# software-factory/logs/.live-deployed-commit.
set -euo pipefail

REPO=/home/korendian/Bytescape
SF="$REPO/software-factory"
LOG="$SF/logs"
ENV_SPEC="$LOG/sf-live-env.json"
MARKER="$LOG/.live-deployed-commit"
PORT=8090

cd "$REPO"
HEAD=$(git rev-parse HEAD)

log() { echo "[deploy-live] $(date -u +%H:%M:%S) $*" >> "$LOG/deploy-live.log"; }

# --- 1. build frontend (fast, only if dist is stale vs src) ---
if find bytescape-frontend/src bytescape-frontend/index.html -newer bytescape-frontend/dist/index.html -print -quit 2>/dev/null | grep -q .; then
  log "building frontend..."
  (cd bytescape-frontend && npm run build >/dev/null 2>&1) || { log "frontend build FAILED"; exit 1; }
fi

# --- 2. build backend (incremental cargo — fast after first build) ---
if ! [ -x bytescape-server/target/debug/bytescape-server ] || find bytescape-server/src bytescape-server/Cargo.toml -newer bytescape-server/target/debug/bytescape-server -print -quit 2>/dev/null | grep -q .; then
  log "building backend..."
  (cd bytescape-server && cargo build >/dev/null 2>&1) || { log "backend build FAILED"; exit 1; }
fi

# --- 3. restart :8090 with the saved env spec ---
PID=$(ss -tlnp 2>/dev/null | grep ":$PORT " | grep -oP 'pid=\K[0-9]+' | head -1 || true)
if [ -n "${PID:-}" ]; then
  kill "$PID" 2>/dev/null || true
  # graceful: give it a moment, then force
  for _ in 1 2 3 4 5; do kill -0 "$PID" 2>/dev/null || break; sleep 1; done
  kill -9 "$PID" 2>/dev/null || true
fi

ARGS=""
if [ -f "$ENV_SPEC" ]; then
  ARGS=$(node -e '
    const fs=require("fs");
    const e=JSON.parse(fs.readFileSync(process.argv[1],"utf8"));
    console.log(Object.entries(e).map(([k,v])=>`${k}=${v}`).join(" "));
  ' "$ENV_SPEC")
fi
# shellcheck disable=SC2086
env $ARGS nohup "$REPO/bytescape-server/target/debug/bytescape-server" >> "$LOG/sf-live.out" 2>&1 &
disown

echo "$HEAD" > "$MARKER"
log "deployed $HEAD (pid $!)"
