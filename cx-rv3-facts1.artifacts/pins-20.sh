set -eu
export PATH="$RUNDIR/$1/bin:$PATH"
which cargo-rv-plugin
cargo test --locked -p rustviz-lib --test tooltip_v2 -- temporary_receiver_ returned_reference_extends_the_borrow_of_a_temporary
