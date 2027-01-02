#!/usr/bin/env bash
# Runs the tests, and fails if they reach less than 90% of the lines.
# Arguments go to cargo, such as --workspace.
set -euo pipefail
cd "$(dirname "$0")/.."

options=(--locked --all-features "$@")
if ! rustc -vV | grep '^host: x86_64-pc-windows-gnu$' > /dev/null; then
  exec cargo llvm-cov "${options[@]}" --show-missing-lines --fail-under-lines 90
fi

# Rust's GNU compiler for Windows cannot measure this. Its LLVM one can, with
# the linker that comes with it.
llvm="$(rustc -V | cut -d' ' -f2)-x86_64-pc-windows-gnullvm"
if ! rustup toolchain list | grep "^$llvm" > /dev/null; then
  echo "Missing Rust for coverage. Install it with: rustup toolchain install $llvm --profile minimal --component llvm-tools --force-non-host"
  exit 1
fi
# Its own folder: in the shared one, the next `cargo test` runs the old program.
export CARGO_TARGET_DIR="$PWD/target/coverage"
export RUSTFLAGS="-Clinker=rust-lld -Clinker-flavor=ld.lld"
# The option is for a C compiler that links. Here the linker itself gets it.
eval "$(cargo "+$llvm" llvm-cov show-env --sh 2> /dev/null | sed 's/-Wl,//')"
cargo "+$llvm" llvm-cov clean --workspace
cargo "+$llvm" test --tests "${options[@]}"
cargo "+$llvm" llvm-cov report --show-missing-lines --fail-under-lines 90
