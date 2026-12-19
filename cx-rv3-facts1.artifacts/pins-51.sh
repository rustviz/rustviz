#!/bin/bash
set -eu
export PATH="$RUNDIR/$1/bin:$PATH"
command -v cargo-rv-plugin
cargo test --locked -p rustviz-lib --test tooltip_v2 -- selected_arm_ source_path_wildcard_after_several_patterns
