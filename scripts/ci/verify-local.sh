#!/usr/bin/env bash
# Run the CI gates locally, as far as one machine allows.
#
#   scripts/ci/verify-local.sh            static + tests + cross-compiles
#   scripts/ci/verify-local.sh --display  also run the windowed smoke here
#
# A green local run is necessary, not sufficient: hosted runners have their
# own GPU/display environment (docs/CI.md).
#
# This script exists because running the gates by hand is how they get run
# wrong. A release went red on `cargo test --doc --workspace` because the
# local habit was `cargo test --workspace --all-features`: with `gpu` enabled
# every feature-gated variable is used, so an unused-variable error in the
# CPU-only build could not appear. The doc step here compiles default
# features, and the warning level is CI's.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT"
CARGO="$ROOT/scripts/cargo.sh"

# CI sets these globally (`.github/workflows/ci.yml`); without them a local
# run can pass on warnings that CI turns into errors.
export RUSTFLAGS="${RUSTFLAGS:--D warnings}"
export GOST_REQUIRE_GPU="${GOST_REQUIRE_GPU:-1}"

WITH_DISPLAY=0
[[ "${1:-}" == "--display" ]] && WITH_DISPLAY=1

step() { printf '\n\033[1m==> %s\033[0m\n' "$*"; }

echo "RUSTFLAGS=$RUSTFLAGS GOST_REQUIRE_GPU=$GOST_REQUIRE_GPU"

step "version check"
./scripts/version.sh check

step "fmt"
"$CARGO" fmt --all -- --check

step "clippy (all targets, all features, -D warnings)"
"$CARGO" clippy --workspace --all-targets --all-features -- -D warnings

step "doc tests"
"$CARGO" test --doc --workspace

step "tests (strict GPU where an adapter exists)"
# llvmpipe makes this meaningful even without a discrete Vulkan device.
if [[ -z "${VK_ICD_FILENAMES:-}" ]]; then
  ICD="$(ls /usr/share/vulkan/icd.d/lvp_icd.*.json 2>/dev/null | head -1 || true)"
  [[ -n "$ICD" ]] && export VK_ICD_FILENAMES="$ICD"
fi
"$CARGO" test --workspace --all-features

step "android targets"
if [[ -n "${ANDROID_NDK_HOME:-}" && -d "${ANDROID_NDK_HOME:-}" ]]; then
  PATH="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH"
  export PATH
  for target in aarch64-linux-android armv7-linux-androideabi x86_64-linux-android; do
    if rustup target list --installed | grep -q "^${target}$"; then
      # `gost-ui/gpu` is not optional here: without it that crate's optional
      # dependency on the platform looks unused, and `-D warnings` turns the
      # warning into a failure. CI learned this the hard way in alpha.31.
      "$CARGO" check --workspace --target "$target" \
        --features gost-platform/gpu,gost-platform/gles,gost-platform/game-activity,gost-platform/accessibility,gost-ui/gpu
    else
      echo "skip $target (rustup target add $target)"
    fi
  done
else
  echo "skip android (set ANDROID_NDK_HOME)"
fi

step "wasm target"
if rustup target list --installed | grep -q "^wasm32-unknown-unknown$"; then
  "$CARGO" check -p gost-platform --target wasm32-unknown-unknown \
    --features web --example web
  "$CARGO" build -p gost-platform --target wasm32-unknown-unknown \
    --release --features web --example web
else
  echo "skip wasm (rustup target add wasm32-unknown-unknown)"
fi

step "ios targets"
for target in aarch64-apple-ios aarch64-apple-ios-sim; do
  if rustup target list --installed | grep -q "^${target}$"; then
    "$CARGO" check --workspace --target "$target" --features gost-platform/gpu
  else
    echo "skip $target (rustup target add $target)"
  fi
done

step "cargo deny"
if command -v cargo-deny >/dev/null 2>&1; then
  CARGO_HOME="${CARGO_HOME:-$ROOT/.cargo-home}" cargo deny check
else
  echo "skip deny (cargo install cargo-deny)"
fi

if [[ "$WITH_DISPLAY" == 1 ]]; then
  step "windowed smoke on this machine's display server"
  if [[ -n "${WAYLAND_DISPLAY:-}" ]]; then
    env -u DISPLAY GOST_SMOKE_EXPECT_BACKEND=wayland ./scripts/ci/smoke.sh cpu
    env -u DISPLAY GOST_SMOKE_EXPECT_BACKEND=wayland ./scripts/ci/smoke.sh gpu
  elif [[ -n "${DISPLAY:-}" ]]; then
    env -u WAYLAND_DISPLAY GOST_SMOKE_EXPECT_BACKEND=x11 ./scripts/ci/smoke.sh cpu
    env -u WAYLAND_DISPLAY GOST_SMOKE_EXPECT_BACKEND=x11 ./scripts/ci/smoke.sh gpu
  else
    echo "skip smoke (no WAYLAND_DISPLAY or DISPLAY)"
  fi
fi

step "size budget"
./scripts/ci/size-report.sh

printf '\n\033[1mlocal verification finished\033[0m\n'
