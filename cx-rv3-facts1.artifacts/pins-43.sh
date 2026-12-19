#!/bin/bash
set -eu
export PATH="$RUNDIR/$1/bin:$PATH"
command -v cargo-rv-plugin
cargo test --locked -p rustviz-lib --test tooltip_v2 -- assertion_path_ unwinding_cleanup_is_always nonreturning_loop_call_names
