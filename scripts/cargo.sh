#!/usr/bin/env bash
# Workspace-local Cargo home keeps registry/cache writable and reproducible.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export CARGO_HOME="${CARGO_HOME:-$ROOT/.cargo-home}"
exec cargo "$@"
