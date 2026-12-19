set -eu
export PATH="$R/$1/bin:$PATH"
which cargo-rv-plugin
cargo test -p rustviz-lib --locked --test tooltip_v2 -- folded_exits_keep_their_own_binding_history wildcard_after_guard_names_the_arm
