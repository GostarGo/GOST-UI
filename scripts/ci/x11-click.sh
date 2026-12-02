#!/usr/bin/env bash
# X11 input smoke: opens a real window, injects a pointer click with xdotool,
# and requires the framework to have observed it. This is the only automated
# check that exercises the full winit -> hit-test -> handler chain rather than
# calling the handler directly.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
CARGO="$ROOT/scripts/cargo.sh"

FEATURES="${GOST_SMOKE_BACKENDS:-gpu,gles,accessibility}"
: "${DISPLAY:?this script needs an X server (start Xvfb or run under xvfb-run)}"
export GOST_SMOKE_EXPECT_BACKEND="${GOST_SMOKE_EXPECT_BACKEND:-x11}"

echo "x11-click: DISPLAY=$DISPLAY"

# Needs a click, so it stays alive until the click lands or the frame budget
# (GOST_SMOKE_TIMEOUT) runs out and the smoke fails with a non-zero exit.
#
# The environment MUST go on the run, not on the build: this block used to be
# one continued command with `VAR=... \` newline `cargo build ...` newline
# `./smoke &`, so GOST_SMOKE_CLICK=1 was handed to cargo and the smoke never
# saw it. The click-requirement silently did not apply, and the script could
# only fail for other reasons - which is exactly what CI kept showing.
"$CARGO" build --release -p gost-platform --features "$FEATURES" --example smoke
GOST_SMOKE_CLICK=1 GOST_SMOKE_FRAMES=2000 GOST_SMOKE_TIMEOUT=400 \
  ./target/release/examples/smoke &
APP_PID=$!
trap 'kill "$APP_PID" 2>/dev/null || true' EXIT

echo "x11-click: app started (pid $APP_PID), waiting for its window"
WIN=""
for _ in $(seq 1 240); do
  WIN="$(xdotool search --name '^GOST UI$' 2>/dev/null | head -1 || true)"
  [[ -n "$WIN" ]] && break
  sleep 0.25
done
if [[ -z "$WIN" ]]; then
  echo "x11-click: FAILED - no window appeared on $DISPLAY" >&2
  exit 1
fi

# Xvfb has no window manager, so `windowactivate` (which asks the WM through
# _NET_ACTIVE_WINDOW) fails there even though the window is perfectly
# clickable. Fall back to setting input focus directly, and treat activation
# as best-effort: the assertion this script makes is about the click, not
# about focus policy.
xdotool windowactivate --sync "$WIN" 2>/dev/null \
  || xdotool windowfocus --sync "$WIN" 2>/dev/null \
  || echo "x11-click: no window manager; relying on pointer events only"
eval "$(xdotool getwindowgeometry --shell "$WIN")"
echo "x11-click: window $WIN ${WIDTH}x${HEIGHT}, clicking centre"
xdotool mousemove --sync $((WIDTH / 2)) $((HEIGHT / 2)) click 1

wait "$APP_PID"
echo "x11-click: ok (click reached the runtime)"
