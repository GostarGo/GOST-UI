#!/usr/bin/env bash
# Compare the keystroke locality counters with the checked-in baseline.
#
# Timing gates on shared runners are noise; these are counts, so they can be
# enforced. Fails if any counter exceeds gate_max in
# docs/bench/locality-baseline.json, and warns when a counter is already at
# the A2 target — that is the signal to tighten the baseline.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
CARGO="$ROOT/scripts/cargo.sh"
BASELINE="docs/bench/locality-baseline.json"
CURRENT="$(mktemp)"
trap 'rm -f "$CURRENT"' EXIT

[[ -f "$BASELINE" ]] || { echo "locality: missing $BASELINE" >&2; exit 1; }

"$CARGO" run --release -q -p gost-runtime --example perf -- --assert-locality --json > "$CURRENT"

python3 - "$BASELINE" "$CURRENT" <<'PY'
import json, sys

baseline = json.load(open(sys.argv[1]))
frame = json.load(open(sys.argv[2]))["per_frame"]
gate = baseline["gate_max"]
target = baseline.get("target_after_A2", {})

fails, at_target = [], []
for key, limit in gate.items():
    value = frame.get(key)
    if value is None:
        fails.append(f"{key}: missing from harness output")
        continue
    if value > limit:
        fails.append(f"{key}: {value} > gate {limit}")
    elif key in target and value <= target[key]:
        at_target.append(f"{key}: {value} is already at target {target[key]} — tighten gate_max")

print(f"locality baseline: {baseline['measured_on']}")
print("  counters per keystroke frame:")
for key in gate:
    hint = f"  (target {target[key]})" if key in target else ""
    print(f"    {key:<22} {frame.get(key)}{hint}")

if at_target:
    print("\n  BELOW TARGET — the baseline should be tightened:")
    for line in at_target:
        print(f"    {line}")

if fails:
    print("\n  LOCALITY REGRESSION")
    for line in fails:
        print(f"    {line}")
    sys.exit(1)

print("  ok: no counter exceeded its gate")
PY
