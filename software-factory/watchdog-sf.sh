#!/usr/bin/env bash
# watchdog-sf.sh — AFK safety net for the factory loop.
# Restarts sf-server ONLY when it is dead AND no factory child processes are
# alive. The quiescent wait means a crash mid-run lets orphaned team runners
# finish their sprint; on restart, the built-in synthesis/launch timers resume
# the loop (completed run -> synthesis -> merge -> auto-launch next sprint).
set -u
# cron runs with a minimal PATH: ss lives in /usr/sbin and node is in the nvm
# dir — without these exports the watchdog silently can't restart anything.
export PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:$HOME/.nvm/versions/node/v24.13.0/bin:$PATH"
SF=/home/korendian/Bytescape/software-factory
LOG="$SF/logs"

# alive? nothing to do
if ss -tln 2>/dev/null | grep -q ':4600 '; then
    # sf-server up — make sure the Cloudflare tunnel is also alive
    if ! pgrep -f "cloudflared tunnel --config /home/korendian/.cloudflared/config.yml" >/dev/null 2>&1; then
        echo "[watchdog] $(date -u +%H:%M:%S) restarting cloudflared (cf-tunnel)" >> "$LOG/sf-watchdog.log"
        setsid /home/korendian/.local/bin/cloudflared tunnel --config /home/korendian/.cloudflared/config.yml run bytescape-test >> "$LOG/cf-tunnel.out" 2>&1 < /dev/null &
    fi
    exit 0
fi

# orphaned factory children still working? wait for them
if pgrep -f "software-factory/.*(runner|synthesis|best-of-3|merge)" >/dev/null 2>&1; then
    exit 0
fi

# double-check the ingester is up (trace recording); if not, note it
if ! ss -tln 2>/dev/null | grep -q ':4601 '; then
    echo "[watchdog] $(date -u +%H:%M:%S) WARN: sf-ingester also down" >> "$LOG/sf-watchdog.log"
fi

cd "$SF/server" || exit 1
echo "[watchdog] $(date -u +%H:%M:%S) restarting sf-server (quiescent)" >> "$LOG/sf-watchdog.log"
nohup node server.js >> "$LOG/sf-server.out" 2>&1 &
