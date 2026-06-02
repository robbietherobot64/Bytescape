#!/bin/bash
# Start Bytescape Kanban Viewer
# Simple, standalone HTTP server + visual kanban viewer

set -e

PORT=8472
SCRIPT_DIR="$( cd "$( dirname "${BASH_SOURCE[0]}" )" && pwd )"
cd "$SCRIPT_DIR"

# Look for available port
while ss -tlnp | grep -q ":$PORT " 2>/dev/null; do
    PORT=$((PORT + 1))
    if [ $PORT -gt 9000 ]; then
        echo "ERROR: No available port found."
        exit 1
    fi
done

echo "================================="
echo "Bytescape Kanban Viewer"
echo "================================="
echo ""
echo "Data source:  .kanban/data.json"
echo "Viewer URL:   http://localhost:$PORT/kanban-viewer.html"
echo ""
echo "Press Ctrl+C to stop."
echo ""

python3 -m http.server "$PORT"
