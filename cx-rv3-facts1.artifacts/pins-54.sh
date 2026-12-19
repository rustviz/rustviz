#!/bin/bash
set -eu
export PATH="$RUNDIR/$1/bin:$PATH"
command -v cargo-rv-plugin
cargo test --locked -p rustviz-lib --test tooltip_v2 -- saved_receiver_order_ branch_borrow_subject_
