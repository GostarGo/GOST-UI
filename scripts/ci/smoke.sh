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
PROFILE=()
if [[ "$MODE" == "gpu" ]]; then
  # Release: debug wgpu pipelines are slow enough to trip frame timeouts.
  PROFILE=(--release)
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
timeout "${GOST_SMOKE_WALL_TIMEOUT:-180}" \
  "$CARGO" run "${PROFILE[@]}" -p gost-platform --features "$FEATURES" --example smoke
