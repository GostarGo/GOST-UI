#!/usr/bin/env bash
# Run the AT-SPI end-to-end test against a real compositor.
#
# The test spawns the windowed smoke app itself, so this script only has to
# provide two things: a Wayland socket and an accessibility bus. Everything
# else is the test's job — that keeps the check honest, because the test is
# what CI runs and nothing here could fake its assertions.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-/tmp/gost-atspi-runtime}"
mkdir -p "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"
SOCKET="wayland-atspi"

command -v weston >/dev/null || {
  echo "atspi-e2e: weston not installed (apt install weston libweston-13-0)" >&2
  exit 1
}

env -u DISPLAY weston --backend=headless --socket="$SOCKET" \
  >"$XDG_RUNTIME_DIR/weston.log" 2>&1 &
WESTON_PID=$!
trap 'kill "$WESTON_PID" 2>/dev/null || true' EXIT

for _ in $(seq 1 80); do
  [[ -S "$XDG_RUNTIME_DIR/$SOCKET" ]] && break
  sleep 0.25
done
if [[ ! -S "$XDG_RUNTIME_DIR/$SOCKET" ]]; then
  echo "atspi-e2e: FAILED - weston socket never appeared" >&2
  cat "$XDG_RUNTIME_DIR/weston.log" >&2
  exit 1
fi

export WAYLAND_DISPLAY="$SOCKET"
# Strict: a missing accessibility bus is a failure here, not a silent skip.
echo "atspi-e2e: weston up, WAYLAND_DISPLAY=$WAYLAND_DISPLAY"

# A session bus is what makes an ACCESSIBILITY bus addressable: atspi asks the
# session bus for it. Without `dbus-run-session` there is no bus at all and the
# strict flag would fail for the right reason but the wrong cause.
ATSPI_E2E_REQUIRE=1 dbus-run-session -- bash -c '
  export WAYLAND_DISPLAY='"$WAYLAND_DISPLAY"' XDG_RUNTIME_DIR='"$XDG_RUNTIME_DIR"'
  export ATSPI_E2E_REQUIRE=1
  '"$ROOT"'/scripts/cargo.sh test -p gost-platform --features accessibility \
    --test atspi_e2e -- --ignored --nocapture
' 2>&1 | tee /tmp/atspi-e2e.log
status=${PIPESTATUS[0]}
if [[ $status -ne 0 ]]; then
  # The reason has to travel with the failure: a bare non-zero exit in a job
  # log needs admin rights to read.
  if [[ -n "${GITHUB_ACTIONS:-}" ]]; then
    grep -iE "ATSPI_E2E_REQUIRE|panicked|no button|published nothing|error" /tmp/atspi-e2e.log |
      tail -5 | while IFS= read -r line; do
        echo "::error title=atspi-e2e::${line//%/%%}"
      done
  fi
  exit 1
fi
