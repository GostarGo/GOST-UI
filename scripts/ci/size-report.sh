#!/usr/bin/env bash
# Size budgets from docs/PERFORMANCE.md, measured on the smoke binary because
# it links the whole stack (platform + runtime + widgets + renderers).
#
# Gated: the default CPU build and the default GPU build.
# Reported, not gated: optional layers (decorations, accessibility). They are
# real costs a product pays only when it asks for them, so they must stay
# visible without inflating the base budget.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
CARGO="$ROOT/scripts/cargo.sh"

CPU_BUDGET_MIB="${GOST_CPU_BUDGET_MIB:-5.00}"
GPU_BUDGET_MIB="${GOST_GPU_BUDGET_MIB:-8.50}"

os="$(uname -s)"
enforce=no
[[ "$os" == Linux ]] && enforce=yes

case "$os" in
  Darwin) bin="target/release/examples/smoke" ;;
  MINGW*|MSYS*|CYGWIN*) bin="target/release/examples/smoke.exe" ;;
  *) bin="target/release/examples/smoke" ;;
esac

measure() {
  local label="$1"; shift
  local feats="$1"
  if [[ -z "$feats" ]]; then
    "$CARGO" build --release -p gost-platform --example smoke >/dev/null
  else
    "$CARGO" build --release -p gost-platform --features "$feats" --example smoke >/dev/null
  fi
  local bytes mib
  bytes="$(wc -c < "$bin")"
  mib="$(awk -v b="$bytes" 'BEGIN { printf "%.2f", b / 1048576 }')"
  printf '%-24s %6s MiB  %s\n' "$label" "$mib" "$bin"
  echo "$mib" >> "$MEASURED"
}

MEASURED="$(mktemp)"
trap 'rm -f "$MEASURED"' EXIT
echo "=== size report ($os, enforce=$enforce) ==="

measure "cpu"                  ""
measure "cpu + decorations"    "decorations"
measure "cpu + accessibility"  "accessibility"
measure "gpu"                  "gpu,gles"
measure "gpu + accessibility"  "gpu,gles,accessibility"

cpu_mib="$(sed -n '1p' "$MEASURED")"
gpu_mib="$(sed -n '4p' "$MEASURED")"

if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  {
    echo "### Binary size ($os)"
    echo ""
    echo "| build | MiB | budget |"
    echo "|---|---:|---:|"
    echo "| cpu | $cpu_mib | $CPU_BUDGET_MIB (gated) |"
    echo "| gpu | $gpu_mib | $GPU_BUDGET_MIB (gated) |"
    echo "| decorations / accessibility | $(sed -n '2p;3p' "$MEASURED" | tr '\n' ' ') | measured deltas |"
  } >> "$GITHUB_STEP_SUMMARY"
fi

if [[ "$enforce" == yes ]]; then
  awk -v s="$cpu_mib" -v b="$CPU_BUDGET_MIB" 'BEGIN { exit (s > b) ? 1 : 0 }' || {
    echo "FAILED: CPU binary ${cpu_mib} MiB exceeds ${CPU_BUDGET_MIB} MiB" >&2
    exit 1
  }
  awk -v s="$gpu_mib" -v b="$GPU_BUDGET_MIB" 'BEGIN { exit (s > b) ? 1 : 0 }' || {
    echo "FAILED: GPU binary ${gpu_mib} MiB exceeds ${GPU_BUDGET_MIB} MiB" >&2
    exit 1
  }
fi
echo "=== size report ok ==="
