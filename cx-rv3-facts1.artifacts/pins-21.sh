set -eu
export PATH="$RUNDIR/$1/bin:$PATH"
which cargo-rv-plugin
cargo test --locked -p rustviz-lib --test tooltip_v2 -- moved_component qualified_call_keeps_case adjacent_receiver
