#!/usr/bin/env bash
# Run the AT-SPI end-to-end test against a real accessibility bus.
#
# The test itself spawns the windowed app, so this script provides only the
# two things a screen reader would provide on a desktop: a display and a
# session bus (which is what makes an accessibility bus addressable).
#
# Strict mode is the default here: a missing bus fails the step. A silent skip
# would be the vacuous green this repository keeps hunting, so only a caller
# that explicitly asks for leniency gets it (`ATSPI_E2E_REQUIRE=0`).
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"

if [[ -z "${XDG_RUNTIME_DIR:-}" ]]; then
  export XDG_RUNTIME_DIR=/tmp/gost-atspi-runtime
  mkdir -p "$XDG_RUNTIME_DIR"
  chmod 700 "$XDG_RUNTIME_DIR"
fi

WESTON_PID=""
cleanup() {
  [[ -n "$WESTON_PID" ]] && kill "$WESTON_PID" 2>/dev/null || true
}
trap cleanup EXIT

# A display is required, but not necessarily one this script starts: on a
# developer machine an existing compositor is fine and starting a second one
# would only fight it.
if [[ -n "${WAYLAND_DISPLAY:-}" && -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]]; then
  echo "atspi-e2e: using the existing Wayland display ($WAYLAND_DISPLAY)"
else
  command -v weston >/dev/null || {
    echo "atspi-e2e: no Wayland display and weston not installed (apt install weston libweston-13-0)" >&2
    exit 1
  }
  SOCKET=wayland-atspi
  env -u DISPLAY weston --backend=headless --socket="$SOCKET" \
    >"$XDG_RUNTIME_DIR/weston.log" 2>&1 &
  WESTON_PID=$!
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
  echo "atspi-e2e: started weston, WAYLAND_DISPLAY=$WAYLAND_DISPLAY"
fi

# `dbus-run-session` keeps the environment, so nothing here needs a nested
# shell — an earlier version nested `bash -c` and broke on its own quoting.
# Strict in CI, lenient locally. A developer machine usually has no
# accessibility bus running (`at-spi2-core` is not started by default), and
# failing there would say "our tree is broken" about a missing service. In CI
# the same condition is a failure, because the job is supposed to provide it.
if [[ -n "${GITHUB_ACTIONS:-}" ]]; then
  export ATSPI_E2E_REQUIRE="${ATSPI_E2E_REQUIRE:-1}"
else
  export ATSPI_E2E_REQUIRE="${ATSPI_E2E_REQUIRE:-0}"
fi
RUNNER=(./scripts/cargo.sh test -p gost-platform --features accessibility --test atspi_e2e -- --ignored --nocapture)
if [[ -z "${DBUS_SESSION_BUS_ADDRESS:-}" ]]; then
  # A fresh session bus: on a headless runner this is the only bus there is,
  # and D-Bus activation starts the accessibility bus on demand.
  RUNNER=(dbus-run-session -- "${RUNNER[@]}")
else
  # A developer machine already has a session bus with the accessibility bus
  # running; a fresh one would have neither the activation nor our AT-SPI
  # setup, and would fail for a reason unrelated to the framework.
  echo "atspi-e2e: using the existing session bus"
fi

set +e
"${RUNNER[@]}" 2>&1 | tee /tmp/atspi-e2e.log
status=${PIPESTATUS[0]}
set -e

if [[ $status -ne 0 ]]; then
  # The reason has to travel with the failure: a bare non-zero exit inside a
  # job log needs admin rights to read, annotations do not.
  # `grep` returns 1 when nothing matches and 2 when the file is unreadable;
  # under `set -e` either one killed this block and the script exited 2 with no
  # annotation at all — the failure explaining itself is the whole point of
  # this code, so it must not be able to fail.
  if [[ -n "${GITHUB_ACTIONS:-}" && -r /tmp/atspi-e2e.log ]]; then
    set +e
    matches=$(grep -iE "ATSPI_E2E_REQUIRE|panicked|no button|published nothing|error" \
      /tmp/atspi-e2e.log | tail -5)
    if [[ -z "$matches" ]]; then
      matches=$(tail -5 /tmp/atspi-e2e.log)
    fi
    while IFS= read -r line; do
      [[ -n "$line" ]] && echo "::error title=atspi-e2e::${line//%/%%}"
    done <<< "$matches"
    set -e
  fi
  echo "atspi-e2e: FAILED (exit $status)" >&2
  exit "$status"
fi
echo "atspi-e2e: ok"
