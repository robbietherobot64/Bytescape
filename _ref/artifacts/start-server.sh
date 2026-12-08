#!/usr/bin/env bash
set -e
# Kill any existing server on port 8080
fuser -k 8080/tcp 2>/dev/null || true
sleep 0.5
cd "$(dirname "$0")/bytescape-server"
exec cargo run "$@"
