#!/bin/sh
# Clippy as CI runs it (.github/workflows/build.yml), with the pinned toolchain's own clippy.
cd "$(dirname "$0")/../.."
exec cargo clippy -p rustviz-plugin --locked -- -A clippy::all -D clippy::disallowed_methods -D clippy::iter_over_hash_type -D unfulfilled_lint_expectations
