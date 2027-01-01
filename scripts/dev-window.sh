#!/usr/bin/env bash
# Opens the dev build (`bun run dev`) of the main checkout in its own Windows Terminal window, "TFT
# Buddy dev", with its output also in %TEMP%\tft-buddy-dev.log. Run it with Git Bash, from any
# worktree.
#
#   scripts/dev-window.sh
set -euo pipefail
cd "$(dirname "$0")/.."

live=$(git worktree list --porcelain | sed -n '1s/^worktree //p')
log=/tmp/tft-buddy-dev.log

# Not `grep -q`, which hangs up on netstat at the first match, and pipefail takes that for none.
if netstat -ano | grep ':1430 .*LISTENING' > /dev/null; then
  echo "Dev is already running (port 1430 is taken). Close its window first to restart it." >&2
  exit 1
fi

# An installed build has the same app id, so a running one would swallow the dev build's launch.
powershell.exe -NoProfile -Command \
  "Get-Process tft-buddy -ErrorAction SilentlyContinue | Where-Object { \$_.Path -notlike '*\\target\\*' } | Stop-Process -Force; exit 0"

# `\;` is Windows Terminal's escape for a literal `;`.
MSYS_NO_PATHCONV=1 wt.exe -w new --title "TFT Buddy dev" -d "$(cygpath -w "$live")" \
  "$(cygpath -w /)bin\\bash.exe" -l -c "bun run dev 2>&1 | tee $log \; exec bash"
echo "Dev is starting in the \"TFT Buddy dev\" window; its log is $(cygpath -w "$log")."
