#!/bin/bash
# Start cloudflared tunnel, fully detached from the calling shell
export PATH="$HOME/.local/bin:$PATH"
pkill -f "cloudflared tunnel" 2>/dev/null
sleep 1
# Use setsid to create a new session, redirect all IO, fully detach
setsid bash -c 'cloudflared tunnel --url http://localhost:8080 > /tmp/cloudflared.log 2>&1' &
# Wait for the tunnel URL to appear
for i in $(seq 1 15); do
  URL=$(grep -oP 'https://[a-z0-9-]+\.trycloudflare\.com' /tmp/cloudflared.log 2>/dev/null | head -1)
  if [ -n "$URL" ]; then
    echo "$URL"
    exit 0
  fi
  sleep 1
done
echo "ERROR: tunnel URL not found in logs"
exit 1