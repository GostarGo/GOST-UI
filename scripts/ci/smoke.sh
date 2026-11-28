#!/usr/bin/env bash
# Run the windowed smoke example exactly the way CI does.
#
# Usage:
#   scripts/ci/smoke.sh cpu             # CPU presenter (softbuffer)
#   scripts/ci/smoke.sh gpu             # wgpu presenter; CPU fallback = failure
#   scripts/ci/smoke.sh gpu llvmpipe    # same, forcing Mesa software Vulkan
#
# Pass-through knobs: see crates/gost-platform/examples/smoke.rs.
# Locally on Linux, the GPU path can be forced onto software Vulkan:
#   VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.x86_64.json scripts/ci/smoke.sh gpu
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
CARGO="$ROOT/scripts/cargo.sh"

MODE="${1:-cpu}"
FEATURES="${GOST_SMOKE_BACKENDS:-gpu,gles,accessibility}"
# A plain string rather than an array: on macOS the runner ships bash 3.2,
# where expanding an EMPTY array under `set -u` is an "unbound variable"
# error. That is what made the macOS smoke fail before it built anything -
# an empty log and no message, for three runs.
PROFILE_FLAGS=""
if [[ "$MODE" == "gpu" ]]; then
  # Release: debug wgpu pipelines are slow enough to trip frame timeouts.
  PROFILE_FLAGS="--release"
  export GOST_SMOKE_GPU=1
fi

if [[ "${2:-}" == "llvmpipe" ]]; then
  ICD="$(ls /usr/share/vulkan/icd.d/lvp_icd.*.json 2>/dev/null | head -1 || true)"
  if [[ -n "$ICD" ]]; then
    export VK_ICD_FILENAMES="$ICD"
    echo "smoke: software Vulkan via $ICD"
  else
    echo "smoke: no llvmpipe ICD; using whatever Vulkan the host exposes"
  fi
fi

echo "smoke: mode=$MODE wayland=${WAYLAND_DISPLAY:-none} x11=${DISPLAY:-none} expect=${GOST_SMOKE_EXPECT_BACKEND:-any}"
# A hung compositor must fail the job, never wedge it: hard outer timeout.
#
# `timeout` is GNU coreutils and is NOT present on the macOS runners; on
# Windows the name resolves to `timeout.exe`, which refuses to run without an
# interactive console and exits non-zero immediately. Both turned the CPU step
# of their smoke job into an instant failure *before the app started*, which is
# why `command -v` alone is not enough: `timeout.exe` exists and is wrong.
run_with_timeout() {
  local seconds="$1"; shift
  if command -v gtimeout >/dev/null 2>&1; then
    gtimeout "$seconds" "$@"
    return $?
  fi
  if command -v timeout >/dev/null 2>&1 && timeout --version 2>/dev/null | grep -qi coreutils; then
    timeout "$seconds" "$@"
    return $?
  fi
  # POSIX fallback: run and watch, so a wedged compositor still fails the job.
  "$@" &
  local app=$!
  ( sleep "$seconds"; kill -TERM "$app" 2>/dev/null ) &
  local watchdog=$!
  local rc=0
  wait "$app" || rc=$?
  kill "$watchdog" 2>/dev/null || true
  wait "$watchdog" 2>/dev/null || true
  return "$rc"
}

# Build first, untimed, then run the binary under the wall clock. Building
# inside the timeout conflates "the compiler is cold" with "the compositor
# hung", and the first is not a failure. The log path is stable so an
# `if: failure()` step can annotate it even when this script dies early.
mkdir -p target
LOG="target/smoke-$MODE.log"
set +e
# shellcheck disable=SC2086  # word splitting is intended: flags, not one arg
"$CARGO" build $PROFILE_FLAGS -p gost-platform --features "$FEATURES" --example smoke \
  2>&1 | tee "$LOG"
BUILD=${PIPESTATUS[0]}
STATUS="$BUILD"
if [[ "$BUILD" -eq 0 ]]; then
  BIN_DIR=debug
  [[ -n "$PROFILE_FLAGS" ]] && BIN_DIR=release
  run_with_timeout "${GOST_SMOKE_WALL_TIMEOUT:-180}" \
    "./target/$BIN_DIR/examples/smoke" 2>&1 | tee -a "$LOG"
  STATUS=${PIPESTATUS[0]}
fi
set -e

if [[ "$STATUS" -ne 0 ]]; then
  # On GitHub, a bare non-zero exit leaves the reason inside a log that needs
  # repository admin rights to download. Annotations are readable by anyone,
  # so the actual line travels with the failure.
  if [[ -n "${GITHUB_ACTIONS:-}" ]]; then
    # Patterns first (they carry the actual reason), then the raw tail: a
    # failure that matches none of them must still explain itself, which is
    # exactly what happened with the macOS panic - no annotation was emitted
    # because the message shape was not anticipated.
    {
      grep -iE "smoke: (failed|error)|error:|panicked|No such file|not found" "$LOG" | tail -5
      tail -8 "$LOG"
    } | while IFS= read -r line; do
      [[ -n "$line" ]] && echo "::error title=smoke ($MODE)::${line//%/%%}"
    done
  fi
  echo "smoke: FAILED (mode=$MODE, exit $STATUS); last lines:"
  tail -15 "$LOG"
  exit "$STATUS"
fi
# The log is kept on purpose: `target/` is not published, and an
# `if: failure()` step in CI annotates it when this script dies before it can
# report anything itself.
