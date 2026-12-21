#!/usr/bin/env bash
# From the repository root. Each Rust test corrupts only the candidate
# and expects the specific assertion from the independent trace reader.
set -euo pipefail
export RUSTUP_TOOLCHAIN=nightly-2026-05-01
nice -n 10 cargo test -p rustviz-plugin --lib --release --locked \
  claims::tests::differential::mutations:: -- --nocapture --test-threads=1
