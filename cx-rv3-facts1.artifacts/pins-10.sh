set -eu
export PATH="$RUNDIR/$1/bin:$PATH"
which cargo-rv-plugin
cargo test --locked -p rustviz-lib --test tooltip_v2 -- the_latch_is_not_the_break_exit
