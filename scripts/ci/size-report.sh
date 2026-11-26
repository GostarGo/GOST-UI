#!/usr/bin/env bash
# Size budgets from docs/PERFORMANCE.md, measured on the smoke binary because
# it links the whole stack (platform + runtime + widgets + renderers).
#
# Three budgets are gated, two more are reported as measured deltas:
#   cpu base                  <= 6.60 MiB   (5.00 -> 5.60 for shaping (ADR-027),
#                                            5.60 -> 6.60 for harfrust (ADR-029))
#   gpu base                  <= 10.00 MiB  (8.50 -> 9.10 -> 10.00, same two steps)
#   shipping                  <= 10.00 MiB  unchanged: this is the product limit
#   gpu + decorations (shipping desktop app) <= 10.00 MiB
#   accessibility             reported, it is +2.5 MiB of atspi+zbus and no
#                             feature flag trims it (accesskit_winit only lets
#                             you pick async-io or tokio as the runtime).
#
# Enforcement is Linux-only, where the budgets were measured (ADR-015/ADR-013);
# macOS/Windows report sizes without gating on invented numbers.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
CARGO="$ROOT/scripts/cargo.sh"

CPU_BUDGET="${GOST_CPU_BUDGET_MIB:-6.60}"
GPU_BUDGET="${GOST_GPU_BUDGET_MIB:-10.00}"
SHIP_BUDGET="${GOST_SHIPPING_BUDGET_MIB:-10.00}"
# Documented hard ceiling for the all-features build, so a11y growth cannot
# double unnoticed: measured 11.20 MiB (2026-11-20).
A11Y_CEILING="${GOST_A11Y_CEILING_MIB:-12.60}"

os="$(uname -s)"
enforce=no
[[ "$os" == Linux ]] && enforce=yes

case "$os" in
  Darwin) bin="target/release/examples/smoke" ;;
  MINGW*|MSYS*|CYGWIN*) bin="target/release/examples/smoke.exe" ;;
  *) bin="target/release/examples/smoke" ;;
esac

RESULTS="$(mktemp)"
trap 'rm -f "$RESULTS"' EXIT

measure() {
  local key="$1" label="$2" feats="$3" gate="$4"
  if [[ -z "$feats" ]]; then
    "$CARGO" build --release -p gost-platform --example smoke >/dev/null
  else
    "$CARGO" build --release -p gost-platform --features "$feats" --example smoke >/dev/null
  fi
  local mib
  mib="$(awk -v b="$(wc -c < "$bin")" 'BEGIN { printf "%.2f", b / 1048576 }')"
  printf '%-30s %6s MiB  %s\n' "$label" "$mib" "${gate:+budget $gate MiB}"
  echo "$key=$mib" >> "$RESULTS"
}

echo "=== size report ($os, enforce=$enforce) ==="
measure cpu       "cpu base"            ""                                "$CPU_BUDGET"
measure cpu_deco  "cpu + decorations"   "decorations"                     ""
measure cpu_a11y  "cpu + accessibility" "accessibility"                   ""
measure gpu       "gpu base"            "gpu,gles"                        "$GPU_BUDGET"
measure ship      "gpu shipping config" "gpu,gles,decorations"            "$SHIP_BUDGET"
measure gpu_a11y  "gpu + all features"  "gpu,gles,decorations,accessibility" "$A11Y_CEILING"

get() { sed -n "s/^$1=//p" "$RESULTS" | tail -1; }

if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  {
    echo "### Binary size ($os)"
    echo ""
    echo "| конфигурация | MiB | бюджет |"
    echo "|---|---:|---:|"
    echo "| cpu base | $(get cpu) | $CPU_BUDGET |"
    echo "| gpu base | $(get gpu) | $GPU_BUDGET |"
    echo "| gpu + decorations (desktop app) | $(get ship) | $SHIP_BUDGET |"
    echo "| cpu + decorations | $(get cpu_deco) | — |"
    echo "| cpu + accessibility | $(get cpu_a11y) | +$(awk -v a="$(get cpu_a11y)" -v b="$(get cpu)" 'BEGIN{printf "%.2f", a-b}') |"
    echo "| gpu + all features | $(get gpu_a11y) | $A11Y_CEILING |"
    echo ""
    [[ "$enforce" == no ]] && echo "_Отчёт без гейта: бюджеты измерены на Linux (ADR-015)._"
  } >> "$GITHUB_STEP_SUMMARY"
fi

if [[ "$enforce" == yes ]]; then
  gate() {
    awk -v s="$2" -v b="$3" 'BEGIN { exit (s > b) ? 1 : 0 }' || {
      echo "FAILED: $1 is ${2} MiB, exceeds ${3} MiB" >&2
      exit 1
    }
  }
  gate "cpu base" "$(get cpu)" "$CPU_BUDGET"
  gate "gpu base" "$(get gpu)" "$GPU_BUDGET"
  gate "gpu shipping config" "$(get ship)" "$SHIP_BUDGET"
  gate "gpu + all features" "$(get gpu_a11y)" "$A11Y_CEILING"
fi
echo "=== size report ok ==="
