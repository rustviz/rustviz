#!/bin/bash
set -eu
export PATH="$RUNDIR/$1/bin:$PATH"
command -v cargo-rv-plugin
cargo test --locked -p rustviz-lib --test tooltip_v2 -- nested_exhaustion_ exhausted_iterator_inside_an_outer_pass assertion_report_only_
