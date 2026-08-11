#!/bin/bash
# Bytescape Software Factory — Startup Script
# Starts the ingester (watch mode) and API server together.

set -e
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPT_DIR"

echo "╔══════════════════════════════════════════════════════════════╗"
echo "║       Bytescape Software Factory — Starting Up               ║"
echo "╚══════════════════════════════════════════════════════════════╝"
echo ""

# Check if db exists, if not run backfill first
if [ ! -f "db/trace.db" ]; then
    echo "📂 First run — backfilling existing session data..."
    node ingester/ingester.js --backfill
    echo ""
fi

# Start ingester in watch mode (background)
echo "🔍 Starting ingester (watch mode)..."
node ingester/ingester.js &
INGESTER_PID=$!
echo "   PID: $INGESTER_PID"

# Start API server (foreground)
echo ""
echo "🖥️  Starting dashboard server..."
echo "   URL: http://localhost:4600"
echo ""
echo "Press Ctrl+C to stop both processes."
echo ""

node server/server.js &
SERVER_PID=$!

# Graceful shutdown
trap "echo ''; echo 'Shutting down...'; kill $INGESTER_PID $SERVER_PID 2>/dev/null; exit 0" SIGINT SIGTERM

# Wait for either process to exit
wait