#!/bin/bash
set -eu
export PATH="$RUNDIR/$1/bin:$PATH"
command -v cargo-rv-plugin
cargo test --locked -p rustviz-lib --test tooltip_v2 -- pass_detail_iterator_loan_
