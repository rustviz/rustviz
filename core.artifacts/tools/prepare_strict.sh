#!/bin/bash
# Use an isolated copy. The original scripts/truth tree is read only.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
dir=$1
patches=$2
mkdir -p "$dir/scripts"
cp -R "$root/scripts/truth" "$dir/scripts/"
cp "$root/scripts/text_truth.py" "$dir/scripts/"
cp "$root/rust-toolchain.toml" "$dir/"
(
  unset GIT_DIR GIT_WORK_TREE
  cd "$dir"
  for change in "$patches"/0*.patch; do
      git apply "$change"
  done
)
# The check names each page relative to this directory. Copy the programs
# byte for byte to keep same-stem programs in separate directories distinct.
mkdir -p "$dir/rustviz-plugin"
cp -R "$root/rustviz-plugin/tests" "$dir/rustviz-plugin/"
