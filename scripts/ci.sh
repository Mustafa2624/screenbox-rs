#!/usr/bin/env bash
# Single quality gate for the Screenbox Linux/Rust port.
#
# Usage:
#   scripts/ci.sh              # full gate (fmt, clippy, deps, test, doc)
#   scripts/ci.sh --quick      # skip doc + release build
#
# The harness self-check validates the E2E case definitions and the marker parser but
# starts no window, so this stays green on a headless CI runner with no X server.
#
# Everything here must pass with **no libvlc installed**: unit tests use fakes from
# `screenbox-core::testing`, and playback integration tests are gated on SCREENBOX_LIBVLC_DIR.
set -uo pipefail
cd "$(dirname "$0")/.."

QUICK=0
[[ "${1:-}" == "--quick" ]] && QUICK=1

FAILED=0
step() {
  local name=$1; shift
  printf '\n\033[1m==> %s\033[0m\n' "$name"
  if "$@"; then
    printf '\033[32m   ok\033[0m\n'
  else
    printf '\033[31m   FAILED\033[0m\n'
    FAILED=1
  fi
}

step "cargo fmt --check"        cargo fmt --all -- --check
step "cargo clippy"             cargo clippy --workspace --all-targets --all-features -- -D warnings
step "dependency boundaries"    ./scripts/check-deps.sh
step "cargo test"               cargo test --workspace
step "cargo check (release)"    cargo check --workspace --release
step "harness self-check"       python3 tests/e2e/runner.py run --dry-run
step "harness unit tests"       python3 -m unittest discover -s tests/e2e -p 'test_*.py'
step "generated artefacts"      python3 scripts/check-generated.py
if command -v cargo-deny >/dev/null 2>&1; then
  step "cargo deny"             cargo deny check
else
  printf '\n\033[1m==> cargo deny\033[0m\n\033[33m   skipped (cargo-deny not installed)\033[0m\n'
fi

if [[ $QUICK -eq 0 ]]; then
  step "cargo doc"              env RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
  step "cargo build (release)"  cargo build --workspace --release
fi

printf '\n'
if [[ $FAILED -ne 0 ]]; then
  printf '\033[31mCI FAILED\033[0m\n'
  exit 1
fi
printf '\033[32mCI PASSED\033[0m\n'
