#!/usr/bin/env bash
# Runs every check. Run `cargo fmt --all` first to fix formatting.
set -euo pipefail
cd "$(dirname "$0")/.."

install="cargo install --locked cargo-deny@0.22.2 typos-cli@1.53.0 cargo-llvm-cov@0.9.4"
for tool in cargo-deny cargo-llvm-cov typos; do
  command -v "$tool" > /dev/null || { echo "Missing $tool. Install the tools with: $install"; exit 1; }
done

# Fail on warnings in this crate, not in dependencies.
export CARGO_BUILD_WARNINGS=deny

# The checks use --locked, so Cargo.lock must exist and be committed.
[ -f Cargo.lock ] || cargo generate-lockfile

cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features --locked
scripts/coverage.sh --workspace
cargo test --workspace --doc --all-features --locked
# With the `enabled` feature off.
cargo clippy --no-default-features --lib --test disabled --locked
cargo test --no-default-features --test disabled --locked
cargo doc --workspace --no-deps --all-features --locked
# Its own folder: in the shared one, the next `cargo test` runs the old program.
cargo package --workspace --locked --allow-dirty --quiet --target-dir target/package-check
cargo deny check
typos

# Keys, and the home folder of whoever runs this, in any file that is not ignored.
# It prints only the file names, so that a key does not end up in a log.
name=$(basename "$HOME" | sed 's/[^A-Za-z0-9]/./g')
found=$(git grep --untracked -IlE \
  -e '-----BEGIN [A-Z ]*PRIVATE KEY' \
  -e '(^|[^A-Za-z0-9])(gh[opsur]_|github_pat_|cio)[A-Za-z0-9_]{32}' \
  -e '(^|[^A-Za-z0-9])AKIA[0-9A-Z]{16}' \
  -e '(Users|home)[\/]+'"$name"'([^A-Za-z0-9]|$)' || [ $? = 1 ])
[ -z "$found" ] || { echo "A key or a path with your user name is in:"; echo "$found"; exit 1; }

# The oldest supported Rust, if that toolchain is installed.
msrv=$(sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml)
if rustup toolchain list | grep -q "^$msrv"; then
  cargo "+$msrv" check --workspace --locked --all-targets --all-features
else
  echo "Skipped the Rust $msrv check; install it with: rustup toolchain install $msrv --profile minimal"
fi
echo "All checks passed."
