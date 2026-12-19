#!/bin/bash
set -euo pipefail
# Use a single user-code crate and profile its child processes, exactly
# as in the render budget. Keep these experiments separate from gates.
export TMPDIR="$RUNDIR/tmp" RUSTUP_TOOLCHAIN=nightly-2026-05-01 CARGO_NET_OFFLINE=true
B="$RUNDIR/big"
tag=$1
bin="$RUNDIR/$tag-root/bin"
name=${2:-"profile-$tag"}
d="$B/$name"
mkdir "$d"
mkdir "$d/home" "$d/src"
ln -s "$bin" "$d/home/bin"
cp rust-toolchain.toml "$d"
cp rustviz-plugin/tests/shapes/cr_p27_big.rs "$d/src/lib.rs"
printf '[package]\nname="user-code"\nversion="0.1.0"\nedition="2024"\n[dependencies]\n' >"$d/Cargo.toml"
unset RV3_TOOLTIP_LOG RV3_CONTRACT RV3_RUSTC_EVENTS RV3_FACT_MAP
export CARGO_HOME="$d/home" PATH="$bin:$PATH" RV3_TOOLTIP_V2=1
case "${3:-v2}" in
  default) unset RV3_TOOLTIP_V2;;
  v2) ;;
  *) exit 2;;
esac
cd "$d"
export LD_LIBRARY_PATH="$(rustc --print sysroot)/lib:${LD_LIBRARY_PATH:-}"
gprofng collect app -p hi -F on -o run.er "$(rustup which cargo)" rv-plugin >render.json 2>err
gprofng display text -limit 2000 -functions run.er |c++filt -s rust >flat
gprofng display text -sort i.totalcpu -limit 2000 -functions run.er |c++filt -s rust >inclusive
