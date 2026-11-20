#!/usr/bin/env bash
# Start Weston's headless backend and run the smoke against it. Used by the
# Wayland CI job; also handy locally to verify Wayland without disturbing a
# desktop session.
#
# Usage: scripts/ci/wayland-headless.sh [cpu|gpu]
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

MODE="${1:-cpu}"
SOCKET="${GOST_WAYLAND_SOCKET:-gost-wayland}"
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/tmp/gost-wayland-runtime}"
mkdir -p "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"

command -v weston >/dev/null || {
  echo "wayland: weston not installed (apt install weston libweston-13-0)" >&2
  exit 1
}

# DISPLAY must be absent: winit would still pick Wayland today, but an X socket
# in the environment makes the job ambiguous and hides regressions in that
# preference order.
env -u DISPLAY weston --backend=headless --socket="$SOCKET" \
  >"${XDG_RUNTIME_DIR}/weston.log" 2>&1 &
WESTON_PID=$!
trap 'kill "$WESTON_PID" 2>/dev/null || true' EXIT

for _ in $(seq 1 80); do
  [[ -S "$XDG_RUNTIME_DIR/$SOCKET" ]] && break
  sleep 0.25
done
if [[ ! -S "$XDG_RUNTIME_DIR/$SOCKET" ]]; then
  echo "wayland: FAILED - weston socket never appeared" >&2
  cat "${XDG_RUNTIME_DIR}/weston.log" >&2
  exit 1
fi

export WAYLAND_DISPLAY="$SOCKET"
echo "wayland: compositor up on $WAYLAND_DISPLAY (pid $WESTON_PID)"
GOST_SMOKE_EXPECT_BACKEND=wayland "$ROOT/scripts/ci/smoke.sh" "$MODE"
